use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::sftp::{SftpDirListing, MAX_QUICK_EDIT_BYTES};
use crate::providers::ProtocolKind;
use crate::security::approval::{ApprovalDecision, ApprovalQueue, ApprovalRequest};
use crate::security::sudo::{
    rewrite_sudo_for_stdin, SudoPromptDecision, SudoPromptQueue, SudoPromptRequest,
};
use crate::security::{classify_command, CommandClassification};
use crate::session_manager::{ActiveSessionInfo, AiAccessPolicy, SessionManager, SessionStatus};

pub const ENV_MCP_URL: &str = "WARDEN_MCP_URL";
pub const ENV_MCP_TOKEN: &str = "WARDEN_MCP_TOKEN";
pub const ENV_EMBEDDED_FLAG: &str = "WARDEN_CONTROL_EMBEDDED";
pub const AI_MIRROR_EVENT: &str = "ai-command-mirror";

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const MAX_HTTP_REQUEST_BYTES: usize = 1024 * 1024;
const DEFAULT_MCP_READ_MAX_BYTES: usize = 256 * 1024;
const AI_EXEC_TIMEOUT: Duration = Duration::from_secs(60);

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type AiMirrorCallback = Arc<dyn Fn(AiMirrorEventPayload) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiMirrorPhase {
    Start,
    Stdout,
    Stderr,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMirrorEventPayload {
    pub execution_id: String,
    pub session_id: String,
    pub phase: AiMirrorPhase,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub chunk: Option<String>,
    pub exit_code: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCommandResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<u32>,
    pub executed_command: String,
    pub classification: CommandClassification,
}

pub fn wrap_command_with_cwd(command: &str, cwd: Option<&str>) -> AppResult<String> {
    let Some(dir) = cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(command.to_string());
    };
    if dir.contains('\0') {
        return Err(AppError::Validation(
            "Working directory cannot contain NUL bytes".to_string(),
        ));
    }
    let escaped = dir.replace('\'', "'\\''");
    Ok(format!("cd '{escaped}' && {{ {command}; }}"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub running: bool,
    pub endpoint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpActiveSession {
    pub id: String,
    pub short_id: String,
    pub label: String,
    pub host: String,
    pub port: u16,
    pub ai_policy: AiAccessPolicy,
}

impl From<ActiveSessionInfo> for McpActiveSession {
    fn from(info: ActiveSessionInfo) -> Self {
        Self {
            id: info.id,
            short_id: info.short_id,
            label: info.label,
            host: info.host,
            port: info.port,
            ai_policy: info.ai_policy,
        }
    }
}

pub trait McpBackend: Send + Sync {
    fn list_active_sessions(&self) -> AppResult<Vec<McpActiveSession>>;

    fn read_file<'a>(
        &'a self,
        session_id: &'a str,
        path: &'a str,
        max_bytes: usize,
    ) -> BoxFuture<'a, AppResult<String>>;

    fn list_directory<'a>(
        &'a self,
        session_id: &'a str,
        path: Option<&'a str>,
    ) -> BoxFuture<'a, AppResult<SftpDirListing>>;

    fn run_command<'a>(
        &'a self,
        session_id: &'a str,
        command: &'a str,
        cwd: Option<&'a str>,
    ) -> BoxFuture<'a, AppResult<AiCommandResult>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCommandPlan {
    pub command_to_run: String,
    pub classification: CommandClassification,
    pub edited_by_user: bool,
    pub requires_sudo: bool,
}

/// Evaluates AST classification + AI Access Policy + synchronous Approval Gate.
/// Returns the exact command string to execute (which may be user-edited), or an explicit
/// refusal/cancellation error if rejected or cancelled before execution.
pub async fn resolve_command_execution_plan(
    info: &ActiveSessionInfo,
    command: &str,
    cwd: Option<&str>,
    approvals: &ApprovalQueue,
) -> AppResult<ResolvedCommandPlan> {
    if info.ai_policy == AiAccessPolicy::Off {
        return Err(AppError::Validation(
            "AI access is disabled (OFF) for this session".to_string(),
        ));
    }

    let analysis = classify_command(command)?;
    if analysis.classification == CommandClassification::SafeRead {
        return Ok(ResolvedCommandPlan {
            command_to_run: command.to_string(),
            classification: CommandClassification::SafeRead,
            edited_by_user: false,
            requires_sudo: false,
        });
    }

    let reason = analysis.reasons.join("; ");
    match info.ai_policy {
        AiAccessPolicy::Off => Err(AppError::Validation(
            "AI access is disabled (OFF) for this session".to_string(),
        )),
        AiAccessPolicy::ReadOnly => Err(AppError::Validation(format!(
            "Command rejected under READ_ONLY policy: {reason}"
        ))),
        AiAccessPolicy::ReadWriteGated => {
            let request = ApprovalRequest {
                request_id: Uuid::new_v4().to_string(),
                session_id: info.id.clone(),
                session_short_id: info.short_id.clone(),
                session_label: info.label.clone(),
                host: info.host.clone(),
                port: info.port,
                command: command.to_string(),
                cwd: cwd.map(ToString::to_string),
                reasons: analysis.reasons,
                requires_sudo: analysis.requires_sudo,
            };
            let rx = approvals.request_approval(request)?;
            let decision = rx.await.map_err(|_| {
                AppError::Validation("Approval request was cancelled before a decision".to_string())
            })?;

            match decision {
                ApprovalDecision::Approve => Ok(ResolvedCommandPlan {
                    command_to_run: command.to_string(),
                    classification: CommandClassification::RequiresApproval,
                    edited_by_user: false,
                    requires_sudo: analysis.requires_sudo,
                }),
                ApprovalDecision::EditAndApprove { edited_command } => {
                    let edited_analysis = classify_command(&edited_command)?;
                    Ok(ResolvedCommandPlan {
                        command_to_run: edited_command,
                        classification: CommandClassification::RequiresApproval,
                        edited_by_user: true,
                        requires_sudo: edited_analysis.requires_sudo,
                    })
                }
                ApprovalDecision::Deny { reason } => {
                    let detail = reason
                        .filter(|r| !r.trim().is_empty())
                        .map(|r| format!(": {r}"))
                        .unwrap_or_default();
                    Err(AppError::Validation(format!(
                        "Command denied by user{detail}"
                    )))
                }
                ApprovalDecision::Cancelled { reason } => Err(AppError::Validation(format!(
                    "Approval cancelled: {reason}"
                ))),
            }
        }
    }
}

pub struct SessionManagerMcpBackend {
    sessions: Arc<SessionManager>,
    approvals: Arc<ApprovalQueue>,
    sudo_prompts: Arc<SudoPromptQueue>,
    on_mirror: AiMirrorCallback,
}

impl SessionManagerMcpBackend {
    pub fn new(
        sessions: Arc<SessionManager>,
        approvals: Arc<ApprovalQueue>,
        sudo_prompts: Arc<SudoPromptQueue>,
        on_mirror: AiMirrorCallback,
    ) -> Self {
        Self {
            sessions,
            approvals,
            sudo_prompts,
            on_mirror,
        }
    }

    fn require_ai_enabled_ssh(&self, session_id: &str) -> AppResult<ActiveSessionInfo> {
        let info = self.sessions.get_session_info(session_id)?;
        if info.protocol != ProtocolKind::Ssh {
            return Err(AppError::Validation(
                "MCP remote tools are only available on SSH sessions".to_string(),
            ));
        }
        if info.status != SessionStatus::Connected {
            return Err(AppError::Validation(
                "Target SSH session is disconnected".to_string(),
            ));
        }
        if info.ai_policy == AiAccessPolicy::Off {
            return Err(AppError::Validation(
                "AI access is disabled (OFF) for this session".to_string(),
            ));
        }
        Ok(info)
    }

    fn verify_session_permits_plan(
        &self,
        session_id: &str,
        plan: &ResolvedCommandPlan,
    ) -> AppResult<ActiveSessionInfo> {
        let current = self.require_ai_enabled_ssh(session_id)?;
        if plan.classification == CommandClassification::RequiresApproval
            && current.ai_policy != AiAccessPolicy::ReadWriteGated
        {
            return Err(AppError::Validation(
                "Session AI policy no longer allows gated write commands".to_string(),
            ));
        }
        Ok(current)
    }
}

impl McpBackend for SessionManagerMcpBackend {
    fn list_active_sessions(&self) -> AppResult<Vec<McpActiveSession>> {
        let sessions = self.sessions.list_active_ssh_sessions(false)?;
        Ok(sessions.into_iter().map(McpActiveSession::from).collect())
    }

    fn read_file<'a>(
        &'a self,
        session_id: &'a str,
        path: &'a str,
        max_bytes: usize,
    ) -> BoxFuture<'a, AppResult<String>> {
        Box::pin(async move {
            let info = self.require_ai_enabled_ssh(session_id)?;
            let sftp = self.sessions.get_sftp_client(&info.id)?;
            let clamped = max_bytes.clamp(1, MAX_QUICK_EDIT_BYTES);
            sftp.read_file_text(path, clamped).await
        })
    }

    fn list_directory<'a>(
        &'a self,
        session_id: &'a str,
        path: Option<&'a str>,
    ) -> BoxFuture<'a, AppResult<SftpDirListing>> {
        Box::pin(async move {
            let info = self.require_ai_enabled_ssh(session_id)?;
            let sftp = self.sessions.get_sftp_client(&info.id)?;
            sftp.list_dir(path).await
        })
    }

    fn run_command<'a>(
        &'a self,
        session_id: &'a str,
        command: &'a str,
        cwd: Option<&'a str>,
    ) -> BoxFuture<'a, AppResult<AiCommandResult>> {
        Box::pin(async move {
            let info = self.require_ai_enabled_ssh(session_id)?;
            let plan = resolve_command_execution_plan(&info, command, cwd, &self.approvals).await?;

            // Re-verify session is still connected and policy still permits execution after approval
            let mut current = self.verify_session_permits_plan(&info.id, &plan)?;

            // If the approved command requires sudo elevation, prompt via Omarchy-styled Sudo Prompt
            let (command_for_wire, sudo_password) = if plan.requires_sudo {
                let sudo_req = SudoPromptRequest {
                    request_id: Uuid::new_v4().to_string(),
                    session_id: current.id.clone(),
                    session_short_id: current.short_id.clone(),
                    session_label: current.label.clone(),
                    host: current.host.clone(),
                    port: current.port,
                    command: plan.command_to_run.clone(),
                };
                let rx = self.sudo_prompts.request_password(sudo_req)?;
                let decision = rx.await.map_err(|_| {
                    AppError::Validation("Sudo elevation prompt was cancelled".to_string())
                })?;
                match decision {
                    SudoPromptDecision::ProvidePassword(pwd) => {
                        let rewritten = rewrite_sudo_for_stdin(&plan.command_to_run)?;
                        (rewritten, Some(pwd))
                    }
                    SudoPromptDecision::Cancelled { reason } => {
                        return Err(AppError::Validation(format!(
                            "Sudo elevation cancelled: {reason}"
                        )));
                    }
                }
            } else {
                (plan.command_to_run.clone(), None)
            };

            // Re-verify session status and AI policy after human sudo prompt await (close TOCTOU)
            if plan.requires_sudo {
                current = self.verify_session_permits_plan(&info.id, &plan)?;
            }

            let ssh = self.sessions.get_ssh_provider(&current.id)?;
            let remote_cmd = wrap_command_with_cwd(&command_for_wire, cwd)?;
            let execution_id = Uuid::new_v4().to_string();

            (self.on_mirror)(AiMirrorEventPayload {
                execution_id: execution_id.clone(),
                session_id: current.id.clone(),
                phase: AiMirrorPhase::Start,
                command: Some(plan.command_to_run.clone()),
                cwd: cwd.map(ToString::to_string),
                chunk: None,
                exit_code: None,
            });

            let mirror_out = Arc::clone(&self.on_mirror);
            let mirror_err = Arc::clone(&self.on_mirror);
            let sid_out = current.id.clone();
            let sid_err = current.id.clone();
            let exec_out = execution_id.clone();
            let exec_err = execution_id.clone();

            let exec_result = ssh
                .exec_command_streaming_with_stdin(
                    &remote_cmd,
                    sudo_password,
                    AI_EXEC_TIMEOUT,
                    move |chunk| {
                        (mirror_out)(AiMirrorEventPayload {
                            execution_id: exec_out.clone(),
                            session_id: sid_out.clone(),
                            phase: AiMirrorPhase::Stdout,
                            command: None,
                            cwd: None,
                            chunk: Some(chunk.to_string()),
                            exit_code: None,
                        });
                    },
                    move |chunk| {
                        (mirror_err)(AiMirrorEventPayload {
                            execution_id: exec_err.clone(),
                            session_id: sid_err.clone(),
                            phase: AiMirrorPhase::Stderr,
                            command: None,
                            cwd: None,
                            chunk: Some(chunk.to_string()),
                            exit_code: None,
                        });
                    },
                )
                .await;

            match exec_result {
                Ok(output) => {
                    (self.on_mirror)(AiMirrorEventPayload {
                        execution_id,
                        session_id: current.id,
                        phase: AiMirrorPhase::End,
                        command: None,
                        cwd: None,
                        chunk: None,
                        exit_code: output.exit_code,
                    });
                    Ok(AiCommandResult {
                        stdout: output.stdout,
                        stderr: output.stderr,
                        exit_code: output.exit_code,
                        executed_command: plan.command_to_run,
                        classification: plan.classification,
                    })
                }
                Err(err) => {
                    (self.on_mirror)(AiMirrorEventPayload {
                        execution_id,
                        session_id: current.id,
                        phase: AiMirrorPhase::End,
                        command: None,
                        cwd: None,
                        chunk: Some(err.to_string()),
                        exit_code: Some(1),
                    });
                    Err(err)
                }
            }
        })
    }
}

pub struct McpServer {
    endpoint: String,
    token: Zeroizing<String>,
    shutdown_tx: watch::Sender<bool>,
}

impl fmt::Debug for McpServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpServer")
            .field("endpoint", &self.endpoint)
            .field("token", &"[REDACTED]")
            .finish()
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl McpServer {
    pub async fn start(backend: Arc<dyn McpBackend>) -> AppResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| AppError::Internal(format!("Failed to bind Internal MCP Server: {e}")))?;
        let addr = listener.local_addr().map_err(|e| {
            AppError::Internal(format!("Failed to resolve MCP Server address: {e}"))
        })?;
        let endpoint = format!("http://{addr}/mcp");
        let token = generate_ephemeral_token();
        let token_for_loop = Arc::new(token.clone());
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _peer)) => {
                                let backend = Arc::clone(&backend);
                                let expected_token = Arc::clone(&token_for_loop);
                                tokio::spawn(async move {
                                    if let Err(err) = handle_http_connection(stream, backend, expected_token).await {
                                        tracing::debug!("MCP HTTP connection closed: {err}");
                                    }
                                });
                            }
                            Err(err) => {
                                tracing::warn!("MCP accept error: {err}");
                            }
                        }
                    }
                }
            }
        });

        tracing::info!(endpoint = %endpoint, "Internal MCP Server started");
        Ok(Self {
            endpoint,
            token,
            shutdown_tx,
        })
    }

    pub fn status(&self) -> McpServerStatus {
        McpServerStatus {
            running: !*self.shutdown_tx.borrow(),
            endpoint: self.endpoint.clone(),
        }
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn embedded_shell_env(&self) -> Vec<(String, Zeroizing<String>)> {
        vec![
            (
                ENV_EMBEDDED_FLAG.to_string(),
                Zeroizing::new("1".to_string()),
            ),
            (
                ENV_MCP_URL.to_string(),
                Zeroizing::new(self.endpoint.clone()),
            ),
            (ENV_MCP_TOKEN.to_string(), self.token.clone()),
        ]
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

fn generate_ephemeral_token() -> Zeroizing<String> {
    let mut raw = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *raw);
    let mut hex = Zeroizing::new(String::with_capacity(64));
    for byte in *raw {
        use std::fmt::Write;
        let _ = write!(&mut *hex, "{byte:02x}");
    }
    hex
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

async fn handle_http_connection(
    mut stream: TcpStream,
    backend: Arc<dyn McpBackend>,
    expected_token: Arc<Zeroizing<String>>,
) -> AppResult<()> {
    let mut buffer = Zeroizing::new(Vec::with_capacity(4096));
    let mut header_end: Option<usize> = None;
    let mut chunk = Zeroizing::new([0u8; 4096]);

    while header_end.is_none() {
        let n = stream.read(&mut *chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..n]);
        if buffer.len() > MAX_HTTP_REQUEST_BYTES {
            write_http_response(
                &mut stream,
                413,
                "Payload Too Large",
                &json!({ "error": "Request too large" }),
            )
            .await?;
            return Ok(());
        }
        header_end = find_header_end(&buffer);
    }

    let header_end = match header_end {
        Some(pos) => pos,
        None => return Ok(()),
    };

    let header_text = String::from_utf8_lossy(&buffer[..header_end]);
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();

    let mut content_length: usize = 0;
    let mut auth_header: Option<&str> = None;

    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let val = value.trim();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0);
            } else if key == "authorization" {
                auth_header = Some(val);
            }
        }
    }

    if path != "/mcp" {
        write_http_response(
            &mut stream,
            404,
            "Not Found",
            &json!({ "error": "Endpoint not found" }),
        )
        .await?;
        return Ok(());
    }

    if method != "POST" {
        write_http_response(
            &mut stream,
            405,
            "Method Not Allowed",
            &json!({ "error": "Only POST /mcp is supported" }),
        )
        .await?;
        return Ok(());
    }

    let authorized = auth_header
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(|provided| constant_time_eq(provided.as_bytes(), expected_token.as_bytes()))
        .unwrap_or(false);

    if !authorized {
        write_http_response(
            &mut stream,
            401,
            "Unauthorized",
            &json!({ "error": "Missing or invalid Bearer token" }),
        )
        .await?;
        return Ok(());
    }

    if content_length > MAX_HTTP_REQUEST_BYTES {
        write_http_response(
            &mut stream,
            413,
            "Payload Too Large",
            &json!({ "error": "Request body exceeds limit" }),
        )
        .await?;
        return Ok(());
    }

    let body_start = header_end + 4;
    let total_needed = body_start + content_length;
    while buffer.len() < total_needed {
        let n = stream.read(&mut *chunk).await?;
        if n == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..n]);
    }

    if buffer.len() < total_needed {
        write_http_response(
            &mut stream,
            400,
            "Bad Request",
            &json!({ "error": "Incomplete HTTP request body" }),
        )
        .await?;
        return Ok(());
    }

    let response = {
        let body = &buffer[body_start..total_needed];
        handle_jsonrpc_bytes(body, backend.as_ref()).await
    };
    drop(buffer);
    drop(chunk);
    match response {
        Some(payload) => write_http_response(&mut stream, 200, "OK", &payload).await?,
        None => {
            let raw = "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(raw.as_bytes()).await?;
            stream.flush().await?;
        }
    }
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn write_http_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    body: &Value,
) -> AppResult<()> {
    let serialized = serde_json::to_vec(body)
        .map_err(|e| AppError::Internal(format!("Failed to serialize MCP response: {e}")))?;
    let header = format!(
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        serialized.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(&serialized).await?;
    stream.flush().await?;
    Ok(())
}

pub async fn handle_jsonrpc_bytes(body: &[u8], backend: &dyn McpBackend) -> Option<Value> {
    let req: JsonRpcRequest = match serde_json::from_slice(body) {
        Ok(r) => r,
        Err(err) => {
            return Some(jsonrpc_error(
                Value::Null,
                -32700,
                &format!("Parse error: {err}"),
            ));
        }
    };

    if req.jsonrpc != "2.0" {
        return Some(jsonrpc_error(
            req.id.unwrap_or(Value::Null),
            -32600,
            "Invalid JSON-RPC version (expected 2.0)",
        ));
    }

    let Some(id) = req.id else {
        // Notification (e.g. notifications/initialized) — no JSON-RPC response required
        return None;
    };

    let response = match req.method.as_str() {
        "initialize" => jsonrpc_result(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "warden-control",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "ping" => jsonrpc_result(id, json!({})),
        "tools/list" => jsonrpc_result(id, json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => handle_tool_call(id, &req.params, backend).await,
        other => jsonrpc_error(id, -32601, &format!("Method not found: {other}")),
    };

    Some(response)
}

fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "list_active_sessions",
            "description": "List active SSH sessions that have AI access enabled (READ_ONLY or READ_WRITE_GATED). Sessions with policy OFF are never exposed.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "read_file",
            "description": "Read a UTF-8 text file from an AI-enabled Active Session over SFTP.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": {
                        "type": "string",
                        "description": "Active session UUID or 8-character short_id"
                    },
                    "path": {
                        "type": "string",
                        "description": "Remote file path to read"
                    },
                    "max_bytes": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_QUICK_EDIT_BYTES,
                        "description": "Optional maximum byte limit (default 262144)"
                    }
                },
                "required": ["session_id", "path"],
                "additionalProperties": false
            }
        },
        {
            "name": "list_directory",
            "description": "List files and directories on an AI-enabled Active Session over SFTP.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": {
                        "type": "string",
                        "description": "Active session UUID or 8-character short_id"
                    },
                    "path": {
                        "type": "string",
                        "description": "Optional remote directory path (defaults to remote home)"
                    }
                },
                "required": ["session_id"],
                "additionalProperties": false
            }
        },
        {
            "name": "run_command",
            "description": "Execute a shell command on a parallel SSH exec channel of an AI-enabled Active Session. Commands are classified by the tree-sitter-bash AST Security Engine and mirrored live in the remote terminal tab.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": {
                        "type": "string",
                        "description": "Active session UUID or 8-character short_id"
                    },
                    "command": {
                        "type": "string",
                        "description": "Shell command to execute"
                    },
                    "cwd": {
                        "type": "string",
                        "description": "Optional working directory on the remote host"
                    }
                },
                "required": ["session_id", "command"],
                "additionalProperties": false
            }
        }
    ])
}

async fn handle_tool_call(id: Value, params: &Value, backend: &dyn McpBackend) -> Value {
    let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
        return jsonrpc_error(id, -32602, "Missing required parameter: name");
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match tool_name {
        "list_active_sessions" => match backend.list_active_sessions() {
            Ok(sessions) => {
                let text = serde_json::to_string_pretty(&sessions).unwrap_or_default();
                jsonrpc_result(id, tool_success(text))
            }
            Err(err) => jsonrpc_result(id, tool_error(err.to_string())),
        },
        "read_file" => {
            let Some(session_id) = args.get("session_id").and_then(Value::as_str) else {
                return jsonrpc_error(id, -32602, "Missing required argument: session_id");
            };
            let Some(path) = args.get("path").and_then(Value::as_str) else {
                return jsonrpc_error(id, -32602, "Missing required argument: path");
            };
            let max_bytes = args
                .get("max_bytes")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(DEFAULT_MCP_READ_MAX_BYTES);

            match backend.read_file(session_id, path, max_bytes).await {
                Ok(content) => jsonrpc_result(id, tool_success(content)),
                Err(err) => jsonrpc_result(id, tool_error(err.to_string())),
            }
        }
        "list_directory" => {
            let Some(session_id) = args.get("session_id").and_then(Value::as_str) else {
                return jsonrpc_error(id, -32602, "Missing required argument: session_id");
            };
            let path = args.get("path").and_then(Value::as_str);

            match backend.list_directory(session_id, path).await {
                Ok(listing) => {
                    let text = serde_json::to_string_pretty(&listing).unwrap_or_default();
                    jsonrpc_result(id, tool_success(text))
                }
                Err(err) => jsonrpc_result(id, tool_error(err.to_string())),
            }
        }
        "run_command" => {
            let Some(session_id) = args.get("session_id").and_then(Value::as_str) else {
                return jsonrpc_error(id, -32602, "Missing required argument: session_id");
            };
            let Some(command) = args.get("command").and_then(Value::as_str) else {
                return jsonrpc_error(id, -32602, "Missing required argument: command");
            };
            let cwd = args.get("cwd").and_then(Value::as_str);

            match backend.run_command(session_id, command, cwd).await {
                Ok(result) => {
                    let text = serde_json::to_string_pretty(&result).unwrap_or_default();
                    jsonrpc_result(id, tool_success(text))
                }
                Err(err) => jsonrpc_result(id, tool_error(err.to_string())),
            }
        }
        other => jsonrpc_error(id, -32601, &format!("Unknown tool: {other}")),
    }
}

fn tool_success(text: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_error(message: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true
    })
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::local_shell::LocalShellProvider;
    use crate::providers::sftp::SftpEntry;
    use crate::providers::SessionProvider;
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::time::Duration;

    struct MockMcpBackend {
        sessions: Vec<McpActiveSession>,
        files: HashMap<(String, String), String>,
        mirror_events: Arc<std::sync::Mutex<Vec<AiMirrorEventPayload>>>,
    }

    impl MockMcpBackend {
        fn with_sessions(
            sessions: Vec<McpActiveSession>,
            files: HashMap<(String, String), String>,
        ) -> Self {
            Self {
                sessions,
                files,
                mirror_events: Arc::new(std::sync::Mutex::new(Vec::new())),
            }
        }
    }

    impl McpBackend for MockMcpBackend {
        fn list_active_sessions(&self) -> AppResult<Vec<McpActiveSession>> {
            Ok(self
                .sessions
                .iter()
                .filter(|s| s.ai_policy != AiAccessPolicy::Off)
                .cloned()
                .collect())
        }

        fn read_file<'a>(
            &'a self,
            session_id: &'a str,
            path: &'a str,
            max_bytes: usize,
        ) -> BoxFuture<'a, AppResult<String>> {
            Box::pin(async move {
                let session = self
                    .sessions
                    .iter()
                    .find(|s| s.id == session_id || s.short_id == session_id)
                    .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;
                if session.ai_policy == AiAccessPolicy::Off {
                    return Err(AppError::Validation(
                        "AI access is disabled (OFF) for this session".to_string(),
                    ));
                }
                let content = self
                    .files
                    .get(&(session.id.clone(), path.to_string()))
                    .ok_or_else(|| AppError::NotFound(format!("File not found: {path}")))?;
                if content.len() > max_bytes {
                    return Err(AppError::Validation("File exceeds max_bytes".to_string()));
                }
                Ok(content.clone())
            })
        }

        fn list_directory<'a>(
            &'a self,
            session_id: &'a str,
            path: Option<&'a str>,
        ) -> BoxFuture<'a, AppResult<SftpDirListing>> {
            Box::pin(async move {
                let session = self
                    .sessions
                    .iter()
                    .find(|s| s.id == session_id || s.short_id == session_id)
                    .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;
                if session.ai_policy == AiAccessPolicy::Off {
                    return Err(AppError::Validation(
                        "AI access is disabled (OFF) for this session".to_string(),
                    ));
                }
                Ok(SftpDirListing {
                    path: path.unwrap_or("/home/ops").to_string(),
                    entries: vec![SftpEntry {
                        name: "app.log".to_string(),
                        path: "/var/log/app.log".to_string(),
                        is_dir: false,
                        is_symlink: false,
                        size: 42,
                        permissions: Some(0o644),
                        permissions_display: "-rw-r--r--".to_string(),
                        modified: None,
                    }],
                })
            })
        }

        fn run_command<'a>(
            &'a self,
            session_id: &'a str,
            command: &'a str,
            cwd: Option<&'a str>,
        ) -> BoxFuture<'a, AppResult<AiCommandResult>> {
            Box::pin(async move {
                let session = self
                    .sessions
                    .iter()
                    .find(|s| s.id == session_id || s.short_id == session_id)
                    .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;
                if session.ai_policy == AiAccessPolicy::Off {
                    return Err(AppError::Validation(
                        "AI access is disabled (OFF) for this session".to_string(),
                    ));
                }
                let analysis = classify_command(command)?;
                if analysis.classification == CommandClassification::RequiresApproval {
                    return Err(AppError::Validation(format!(
                        "Command rejected: {}",
                        analysis.reasons.join("; ")
                    )));
                }
                let exec_id = "exec-1".to_string();
                let mut events = self.mirror_events.lock().expect("mirror lock");
                events.push(AiMirrorEventPayload {
                    execution_id: exec_id.clone(),
                    session_id: session.id.clone(),
                    phase: AiMirrorPhase::Start,
                    command: Some(command.to_string()),
                    cwd: cwd.map(ToString::to_string),
                    chunk: None,
                    exit_code: None,
                });
                events.push(AiMirrorEventPayload {
                    execution_id: exec_id.clone(),
                    session_id: session.id.clone(),
                    phase: AiMirrorPhase::Stdout,
                    command: None,
                    cwd: None,
                    chunk: Some("Filesystem 100G\n".to_string()),
                    exit_code: None,
                });
                events.push(AiMirrorEventPayload {
                    execution_id: exec_id,
                    session_id: session.id.clone(),
                    phase: AiMirrorPhase::End,
                    command: None,
                    cwd: None,
                    chunk: None,
                    exit_code: Some(0),
                });
                Ok(AiCommandResult {
                    stdout: "Filesystem 100G\n".to_string(),
                    stderr: String::new(),
                    exit_code: Some(0),
                    executed_command: command.to_string(),
                    classification: analysis.classification,
                })
            })
        }
    }

    async fn post_mcp(endpoint: &str, token: Option<&str>, body: &Value) -> (u16, Value) {
        let addr = endpoint
            .strip_prefix("http://")
            .and_then(|s| s.strip_suffix("/mcp"))
            .expect("valid endpoint");
        let mut stream = TcpStream::connect(addr).await.expect("connect mcp");
        let body_bytes = serde_json::to_vec(body).expect("serialize");
        let mut req = format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body_bytes.len()
        );
        if let Some(tok) = token {
            req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).await.expect("write hdr");
        stream.write_all(&body_bytes).await.expect("write body");
        stream.flush().await.expect("flush");

        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).await.expect("read resp");
        let hdr_end = find_header_end(&resp).expect("response headers");
        let status_line = String::from_utf8_lossy(&resp[..hdr_end])
            .lines()
            .next()
            .unwrap_or_default()
            .to_string();
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .expect("status code")
            .parse()
            .expect("u16");
        let json_body: Value = serde_json::from_slice(&resp[hdr_end + 4..]).expect("json body");
        (status, json_body)
    }

    #[tokio::test]
    async fn mcp_server_enforces_bearer_auth_and_serves_tools_filtering_off_sessions() {
        let mut files = HashMap::new();
        files.insert(
            ("sess-ro".to_string(), "/etc/hostname".to_string()),
            "prod-web-01\n".to_string(),
        );
        let backend = Arc::new(MockMcpBackend::with_sessions(
            vec![
                McpActiveSession {
                    id: "sess-off".to_string(),
                    short_id: "00000001".to_string(),
                    label: "Secret DB".to_string(),
                    host: "10.0.0.5".to_string(),
                    port: 22,
                    ai_policy: AiAccessPolicy::Off,
                },
                McpActiveSession {
                    id: "sess-ro".to_string(),
                    short_id: "aabbccdd".to_string(),
                    label: "Prod Web".to_string(),
                    host: "10.0.0.10".to_string(),
                    port: 22,
                    ai_policy: AiAccessPolicy::ReadOnly,
                },
            ],
            files,
        ));

        let server = McpServer::start(backend).await.expect("start mcp");
        assert!(format!("{server:?}").contains("[REDACTED]"));

        // 1. Missing token -> 401
        let (status, _) = post_mcp(
            server.endpoint(),
            None,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
        )
        .await;
        assert_eq!(status, 401);

        // 2. Wrong token -> 401
        let (status, _) = post_mcp(
            server.endpoint(),
            Some("wrong-token"),
            &json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
        )
        .await;
        assert_eq!(status, 401);

        let env = server.embedded_shell_env();
        let token = env
            .iter()
            .find(|(k, _)| k == ENV_MCP_TOKEN)
            .map(|(_, v)| v.as_str())
            .expect("mcp token");

        // 3. tools/list returns list_active_sessions, read_file, list_directory
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
        )
        .await;
        assert_eq!(status, 200);
        let tools = resp["result"]["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"list_active_sessions"));
        assert!(names.contains(&"read_file"));
        assert!(names.contains(&"list_directory"));
        assert!(names.contains(&"run_command"));

        // 4. list_active_sessions excludes OFF session
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "list_active_sessions", "arguments": {} }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(false));
        let text = resp["result"]["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("Prod Web"));
        assert!(!text.contains("Secret DB"));

        // 5. read_file on enabled session succeeds (via short_id)
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "read_file",
                    "arguments": { "session_id": "aabbccdd", "path": "/etc/hostname" }
                }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(false));
        assert_eq!(resp["result"]["content"][0]["text"], json!("prod-web-01\n"));

        // 6. read_file on OFF session fails closed
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "read_file",
                    "arguments": { "session_id": "sess-off", "path": "/etc/hostname" }
                }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(true));
        assert!(resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("OFF"));

        // 7. list_directory succeeds on enabled session
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": {
                    "name": "list_directory",
                    "arguments": { "session_id": "sess-ro", "path": "/var/log" }
                }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(false));
        assert!(resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("app.log"));

        // 8. run_command executes SAFE_READ command and records mirroring events
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": {
                    "name": "run_command",
                    "arguments": {
                        "session_id": "aabbccdd",
                        "command": "df -h && free -m",
                        "cwd": "/var/log"
                    }
                }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(false));
        let run_text = resp["result"]["content"][0]["text"]
            .as_str()
            .expect("run_command text");
        assert!(run_text.contains("Filesystem 100G"));
        assert!(run_text.contains("SAFE_READ"));

        // 9. run_command rejects write command under READ_ONLY
        let (status, resp) = post_mcp(
            server.endpoint(),
            Some(token),
            &json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": {
                    "name": "run_command",
                    "arguments": {
                        "session_id": "aabbccdd",
                        "command": "rm -rf /tmp/x"
                    }
                }
            }),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(resp["result"]["isError"], json!(true));

        server.stop();
    }

    #[test]
    fn wrap_command_with_cwd_escapes_single_quotes_and_rejects_nul() {
        let wrapped = wrap_command_with_cwd("ls -la", Some("/srv/my 'app' dir")).expect("wrap");
        assert_eq!(wrapped, "cd '/srv/my '\\''app'\\'' dir' && { ls -la; }");
        assert_eq!(
            wrap_command_with_cwd("uptime", None).expect("no cwd"),
            "uptime"
        );
        assert!(wrap_command_with_cwd("ls", Some("/tmp/bad\0dir")).is_err());
    }

    #[tokio::test]
    async fn approval_gate_integration_approve_edit_deny_and_disconnect_cancel() {
        let approvals = Arc::new(ApprovalQueue::new());
        let gated_session = ActiveSessionInfo {
            id: "sess-gated-1".to_string(),
            short_id: "12345678".to_string(),
            bookmark_id: Some("bm-prod".to_string()),
            label: "Prod API".to_string(),
            protocol: ProtocolKind::Ssh,
            host: "10.0.0.10".to_string(),
            port: 22,
            status: SessionStatus::Connected,
            ai_policy: AiAccessPolicy::ReadWriteGated,
        };

        // 1. Approve flow
        let approvals_task = Arc::clone(&approvals);
        let sess_clone = gated_session.clone();
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan(
                &sess_clone,
                "systemctl restart nginx",
                Some("/etc/nginx"),
                &approvals_task,
            )
            .await
        });
        tokio::task::yield_now().await;
        let pending = approvals.list_pending().expect("pending");
        assert_eq!(pending.len(), 1);
        approvals
            .resolve(&pending[0].request_id, ApprovalDecision::Approve)
            .expect("approve");
        let plan = handle.await.expect("join").expect("approved plan");
        assert_eq!(plan.command_to_run, "systemctl restart nginx");
        assert!(!plan.edited_by_user);

        // 2. Edit & Approve flow
        let approvals_task = Arc::clone(&approvals);
        let sess_clone = gated_session.clone();
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan(
                &sess_clone,
                "rm -rf /var/log/app",
                None,
                &approvals_task,
            )
            .await
        });
        tokio::task::yield_now().await;
        let pending = approvals.list_pending().expect("pending");
        approvals
            .resolve(
                &pending[0].request_id,
                ApprovalDecision::EditAndApprove {
                    edited_command: "truncate -s 0 /var/log/app/current.log".to_string(),
                },
            )
            .expect("edit approve");
        let plan = handle.await.expect("join").expect("edited plan");
        assert_eq!(
            plan.command_to_run,
            "truncate -s 0 /var/log/app/current.log"
        );
        assert!(plan.edited_by_user);

        // 3. Deny flow (returns clear refusal without executing)
        let approvals_task = Arc::clone(&approvals);
        let sess_clone = gated_session.clone();
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan(&sess_clone, "reboot", None, &approvals_task).await
        });
        tokio::task::yield_now().await;
        let pending = approvals.list_pending().expect("pending");
        approvals
            .resolve(
                &pending[0].request_id,
                ApprovalDecision::Deny {
                    reason: Some("Maintenance window closed".to_string()),
                },
            )
            .expect("deny");
        let err = handle.await.expect("join").expect_err("denied");
        assert!(err.to_string().contains("denied by user"));

        // 4. Tab close / disconnect cancellation
        let session_manager = SessionManager::with_approval_queue(Arc::clone(&approvals));
        let approvals_task = Arc::clone(&approvals);
        let sess_clone = gated_session.clone();
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan(
                &sess_clone,
                "systemctl stop postgresql",
                None,
                &approvals_task,
            )
            .await
        });
        tokio::task::yield_now().await;
        assert_eq!(approvals.list_pending().expect("pending").len(), 1);
        session_manager
            .close_session(&gated_session.id)
            .expect("close session");
        let err = handle.await.expect("join").expect_err("cancelled");
        assert!(err.to_string().contains("Approval cancelled"));
        assert!(approvals.list_pending().expect("empty").is_empty());
    }

    #[tokio::test]
    async fn embedded_local_shell_receives_mcp_environment_variables() {
        let backend = Arc::new(MockMcpBackend::with_sessions(vec![], HashMap::new()));
        let server = McpServer::start(backend).await.expect("start mcp");
        let env = server.embedded_shell_env();

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let provider = LocalShellProvider::spawn_command(
            "/bin/sh",
            &[
                "-c",
                "printf 'URL=%s FLAG=%s HAS_TOK=%d\\n' \"$WARDEN_MCP_URL\" \"$WARDEN_CONTROL_EMBEDDED\" \"${#WARDEN_MCP_TOKEN}\"",
            ],
            None,
            &env,
            80,
            24,
            Arc::new(move |bytes| {
                let _ = tx.send(bytes);
            }),
            Arc::new(|_| {}),
        )
        .expect("spawn embedded shell");

        let mut output = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(100)) {
                output.push_str(&String::from_utf8_lossy(&chunk));
                if output.contains("HAS_TOK=64") {
                    break;
                }
            }
        }

        assert!(
            output.contains(server.endpoint()),
            "expected WARDEN_MCP_URL in shell output, got: {output:?}"
        );
        assert!(
            output.contains("FLAG=1"),
            "expected WARDEN_CONTROL_EMBEDDED=1, got: {output:?}"
        );
        assert!(
            output.contains("HAS_TOK=64"),
            "expected 64-char hex WARDEN_MCP_TOKEN, got: {output:?}"
        );

        let _ = provider.close();
        server.stop();
    }
}

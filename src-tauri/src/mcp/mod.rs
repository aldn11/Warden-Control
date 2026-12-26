use std::fmt;
use std::future::Future;
use std::path::PathBuf;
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
use crate::providers::sftp::{SftpClient, SftpDirListing, MAX_QUICK_EDIT_BYTES};
use crate::providers::ProtocolKind;
use crate::security::approval::{ApprovalDecision, ApprovalQueue, ApprovalRequest};
use crate::security::sudo::{
    rewrite_sudo_for_stdin, SudoPromptDecision, SudoPromptQueue, SudoPromptRequest,
};
use crate::security::{
    classify_command, is_path_within_root, resolve_posix_path, validate_command_within_root,
    CommandClassification,
};
use crate::session_manager::{ActiveSessionInfo, AiAccessPolicy, SessionManager, SessionStatus};
use crate::vault::audit::{AuditClassification, AuditDecision, NewAuditLogEntry};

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
pub type AiAuditCallback = Arc<dyn Fn(NewAuditLogEntry) + Send + Sync>;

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
    pub ai_allowed_root: Option<String>,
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
            ai_allowed_root: info.ai_allowed_root,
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
    pub decision: AuditDecision,
    pub edited_by_user: bool,
    pub requires_sudo: bool,
}

#[derive(Debug)]
pub enum CommandPlanOutcome {
    Ready(ResolvedCommandPlan),
    Rejected {
        classification: AuditClassification,
        decision: AuditDecision,
        error: AppError,
        detail: String,
    },
}

/// Evaluates AST classification + AI Access Policy + synchronous Approval Gate,
/// returning structured audit metadata alongside the resolved plan or rejection.
pub async fn resolve_command_execution_plan_detailed(
    info: &ActiveSessionInfo,
    command: &str,
    cwd: Option<&str>,
    approvals: &ApprovalQueue,
) -> CommandPlanOutcome {
    if info.ai_policy == AiAccessPolicy::Off {
        let msg = "AI access is disabled (OFF) for this session".to_string();
        let classification = classify_command(command)
            .map(|a| AuditClassification::from(a.classification))
            .unwrap_or(AuditClassification::ParseError);
        return CommandPlanOutcome::Rejected {
            classification,
            decision: AuditDecision::PolicyBlocked,
            detail: msg.clone(),
            error: AppError::Validation(msg),
        };
    }

    let analysis = match classify_command(command) {
        Ok(a) => a,
        Err(err) => {
            let detail = err.to_string();
            return CommandPlanOutcome::Rejected {
                classification: AuditClassification::ParseError,
                decision: AuditDecision::Error,
                detail,
                error: err,
            };
        }
    };

    if analysis.classification == CommandClassification::SafeRead {
        return CommandPlanOutcome::Ready(ResolvedCommandPlan {
            command_to_run: command.to_string(),
            classification: CommandClassification::SafeRead,
            decision: AuditDecision::AutoAllowed,
            edited_by_user: false,
            requires_sudo: false,
        });
    }

    let reason = analysis.reasons.join("; ");
    match info.ai_policy {
        AiAccessPolicy::Off => {
            let msg = "AI access is disabled (OFF) for this session".to_string();
            CommandPlanOutcome::Rejected {
                classification: AuditClassification::RequiresApproval,
                decision: AuditDecision::PolicyBlocked,
                detail: msg.clone(),
                error: AppError::Validation(msg),
            }
        }
        AiAccessPolicy::ReadOnly => {
            let msg = format!(
                "Command rejected under READ_ONLY policy (switch this SSH tab to READ_WRITE_GATED in Warden Control to enable approval prompts): {reason}"
            );
            CommandPlanOutcome::Rejected {
                classification: AuditClassification::RequiresApproval,
                decision: AuditDecision::PolicyBlocked,
                detail: msg.clone(),
                error: AppError::Validation(msg),
            }
        }
        AiAccessPolicy::ReadWriteGated => {
            struct PendingApprovalGuard<'a> {
                approvals: &'a ApprovalQueue,
                request_id: String,
                armed: bool,
            }

            impl Drop for PendingApprovalGuard<'_> {
                fn drop(&mut self) {
                    if self.armed {
                        self.approvals.cancel_request(
                            &self.request_id,
                            "MCP client disconnected before approval",
                        );
                    }
                }
            }

            let request_id = Uuid::new_v4().to_string();
            let request = ApprovalRequest {
                request_id: request_id.clone(),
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
            let rx = match approvals.request_approval(request) {
                Ok(rx) => rx,
                Err(err) => {
                    let detail = err.to_string();
                    return CommandPlanOutcome::Rejected {
                        classification: AuditClassification::RequiresApproval,
                        decision: AuditDecision::Error,
                        detail,
                        error: err,
                    };
                }
            };
            let mut guard = PendingApprovalGuard {
                approvals,
                request_id,
                armed: true,
            };
            let decision = match rx.await {
                Ok(d) => {
                    guard.armed = false;
                    d
                }
                Err(_) => {
                    guard.armed = false;
                    let msg = "Approval request was cancelled before a decision".to_string();
                    return CommandPlanOutcome::Rejected {
                        classification: AuditClassification::RequiresApproval,
                        decision: AuditDecision::Cancelled,
                        detail: msg.clone(),
                        error: AppError::Validation(msg),
                    };
                }
            };

            match decision {
                ApprovalDecision::Approve => CommandPlanOutcome::Ready(ResolvedCommandPlan {
                    command_to_run: command.to_string(),
                    classification: CommandClassification::RequiresApproval,
                    decision: AuditDecision::Approved,
                    edited_by_user: false,
                    requires_sudo: analysis.requires_sudo,
                }),
                ApprovalDecision::EditAndApprove { edited_command } => {
                    let edited_analysis = match classify_command(&edited_command) {
                        Ok(a) => a,
                        Err(err) => {
                            let detail = err.to_string();
                            return CommandPlanOutcome::Rejected {
                                classification: AuditClassification::ParseError,
                                decision: AuditDecision::Error,
                                detail,
                                error: err,
                            };
                        }
                    };
                    CommandPlanOutcome::Ready(ResolvedCommandPlan {
                        command_to_run: edited_command,
                        classification: CommandClassification::RequiresApproval,
                        decision: AuditDecision::EditedAndApproved,
                        edited_by_user: true,
                        requires_sudo: edited_analysis.requires_sudo,
                    })
                }
                ApprovalDecision::Deny { reason } => {
                    let detail = reason
                        .filter(|r| !r.trim().is_empty())
                        .map(|r| format!(": {r}"))
                        .unwrap_or_default();
                    let msg = format!("Command denied by user{detail}");
                    CommandPlanOutcome::Rejected {
                        classification: AuditClassification::RequiresApproval,
                        decision: AuditDecision::Denied,
                        detail: msg.clone(),
                        error: AppError::Validation(msg),
                    }
                }
                ApprovalDecision::Cancelled { reason } => {
                    let msg = format!("Approval cancelled: {reason}");
                    CommandPlanOutcome::Rejected {
                        classification: AuditClassification::RequiresApproval,
                        decision: AuditDecision::Cancelled,
                        detail: msg.clone(),
                        error: AppError::Validation(msg),
                    }
                }
            }
        }
    }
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
    match resolve_command_execution_plan_detailed(info, command, cwd, approvals).await {
        CommandPlanOutcome::Ready(plan) => Ok(plan),
        CommandPlanOutcome::Rejected { error, .. } => Err(error),
    }
}

pub struct SessionManagerMcpBackend {
    sessions: Arc<SessionManager>,
    approvals: Arc<ApprovalQueue>,
    sudo_prompts: Arc<SudoPromptQueue>,
    on_mirror: AiMirrorCallback,
    on_audit: AiAuditCallback,
}

impl SessionManagerMcpBackend {
    pub fn new(
        sessions: Arc<SessionManager>,
        approvals: Arc<ApprovalQueue>,
        sudo_prompts: Arc<SudoPromptQueue>,
        on_mirror: AiMirrorCallback,
        on_audit: AiAuditCallback,
    ) -> Self {
        Self {
            sessions,
            approvals,
            sudo_prompts,
            on_mirror,
            on_audit,
        }
    }

    fn record_audit(&self, entry: NewAuditLogEntry) {
        (self.on_audit)(entry);
    }

    #[allow(clippy::too_many_arguments)]
    fn record_session_audit(
        &self,
        info: &ActiveSessionInfo,
        command: &str,
        executed_command: Option<String>,
        cwd: Option<&str>,
        classification: AuditClassification,
        decision: AuditDecision,
        exit_code: Option<u32>,
        detail: Option<String>,
    ) {
        self.record_audit(NewAuditLogEntry {
            session_id: info.id.clone(),
            session_short_id: info.short_id.clone(),
            session_label: info.label.clone(),
            host: info.host.clone(),
            port: info.port,
            command: command.to_string(),
            executed_command,
            cwd: cwd.map(ToString::to_string),
            classification,
            decision,
            exit_code,
            detail,
        });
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
    async fn resolve_scoped_sftp_path(
        sftp: &SftpClient,
        allowed_root: &str,
        requested_path: &str,
        kind_label: &str,
    ) -> AppResult<String> {
        let canonical_root = sftp.canonicalize(allowed_root).await?;
        let candidate = resolve_posix_path(&canonical_root, requested_path);
        let canonical_target = sftp.canonicalize(&candidate).await?;
        if !is_path_within_root(&canonical_target, &canonical_root) {
            return Err(AppError::Validation(format!(
                "{kind_label} '{requested_path}' (resolved: '{canonical_target}') is outside the allowed AI folder scope '{canonical_root}'"
            )));
        }
        Ok(canonical_target)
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
            let target_path = if let Some(ref root) = info.ai_allowed_root {
                Self::resolve_scoped_sftp_path(&sftp, root, path, "Path").await?
            } else {
                path.to_string()
            };
            let clamped = max_bytes.clamp(1, MAX_QUICK_EDIT_BYTES);
            sftp.read_file_text(&target_path, clamped).await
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
            if let Some(ref root) = info.ai_allowed_root {
                let requested = path
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(root);
                let canonical =
                    Self::resolve_scoped_sftp_path(&sftp, root, requested, "Directory").await?;
                return sftp.list_dir(Some(&canonical)).await;
            }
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
            let info = match self.require_ai_enabled_ssh(session_id) {
                Ok(info) => info,
                Err(err) => {
                    let meta = self.sessions.get_session_info(session_id).ok();
                    let classification = classify_command(command)
                        .map(|a| AuditClassification::from(a.classification))
                        .unwrap_or(AuditClassification::ParseError);
                    self.record_audit(NewAuditLogEntry {
                        session_id: meta
                            .as_ref()
                            .map(|m| m.id.clone())
                            .unwrap_or_else(|| session_id.to_string()),
                        session_short_id: meta
                            .as_ref()
                            .map(|m| m.short_id.clone())
                            .unwrap_or_default(),
                        session_label: meta
                            .as_ref()
                            .map(|m| m.label.clone())
                            .unwrap_or_else(|| "Unknown session".to_string()),
                        host: meta.as_ref().map(|m| m.host.clone()).unwrap_or_default(),
                        port: meta.as_ref().map(|m| m.port).unwrap_or(0),
                        command: command.to_string(),
                        executed_command: None,
                        cwd: cwd.map(ToString::to_string),
                        classification,
                        decision: AuditDecision::PolicyBlocked,
                        exit_code: None,
                        detail: Some(err.to_string()),
                    });
                    return Err(err);
                }
            };

            // Enforce folder scope before AST approval gate if configured
            let effective_cwd_owned: Option<String> = if let Some(ref root) = info.ai_allowed_root {
                let resolved_cwd = match cwd.map(str::trim).filter(|s| !s.is_empty()) {
                    Some(dir) => resolve_posix_path(root, dir),
                    None => root.clone(),
                };
                if let Err(err) = validate_command_within_root(command, &resolved_cwd, root) {
                    let classification = classify_command(command)
                        .map(|a| AuditClassification::from(a.classification))
                        .unwrap_or(AuditClassification::ParseError);
                    self.record_session_audit(
                        &info,
                        command,
                        None,
                        Some(&resolved_cwd),
                        classification,
                        AuditDecision::PolicyBlocked,
                        None,
                        Some(err.to_string()),
                    );
                    return Err(err);
                }
                Some(resolved_cwd)
            } else {
                cwd.map(ToString::to_string)
            };
            let effective_cwd = effective_cwd_owned.as_deref();

            struct DisconnectAuditGuard {
                on_audit: AiAuditCallback,
                entry: Option<NewAuditLogEntry>,
            }

            impl DisconnectAuditGuard {
                fn disarm(&mut self) {
                    self.entry = None;
                }
            }

            impl Drop for DisconnectAuditGuard {
                fn drop(&mut self) {
                    if let Some(entry) = self.entry.take() {
                        (self.on_audit)(entry);
                    }
                }
            }

            let pre_classification = classify_command(command)
                .map(|a| AuditClassification::from(a.classification))
                .unwrap_or(AuditClassification::ParseError);
            let mut approval_disconnect_guard = DisconnectAuditGuard {
                on_audit: Arc::clone(&self.on_audit),
                entry: Some(NewAuditLogEntry {
                    session_id: info.id.clone(),
                    session_short_id: info.short_id.clone(),
                    session_label: info.label.clone(),
                    host: info.host.clone(),
                    port: info.port,
                    command: command.to_string(),
                    executed_command: None,
                    cwd: effective_cwd_owned.clone(),
                    classification: pre_classification,
                    decision: AuditDecision::Cancelled,
                    exit_code: None,
                    detail: Some("MCP client disconnected before approval".to_string()),
                }),
            };

            let plan_outcome = resolve_command_execution_plan_detailed(
                &info,
                command,
                effective_cwd,
                &self.approvals,
            )
            .await;
            approval_disconnect_guard.disarm();

            let plan = match plan_outcome {
                CommandPlanOutcome::Ready(plan) => plan,
                CommandPlanOutcome::Rejected {
                    classification,
                    decision,
                    error,
                    detail,
                } => {
                    self.record_session_audit(
                        &info,
                        command,
                        None,
                        effective_cwd,
                        classification,
                        decision,
                        None,
                        Some(detail),
                    );
                    return Err(error);
                }
            };

            let audit_classification = AuditClassification::from(plan.classification);

            // Re-verify session is still connected and policy still permits execution after approval
            let mut current = match self.verify_session_permits_plan(&info.id, &plan) {
                Ok(curr) => curr,
                Err(err) => {
                    self.record_session_audit(
                        &info,
                        command,
                        None,
                        effective_cwd,
                        audit_classification,
                        AuditDecision::PolicyBlocked,
                        None,
                        Some(err.to_string()),
                    );
                    return Err(err);
                }
            };

            // If the approved command requires sudo elevation, prompt via Omarchy-styled Sudo Prompt
            let (command_for_wire, sudo_password) = if plan.requires_sudo {
                let sudo_request_id = Uuid::new_v4().to_string();
                let sudo_req = SudoPromptRequest {
                    request_id: sudo_request_id.clone(),
                    session_id: current.id.clone(),
                    session_short_id: current.short_id.clone(),
                    session_label: current.label.clone(),
                    host: current.host.clone(),
                    port: current.port,
                    command: plan.command_to_run.clone(),
                };
                let rx = match self.sudo_prompts.request_password(sudo_req) {
                    Ok(rx) => rx,
                    Err(err) => {
                        self.record_session_audit(
                            &current,
                            command,
                            None,
                            effective_cwd,
                            audit_classification,
                            AuditDecision::Error,
                            None,
                            Some(err.to_string()),
                        );
                        return Err(err);
                    }
                };

                struct PendingSudoGuard<'a> {
                    sudo_prompts: &'a SudoPromptQueue,
                    request_id: String,
                    armed: bool,
                }

                impl Drop for PendingSudoGuard<'_> {
                    fn drop(&mut self) {
                        if self.armed {
                            self.sudo_prompts.cancel_request(
                                &self.request_id,
                                "MCP client disconnected before sudo elevation",
                            );
                        }
                    }
                }

                let mut sudo_prompt_guard = PendingSudoGuard {
                    sudo_prompts: &self.sudo_prompts,
                    request_id: sudo_request_id,
                    armed: true,
                };
                let mut sudo_disconnect_guard = DisconnectAuditGuard {
                    on_audit: Arc::clone(&self.on_audit),
                    entry: Some(NewAuditLogEntry {
                        session_id: current.id.clone(),
                        session_short_id: current.short_id.clone(),
                        session_label: current.label.clone(),
                        host: current.host.clone(),
                        port: current.port,
                        command: command.to_string(),
                        executed_command: None,
                        cwd: effective_cwd_owned.clone(),
                        classification: audit_classification,
                        decision: AuditDecision::SudoCancelled,
                        exit_code: None,
                        detail: Some("MCP client disconnected before sudo elevation".to_string()),
                    }),
                };

                let decision_res = rx.await;
                sudo_prompt_guard.armed = false;
                sudo_disconnect_guard.disarm();

                let decision = match decision_res {
                    Ok(d) => d,
                    Err(_) => {
                        let msg = "Sudo elevation prompt was cancelled".to_string();
                        self.record_session_audit(
                            &current,
                            command,
                            None,
                            effective_cwd,
                            audit_classification,
                            AuditDecision::SudoCancelled,
                            None,
                            Some(msg.clone()),
                        );
                        return Err(AppError::Validation(msg));
                    }
                };
                match decision {
                    SudoPromptDecision::ProvidePassword(pwd) => {
                        match rewrite_sudo_for_stdin(&plan.command_to_run) {
                            Ok(rewritten) => (rewritten, Some(pwd)),
                            Err(err) => {
                                self.record_session_audit(
                                    &current,
                                    command,
                                    None,
                                    effective_cwd,
                                    audit_classification,
                                    AuditDecision::Error,
                                    None,
                                    Some(err.to_string()),
                                );
                                return Err(err);
                            }
                        }
                    }
                    SudoPromptDecision::Cancelled { reason } => {
                        let msg = format!("Sudo elevation cancelled: {reason}");
                        self.record_session_audit(
                            &current,
                            command,
                            None,
                            effective_cwd,
                            audit_classification,
                            AuditDecision::SudoCancelled,
                            None,
                            Some(msg.clone()),
                        );
                        return Err(AppError::Validation(msg));
                    }
                }
            } else {
                (plan.command_to_run.clone(), None)
            };

            // Re-verify session status and AI policy after human sudo prompt await (close TOCTOU)
            if plan.requires_sudo {
                current = match self.verify_session_permits_plan(&info.id, &plan) {
                    Ok(curr) => curr,
                    Err(err) => {
                        self.record_session_audit(
                            &info,
                            command,
                            None,
                            effective_cwd,
                            audit_classification,
                            AuditDecision::PolicyBlocked,
                            None,
                            Some(err.to_string()),
                        );
                        return Err(err);
                    }
                };
            }

            // Re-verify folder scope after approval (e.g. if user edited command or scope changed)
            if let Some(ref root) = current.ai_allowed_root {
                let scoped_cwd = effective_cwd.unwrap_or(root.as_str());
                if let Err(err) =
                    validate_command_within_root(&plan.command_to_run, scoped_cwd, root)
                {
                    self.record_session_audit(
                        &current,
                        command,
                        Some(plan.command_to_run),
                        Some(scoped_cwd),
                        audit_classification,
                        AuditDecision::PolicyBlocked,
                        None,
                        Some(err.to_string()),
                    );
                    return Err(err);
                }
            }

            let ssh = match self.sessions.get_ssh_provider(&current.id) {
                Ok(ssh) => ssh,
                Err(err) => {
                    self.record_session_audit(
                        &current,
                        command,
                        None,
                        effective_cwd,
                        audit_classification,
                        AuditDecision::Error,
                        None,
                        Some(err.to_string()),
                    );
                    return Err(err);
                }
            };
            let remote_cmd = match wrap_command_with_cwd(&command_for_wire, effective_cwd) {
                Ok(cmd) => cmd,
                Err(err) => {
                    self.record_session_audit(
                        &current,
                        command,
                        None,
                        effective_cwd,
                        audit_classification,
                        AuditDecision::Error,
                        None,
                        Some(err.to_string()),
                    );
                    return Err(err);
                }
            };
            let execution_id = Uuid::new_v4().to_string();

            // Decouple remote execution, AiMirrorPhase::End, and audit logging into a spawned
            // task so that an MCP HTTP client disconnect never drops audit persistence or leaves
            // the live mirror without an End event.
            let on_mirror = Arc::clone(&self.on_mirror);
            let on_audit = Arc::clone(&self.on_audit);
            let command_owned = command.to_string();
            let executed_command = plan.command_to_run.clone();
            let plan_decision = plan.decision;
            let plan_classification = plan.classification;

            let exec_task = tokio::spawn(async move {
                (on_mirror)(AiMirrorEventPayload {
                    execution_id: execution_id.clone(),
                    session_id: current.id.clone(),
                    phase: AiMirrorPhase::Start,
                    command: Some(executed_command.clone()),
                    cwd: effective_cwd_owned.clone(),
                    chunk: None,
                    exit_code: None,
                });

                let mirror_out = Arc::clone(&on_mirror);
                let mirror_err = Arc::clone(&on_mirror);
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
                        (on_mirror)(AiMirrorEventPayload {
                            execution_id,
                            session_id: current.id.clone(),
                            phase: AiMirrorPhase::End,
                            command: None,
                            cwd: None,
                            chunk: None,
                            exit_code: output.exit_code,
                        });
                        (on_audit)(NewAuditLogEntry {
                            session_id: current.id.clone(),
                            session_short_id: current.short_id.clone(),
                            session_label: current.label.clone(),
                            host: current.host.clone(),
                            port: current.port,
                            command: command_owned,
                            executed_command: Some(executed_command.clone()),
                            cwd: effective_cwd_owned,
                            classification: audit_classification,
                            decision: plan_decision,
                            exit_code: output.exit_code,
                            detail: None,
                        });
                        Ok(AiCommandResult {
                            stdout: output.stdout,
                            stderr: output.stderr,
                            exit_code: output.exit_code,
                            executed_command,
                            classification: plan_classification,
                        })
                    }
                    Err(err) => {
                        let err_text = err.to_string();
                        (on_mirror)(AiMirrorEventPayload {
                            execution_id,
                            session_id: current.id.clone(),
                            phase: AiMirrorPhase::End,
                            command: None,
                            cwd: None,
                            chunk: Some(err_text.clone()),
                            exit_code: Some(1),
                        });
                        (on_audit)(NewAuditLogEntry {
                            session_id: current.id.clone(),
                            session_short_id: current.short_id.clone(),
                            session_label: current.label.clone(),
                            host: current.host.clone(),
                            port: current.port,
                            command: command_owned,
                            executed_command: Some(executed_command),
                            cwd: effective_cwd_owned,
                            classification: audit_classification,
                            decision: plan_decision,
                            exit_code: None,
                            detail: Some(err_text),
                        });
                        Err(err)
                    }
                }
            });

            exec_task.await.map_err(|e| {
                AppError::Internal(format!("MCP command execution task failed: {e}"))
            })?
        })
    }
}

pub struct McpServer {
    endpoint: String,
    token: Zeroizing<String>,
    shutdown_tx: watch::Sender<bool>,
    helper_bin_dir: Option<PathBuf>,
}

impl fmt::Debug for McpServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpServer")
            .field("endpoint", &self.endpoint)
            .field("token", &"[REDACTED]")
            .field("helper_bin_dir", &self.helper_bin_dir)
            .finish()
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(ref dir) = self.helper_bin_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

const WARDEN_AI_HELPER_SCRIPT: &str = include_str!("../../scripts/warden-ai.sh");
pub const WARDEN_SKILL_MD: &str = include_str!("../../scripts/warden-skill.md");

const WARDEN_SKILL_RELATIVE_PATHS: &[&str] = &[
    ".agents/skills/warden/SKILL.md",
    ".claude/skills/warden/SKILL.md",
    ".codex/skills/warden/SKILL.md",
    ".gemini/antigravity-cli/skills/warden/SKILL.md",
];

/// Installs or updates the default `/warden` Agent Skill (`SKILL.md`) into standard
/// AI CLI skill directories under `home_dir`.
pub fn install_warden_skill_to_home(home_dir: &std::path::Path) -> AppResult<Vec<String>> {
    let mut installed = Vec::with_capacity(WARDEN_SKILL_RELATIVE_PATHS.len());
    for rel in WARDEN_SKILL_RELATIVE_PATHS {
        let target = home_dir.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let needs_write = match std::fs::read_to_string(&target) {
            Ok(existing) => existing != WARDEN_SKILL_MD,
            Err(_) => true,
        };
        if needs_write {
            std::fs::write(&target, WARDEN_SKILL_MD)?;
        }
        installed.push(target.display().to_string());
    }
    Ok(installed)
}

/// Installs the default `/warden` Agent Skill into the current user's `$HOME` skill directories.
pub fn install_warden_skill() -> AppResult<Vec<String>> {
    let home = dirs::home_dir()
        .ok_or_else(|| AppError::Internal("Could not determine home directory".to_string()))?;
    install_warden_skill_to_home(&home)
}

fn create_embedded_helper_bin_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let unique = format!(
        "warden-control-bin-{}-{}",
        std::process::id(),
        Uuid::new_v4().simple()
    );
    let bin_dir = base.join(unique);
    if std::fs::create_dir_all(&bin_dir).is_err() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin_dir, std::fs::Permissions::from_mode(0o700));
    }
    let script_path = bin_dir.join("warden-ai");
    if std::fs::write(&script_path, WARDEN_AI_HELPER_SCRIPT).is_err() {
        let _ = std::fs::remove_dir_all(&bin_dir);
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700));
    }
    let skill_path = bin_dir.join("warden-skill.md");
    if std::fs::write(&skill_path, WARDEN_SKILL_MD).is_err() {
        let _ = std::fs::remove_dir_all(&bin_dir);
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&skill_path, std::fs::Permissions::from_mode(0o600));
    }
    Some(bin_dir)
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

        let helper_bin_dir = tokio::task::spawn_blocking(create_embedded_helper_bin_dir)
            .await
            .ok()
            .flatten();

        tracing::info!(endpoint = %endpoint, "Internal MCP Server started");
        Ok(Self {
            endpoint,
            token,
            shutdown_tx,
            helper_bin_dir,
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
        let mut env = vec![
            (
                ENV_EMBEDDED_FLAG.to_string(),
                Zeroizing::new("1".to_string()),
            ),
            (
                ENV_MCP_URL.to_string(),
                Zeroizing::new(self.endpoint.clone()),
            ),
            (ENV_MCP_TOKEN.to_string(), self.token.clone()),
        ];
        if let Some(ref bin_dir) = self.helper_bin_dir {
            let existing_path = std::env::var("PATH").unwrap_or_default();
            let combined = if existing_path.is_empty() {
                bin_dir.display().to_string()
            } else {
                format!("{}:{existing_path}", bin_dir.display())
            };
            env.push(("PATH".to_string(), Zeroizing::new(combined)));
        }
        env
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
        tokio::select! {
            res = handle_jsonrpc_bytes(body, backend.as_ref()) => res,
            _ = wait_for_tcp_disconnect(&stream) => {
                tracing::debug!("MCP HTTP client disconnected before response");
                return Ok(());
            }
        }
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

async fn wait_for_tcp_disconnect(stream: &TcpStream) {
    let mut buf = [0u8; 1];
    loop {
        match stream.peek(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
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
            "name": "get_warden_context",
            "description": "Return Warden Control environment details, all AI-enabled active SSH sessions (with their AI policies and optional folder scope restrictions), and available capabilities.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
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
        "get_warden_context" => match backend.list_active_sessions() {
            Ok(sessions) => {
                let context = json!({
                    "environment": "Warden Control Embedded Local Shell",
                    "activeSessions": sessions,
                    "capabilities": {
                        "tools": [
                            "get_warden_context",
                            "list_active_sessions",
                            "read_file",
                            "list_directory",
                            "run_command"
                        ],
                        "policies": {
                            "OFF": "Session is hidden and blocked from AI access.",
                            "READ_ONLY": "AST-verified read-only commands, read_file, and list_directory are allowed automatically.",
                            "READ_WRITE_GATED": "Reads are automatic; writes/mutations pause for human approval in Warden Control."
                        },
                        "folderScope": "When a session has aiAllowedRoot set, all file reads, directory listings, and commands are restricted to that directory and its subdirectories."
                    }
                });
                let text = serde_json::to_string_pretty(&context).unwrap_or_default();
                jsonrpc_result(id, tool_success(text))
            }
            Err(err) => jsonrpc_result(id, tool_error(err.to_string())),
        },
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
                    ai_allowed_root: None,
                },
                McpActiveSession {
                    id: "sess-ro".to_string(),
                    short_id: "aabbccdd".to_string(),
                    label: "Prod Web".to_string(),
                    host: "10.0.0.10".to_string(),
                    port: 22,
                    ai_policy: AiAccessPolicy::ReadOnly,
                    ai_allowed_root: Some("/srv/app".to_string()),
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
            ai_allowed_root: None,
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

    #[tokio::test]
    async fn audit_outcomes_cover_safe_read_policy_block_approve_edit_deny_and_cancel() {
        let approvals = Arc::new(ApprovalQueue::new());
        let sudo_prompts = Arc::new(SudoPromptQueue::new());
        let recorded = Arc::new(std::sync::Mutex::new(Vec::<NewAuditLogEntry>::new()));
        let recorded_sink = Arc::clone(&recorded);
        let sessions = Arc::new(SessionManager::with_security_queues(
            Arc::clone(&approvals),
            Arc::clone(&sudo_prompts),
        ));
        let backend = SessionManagerMcpBackend::new(
            Arc::clone(&sessions),
            Arc::clone(&approvals),
            Arc::clone(&sudo_prompts),
            Arc::new(|_| {}),
            Arc::new(move |entry| {
                recorded_sink.lock().expect("audit lock").push(entry);
            }),
        );

        // Unknown / unavailable session records POLICY_BLOCKED audit entry
        let err = backend
            .run_command("nonexistent-session", "rm -rf /tmp/x", None)
            .await
            .expect_err("unknown session should fail");
        assert!(!err.to_string().is_empty());
        {
            let entries = recorded.lock().expect("audit lock");
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].decision, AuditDecision::PolicyBlocked);
            assert_eq!(
                entries[0].classification,
                AuditClassification::RequiresApproval
            );
            assert_eq!(entries[0].command, "rm -rf /tmp/x");
            assert_eq!(entries[0].executed_command, None);
        }

        // READ_ONLY policy blocks write command with structured PolicyBlocked outcome
        let ro_session = ActiveSessionInfo {
            id: "sess-ro-audit".to_string(),
            short_id: "ro01".to_string(),
            bookmark_id: None,
            label: "Staging".to_string(),
            protocol: ProtocolKind::Ssh,
            host: "10.0.0.50".to_string(),
            port: 22,
            status: SessionStatus::Connected,
            ai_policy: AiAccessPolicy::ReadOnly,
            ai_allowed_root: None,
        };
        let safe_outcome =
            resolve_command_execution_plan_detailed(&ro_session, "df -h", None, &approvals).await;
        match safe_outcome {
            CommandPlanOutcome::Ready(plan) => {
                assert_eq!(plan.decision, AuditDecision::AutoAllowed);
                assert_eq!(plan.classification, CommandClassification::SafeRead);
            }
            CommandPlanOutcome::Rejected { .. } => panic!("expected SAFE_READ Ready"),
        }

        let blocked_outcome = resolve_command_execution_plan_detailed(
            &ro_session,
            "systemctl restart nginx",
            None,
            &approvals,
        )
        .await;
        match blocked_outcome {
            CommandPlanOutcome::Rejected {
                classification,
                decision,
                ..
            } => {
                assert_eq!(classification, AuditClassification::RequiresApproval);
                assert_eq!(decision, AuditDecision::PolicyBlocked);
            }
            CommandPlanOutcome::Ready(_) => panic!("expected READ_ONLY rejection"),
        }

        // READ_WRITE_GATED: Deny produces Denied outcome
        let gated_session = ActiveSessionInfo {
            ai_policy: AiAccessPolicy::ReadWriteGated,
            ..ro_session.clone()
        };
        let approvals_task = Arc::clone(&approvals);
        let sess_clone = gated_session.clone();
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan_detailed(
                &sess_clone,
                "sudo apt upgrade -y",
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
                ApprovalDecision::Deny {
                    reason: Some("Not during peak hours".to_string()),
                },
            )
            .expect("deny");
        match handle.await.expect("join") {
            CommandPlanOutcome::Rejected {
                classification,
                decision,
                detail,
                ..
            } => {
                assert_eq!(classification, AuditClassification::RequiresApproval);
                assert_eq!(decision, AuditDecision::Denied);
                assert!(detail.contains("Not during peak hours"));
            }
            CommandPlanOutcome::Ready(_) => panic!("expected Denied"),
        }
    }

    #[tokio::test]
    async fn warden_ai_mcp_stdio_bridges_jsonrpc_over_stdin_stdout() {
        let backend = Arc::new(MockMcpBackend::with_sessions(
            vec![McpActiveSession {
                id: "sess-s21".to_string(),
                short_id: "sess-s21".to_string(),
                label: "S21".to_string(),
                host: "192.168.1.50".to_string(),
                port: 8022,
                ai_policy: AiAccessPolicy::ReadOnly,
                ai_allowed_root: None,
            }],
            HashMap::new(),
        ));
        let server = McpServer::start(backend).await.expect("start mcp server");
        let env = server.embedded_shell_env();
        let bin_dir = server
            .helper_bin_dir
            .clone()
            .expect("helper_bin_dir should be created");
        let helper_path = bin_dir.join("warden-ai");

        let mut cmd = tokio::process::Command::new(&helper_path);
        cmd.arg("mcp-stdio")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (k, v) in &env {
            cmd.env(k, v.as_str());
        }

        let mut child = cmd.spawn().expect("spawn warden-ai mcp-stdio");
        {
            let mut stdin = child.stdin.take().expect("stdin");
            let requests = concat!(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
                "\n",
                r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_active_sessions","arguments":{}}}"#,
                "\n",
            );
            stdin
                .write_all(requests.as_bytes())
                .await
                .expect("write stdin");
            stdin.shutdown().await.expect("close stdin");
        }

        let output = child.wait_with_output().await.expect("wait for helper");
        assert!(
            output.status.success(),
            "warden-ai mcp-stdio failed: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );

        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(
            lines.len(),
            2,
            "expected 2 JSON-RPC responses (notification produces none), got: {lines:?}"
        );

        let parsed: Vec<Value> = lines
            .iter()
            .map(|line| serde_json::from_str(line).expect("parse jsonrpc response"))
            .collect();
        let init_resp = parsed
            .iter()
            .find(|v| v["id"] == json!(1))
            .expect("init response");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "warden-control");

        let sessions_resp = parsed
            .iter()
            .find(|v| v["id"] == json!(2))
            .expect("sessions response");
        let text = sessions_resp["result"]["content"][0]["text"]
            .as_str()
            .expect("tool text");
        assert!(text.contains("S21"));

        // Verify direct CLI subcommands (`warden-ai sessions` and `warden-ai context`)
        for subcmd in ["sessions", "context"] {
            let mut cli = tokio::process::Command::new(&helper_path);
            cli.arg(subcmd)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            for (k, v) in &env {
                cli.env(k, v.as_str());
            }
            let out = cli.output().await.expect("run warden-ai subcmd");
            assert!(
                out.status.success(),
                "warden-ai {subcmd} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout_str = String::from_utf8_lossy(&out.stdout);
            assert!(
                stdout_str.contains("S21"),
                "warden-ai {subcmd} output should include S21, got: {stdout_str}"
            );
            let resp: Value =
                serde_json::from_slice(&out.stdout).expect("valid json from warden-ai");
            assert!(
                resp.get("jsonrpc").is_none(),
                "warden-ai {subcmd} should unwrap the JSON-RPC envelope for readable CLI output, got: {resp}"
            );
        }

        server.stop();
    }

    #[tokio::test]
    async fn dropping_approval_wait_cancels_pending_request() {
        let approvals = Arc::new(ApprovalQueue::new());
        let gated_session = ActiveSessionInfo {
            id: "sess-drop".to_string(),
            short_id: "sessdrop".to_string(),
            bookmark_id: None,
            label: "S21".to_string(),
            protocol: ProtocolKind::Ssh,
            host: "192.168.1.50".to_string(),
            port: 8022,
            status: SessionStatus::Connected,
            ai_policy: AiAccessPolicy::ReadWriteGated,
            ai_allowed_root: None,
        };

        let approvals_clone = Arc::clone(&approvals);
        let handle = tokio::spawn(async move {
            resolve_command_execution_plan_detailed(
                &gated_session,
                "llama-server --host 0.0.0.0",
                None,
                &approvals_clone,
            )
            .await
        });

        tokio::task::yield_now().await;
        assert_eq!(approvals.list_pending().expect("pending").len(), 1);

        // Simulate MCP client disconnect aborting the in-flight request
        handle.abort();
        let _ = handle.await;

        assert!(
            approvals.list_pending().expect("pending").is_empty(),
            "pending approval should be cancelled when client disconnects"
        );
    }

    #[test]
    fn warden_ai_helper_script_never_passes_token_on_curl_cmdline() {
        assert!(
            !WARDEN_AI_HELPER_SCRIPT.contains("-H \"Authorization: Bearer $WARDEN_MCP_TOKEN\""),
            "WARDEN_MCP_TOKEN must not be passed via curl -H command-line argument"
        );
        assert!(
            WARDEN_AI_HELPER_SCRIPT.contains("-K \"$hdr_file\""),
            "warden-ai helper must pass Authorization header via 0600 curl config file (-K)"
        );
    }

    #[test]
    fn install_warden_skill_writes_to_all_standard_cli_skill_dirs() {
        assert!(
            WARDEN_SKILL_MD.contains("\"session_id\""),
            "warden-skill.md must document snake_case session_id matching MCP tool schemas"
        );
        assert!(
            !WARDEN_SKILL_MD.contains("\"sessionId\""),
            "warden-skill.md must not use camelCase sessionId in MCP tool examples"
        );

        let temp_home = std::env::temp_dir().join(format!(
            "warden-skill-test-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        let paths = install_warden_skill_to_home(&temp_home).expect("install skill");
        assert_eq!(paths.len(), 4);

        for rel in WARDEN_SKILL_RELATIVE_PATHS {
            let full = temp_home.join(rel);
            assert!(full.exists(), "expected skill file at {}", full.display());
            let contents = std::fs::read_to_string(&full).expect("read skill file");
            assert_eq!(contents, WARDEN_SKILL_MD);
            assert!(contents.starts_with("---\nname: warden\n"));
            assert!(contents.contains("warden-ai context"));
            assert!(contents.contains("warden-ai call"));
        }

        // Idempotent re-install
        let paths_again = install_warden_skill_to_home(&temp_home).expect("re-install skill");
        assert_eq!(paths_again, paths);

        let _ = std::fs::remove_dir_all(&temp_home);

        // Verify `warden-ai install-skill` from the embedded helper bin dir installs identical files
        let bin_dir = create_embedded_helper_bin_dir().expect("create helper bin dir");
        let cli_home = std::env::temp_dir().join(format!(
            "warden-skill-cli-test-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        let output = std::process::Command::new(bin_dir.join("warden-ai"))
            .arg("install-skill")
            .env("HOME", &cli_home)
            .output()
            .expect("run warden-ai install-skill");
        assert!(
            output.status.success(),
            "warden-ai install-skill failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for rel in WARDEN_SKILL_RELATIVE_PATHS {
            let full = cli_home.join(rel);
            let contents = std::fs::read_to_string(&full).expect("read cli-installed skill");
            assert_eq!(contents, WARDEN_SKILL_MD);
        }

        let _ = std::fs::remove_dir_all(&cli_home);
        let _ = std::fs::remove_dir_all(&bin_dir);
    }
}

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::local_shell::{DisconnectCallback, LocalShellProvider, OutputCallback};
use crate::providers::sftp::{
    resolve_cd_target, CdHeuristicTracker, Osc7Parser, SftpClient, SftpSessionStatus,
};
use crate::providers::ssh::SshProvider;
use crate::providers::{ProtocolKind, SessionProvider};
use crate::security::approval::ApprovalQueue;
use crate::security::sudo::SudoPromptQueue;
use crate::telemetry::{
    spawn_telemetry_collector, TelemetryCallback, TelemetryHandle, TelemetrySnapshot,
};
use crate::vault::bookmarks::SessionBookmark;
use crate::vault::credentials::ResolvedCredentialSecret;
use crate::vault::VaultService;

pub const TERMINAL_OUTPUT_EVENT: &str = "terminal-output";
pub const SESSION_STATUS_EVENT: &str = "session-status-changed";
pub const SESSION_POLICY_EVENT: &str = "session-policy-changed";

pub type CwdChangedCallback = Arc<dyn Fn(String, String, &'static str) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiAccessPolicy {
    Off,
    ReadOnly,
    ReadWriteGated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSessionInfo {
    pub id: String,
    pub short_id: String,
    pub bookmark_id: Option<String>,
    pub label: String,
    pub protocol: ProtocolKind,
    pub host: String,
    pub port: u16,
    pub status: SessionStatus,
    pub ai_policy: AiAccessPolicy,
    pub ai_allowed_root: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutputPayload {
    pub session_id: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatusPayload {
    pub session_id: String,
    pub status: SessionStatus,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPolicyPayload {
    pub session_id: String,
    pub ai_policy: AiAccessPolicy,
    pub ai_allowed_root: Option<String>,
}

fn short_id_from_uuid(session_id: &str) -> String {
    session_id.chars().filter(|c| *c != '-').take(8).collect()
}

#[derive(Debug, Default)]
struct SessionCwdState {
    home_path: Option<String>,
    current_path: Option<String>,
    previous_path: Option<String>,
}

impl SessionCwdState {
    fn set_current(&mut self, next: String) -> bool {
        if self.current_path.as_deref() == Some(next.as_str()) {
            return false;
        }
        self.previous_path = self.current_path.take();
        self.current_path = Some(next);
        true
    }
}

struct ManagedSession {
    info: ActiveSessionInfo,
    provider: Arc<dyn SessionProvider>,
    ssh_provider: Option<Arc<SshProvider>>,
    sftp: Option<Arc<SftpClient>>,
    cwd_state: Arc<Mutex<SessionCwdState>>,
    cd_tracker: Mutex<CdHeuristicTracker>,
    on_cwd_changed: Option<CwdChangedCallback>,
    telemetry_handle: Option<TelemetryHandle>,
    latest_telemetry: Arc<Mutex<Option<TelemetrySnapshot>>>,
}

#[derive(Default)]
pub struct SessionManager {
    sessions: Mutex<HashMap<String, ManagedSession>>,
    active_transfers: Mutex<HashMap<String, (String, Arc<AtomicBool>)>>,
    approval_queue: Option<Arc<ApprovalQueue>>,
    sudo_queue: Option<Arc<SudoPromptQueue>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_approval_queue(approval_queue: Arc<ApprovalQueue>) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            active_transfers: Mutex::new(HashMap::new()),
            approval_queue: Some(approval_queue),
            sudo_queue: None,
        }
    }

    pub fn with_security_queues(
        approval_queue: Arc<ApprovalQueue>,
        sudo_queue: Arc<SudoPromptQueue>,
    ) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            active_transfers: Mutex::new(HashMap::new()),
            approval_queue: Some(approval_queue),
            sudo_queue: Some(sudo_queue),
        }
    }

    pub fn register_transfer(&self, transfer_id: &str, session_id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active_transfers.lock() {
            guard.insert(
                transfer_id.to_string(),
                (session_id.to_string(), Arc::clone(&flag)),
            );
        }
        flag
    }

    pub fn finish_transfer(&self, transfer_id: &str) {
        if let Ok(mut guard) = self.active_transfers.lock() {
            guard.remove(transfer_id);
        }
    }

    pub fn cancel_transfer(&self, transfer_id: &str) -> bool {
        if let Ok(guard) = self.active_transfers.lock() {
            if let Some((_, flag)) = guard.get(transfer_id) {
                flag.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    pub fn cancel_session_transfers(&self, session_id: &str) -> usize {
        let mut count = 0;
        if let Ok(guard) = self.active_transfers.lock() {
            for (sid, flag) in guard.values() {
                if sid == session_id {
                    flag.store(true, Ordering::Relaxed);
                    count += 1;
                }
            }
        }
        count
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_local_shell(
        &self,
        label: String,
        cwd: Option<&str>,
        extra_env: &[(String, Zeroizing<String>)],
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let out_id = session_id.clone();
        let disc_id = session_id.clone();

        let output_cb: OutputCallback = Arc::new(move |bytes| on_output(out_id.clone(), bytes));
        let disconnect_cb: DisconnectCallback =
            Arc::new(move |reason| on_disconnect(disc_id.clone(), reason));

        let provider =
            LocalShellProvider::spawn(cwd, extra_env, cols, rows, output_cb, disconnect_cb)?;

        let info = ActiveSessionInfo {
            id: session_id.clone(),
            short_id: short_id_from_uuid(&session_id),
            bookmark_id: None,
            label,
            protocol: ProtocolKind::Shell,
            host: "localhost".to_string(),
            port: 0,
            status: SessionStatus::Connected,
            // Inviolable rule: every Active Session starts with AI policy OFF
            ai_policy: AiAccessPolicy::Off,
            ai_allowed_root: None,
        };

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::new(provider),
                ssh_provider: None,
                sftp: None,
                cwd_state: Arc::new(Mutex::new(SessionCwdState::default())),
                cd_tracker: Mutex::new(CdHeuristicTracker::new()),
                on_cwd_changed: None,
                telemetry_handle: None,
                latest_telemetry: Arc::new(Mutex::new(None)),
            },
        );
        Ok(info)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open_bookmark(
        &self,
        vault: Arc<Mutex<VaultService>>,
        bookmark_id: String,
        local_shell_env: &[(String, Zeroizing<String>)],
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
        on_cwd_changed: CwdChangedCallback,
        on_telemetry: TelemetryCallback,
    ) -> AppResult<ActiveSessionInfo> {
        let vault_for_read = Arc::clone(&vault);
        let (bookmark, resolved_cred) = tokio::task::spawn_blocking(move || {
            let guard = vault_for_read
                .lock()
                .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
            let bm = guard.get_bookmark(&bookmark_id)?;
            let cred = match bm.credential_id.as_deref() {
                Some(cid) => Some(guard.resolve_credential_secret(cid)?),
                None => None,
            };
            Ok::<_, AppError>((bm, cred))
        })
        .await
        .map_err(|e| AppError::Internal(format!("Vault read task failed: {e}")))??;

        match bookmark.protocol {
            ProtocolKind::Shell => self.open_local_shell(
                bookmark.name,
                None,
                local_shell_env,
                cols,
                rows,
                on_output,
                on_disconnect,
            ),
            ProtocolKind::Ssh => {
                let credential = resolved_cred.ok_or_else(|| {
                    AppError::Validation(
                        "Link a User Credential to this bookmark before connecting".to_string(),
                    )
                })?;
                self.open_ssh_session(
                    &bookmark,
                    credential,
                    vault,
                    cols,
                    rows,
                    on_output,
                    on_disconnect,
                    on_cwd_changed,
                    on_telemetry,
                )
                .await
            }
            ProtocolKind::Sftp => {
                let credential = resolved_cred.ok_or_else(|| {
                    AppError::Validation(
                        "Link a User Credential to this SFTP bookmark before connecting"
                            .to_string(),
                    )
                })?;
                self.open_sftp_session(&bookmark, credential, vault, on_disconnect)
                    .await
            }
            other => Err(AppError::Validation(format!(
                "Protocol {} is not available in V1",
                other.metadata().name
            ))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open_ssh_session(
        &self,
        bookmark: &SessionBookmark,
        credential: ResolvedCredentialSecret,
        vault: Arc<Mutex<VaultService>>,
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
        on_cwd_changed: CwdChangedCallback,
        on_telemetry: TelemetryCallback,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let out_id = session_id.clone();
        let disc_id = session_id.clone();

        let cwd_state = Arc::new(Mutex::new(SessionCwdState::default()));
        let osc7_parser = Arc::new(Mutex::new(Osc7Parser::new()));
        let cwd_state_for_osc7 = Arc::clone(&cwd_state);
        let cwd_cb_for_osc7 = Arc::clone(&on_cwd_changed);

        let output_cb: OutputCallback = Arc::new(move |bytes| {
            if let Ok(mut parser) = osc7_parser.lock() {
                let paths = parser.feed(&bytes);
                for path in paths {
                    let changed = cwd_state_for_osc7
                        .lock()
                        .map(|mut s| s.set_current(path.clone()))
                        .unwrap_or(false);
                    if changed {
                        cwd_cb_for_osc7(out_id.clone(), path, "osc7");
                    }
                }
            }
            on_output(out_id.clone(), bytes);
        });
        let disconnect_cb: DisconnectCallback =
            Arc::new(move |reason| on_disconnect(disc_id.clone(), reason));

        let provider = Arc::new(
            SshProvider::connect(
                &bookmark.host,
                bookmark.port,
                credential,
                vault,
                cols,
                rows,
                output_cb,
                disconnect_cb,
            )
            .await?,
        );

        // Automatically initialize parallel SFTP subsystem; degrade silently if host doesn't support it
        let sftp = match SftpClient::from_ssh_handle(&provider.ssh_handle()).await {
            Ok(client) => {
                let home = client.home_path().to_string();
                if let Ok(mut state) = cwd_state.lock() {
                    state.home_path = Some(home.clone());
                    if state.current_path.is_none() {
                        state.current_path = Some(home);
                    }
                }
                Some(Arc::new(client))
            }
            Err(err) => {
                tracing::warn!(
                    host = %bookmark.host,
                    port = bookmark.port,
                    "SFTP subsystem unavailable for SSH session (degrading gracefully): {err}"
                );
                None
            }
        };

        let latest_telemetry = Arc::new(Mutex::new(None));
        let latest_for_cb = Arc::clone(&latest_telemetry);
        let telemetry_cb: TelemetryCallback = Arc::new(move |snapshot| {
            if let Ok(mut guard) = latest_for_cb.lock() {
                *guard = Some(snapshot.clone());
            }
            on_telemetry(snapshot);
        });
        let telemetry_handle = Some(spawn_telemetry_collector(
            session_id.clone(),
            Arc::clone(&provider),
            telemetry_cb,
        ));

        let info = ActiveSessionInfo {
            id: session_id.clone(),
            short_id: short_id_from_uuid(&session_id),
            bookmark_id: Some(bookmark.id.clone()),
            label: bookmark.name.clone(),
            protocol: ProtocolKind::Ssh,
            host: bookmark.host.clone(),
            port: bookmark.port,
            status: SessionStatus::Connected,
            // Inviolable rule: every Active Session starts with AI policy OFF
            ai_policy: AiAccessPolicy::Off,
            ai_allowed_root: None,
        };

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::clone(&provider) as Arc<dyn SessionProvider>,
                ssh_provider: Some(provider),
                sftp,
                cwd_state,
                cd_tracker: Mutex::new(CdHeuristicTracker::new()),
                on_cwd_changed: Some(on_cwd_changed),
                telemetry_handle,
                latest_telemetry,
            },
        );
        Ok(info)
    }

    pub async fn open_sftp_session(
        &self,
        bookmark: &SessionBookmark,
        credential: ResolvedCredentialSecret,
        vault: Arc<Mutex<VaultService>>,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let disc_id = session_id.clone();
        let disconnect_cb: DisconnectCallback =
            Arc::new(move |reason| on_disconnect(disc_id.clone(), reason));
        let provider = Arc::new(
            SshProvider::connect_sftp_only(
                &bookmark.host,
                bookmark.port,
                credential,
                vault,
                disconnect_cb,
            )
            .await?,
        );
        let sftp = Arc::new(SftpClient::from_ssh_handle(&provider.ssh_handle()).await?);
        let home = sftp.home_path().to_string();

        let cwd_state = Arc::new(Mutex::new(SessionCwdState {
            home_path: Some(home.clone()),
            current_path: Some(home),
            previous_path: None,
        }));

        let info = ActiveSessionInfo {
            id: session_id.clone(),
            short_id: short_id_from_uuid(&session_id),
            bookmark_id: Some(bookmark.id.clone()),
            label: bookmark.name.clone(),
            protocol: ProtocolKind::Sftp,
            host: bookmark.host.clone(),
            port: bookmark.port,
            status: SessionStatus::Connected,
            ai_policy: AiAccessPolicy::Off,
            ai_allowed_root: None,
        };

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::clone(&provider) as Arc<dyn SessionProvider>,
                ssh_provider: Some(provider),
                sftp: Some(sftp),
                cwd_state,
                cd_tracker: Mutex::new(CdHeuristicTracker::new()),
                on_cwd_changed: None,
                telemetry_handle: None,
                latest_telemetry: Arc::new(Mutex::new(None)),
            },
        );
        Ok(info)
    }

    pub fn write_input(&self, session_id: &str, data: &[u8]) -> AppResult<()> {
        let (provider, heuristic_check) = {
            let guard = self
                .sessions
                .lock()
                .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
            let session = guard.get(session_id).ok_or_else(|| {
                AppError::NotFound(format!("Active session not found: {session_id}"))
            })?;

            let provider = Arc::clone(&session.provider);
            let heuristic = if session.info.protocol == ProtocolKind::Ssh {
                let target = session
                    .cd_tracker
                    .lock()
                    .ok()
                    .and_then(|mut t| t.feed_input(data));
                match (
                    target,
                    session.sftp.as_ref(),
                    session.on_cwd_changed.as_ref(),
                ) {
                    (Some(cd_target), Some(sftp), Some(cb)) => Some((
                        cd_target,
                        Arc::clone(sftp),
                        Arc::clone(&session.cwd_state),
                        Arc::clone(cb),
                    )),
                    _ => None,
                }
            } else {
                None
            };
            (provider, heuristic)
        };

        provider.write_input(data)?;

        if let Some((cd_target, sftp, cwd_state, on_cwd_changed)) = heuristic_check {
            let sid = session_id.to_string();
            let task = async move {
                let candidate = {
                    let Ok(state) = cwd_state.lock() else {
                        return;
                    };
                    let home = state.home_path.as_deref().unwrap_or("/");
                    let current = state.current_path.as_deref().unwrap_or(home);
                    resolve_cd_target(&cd_target, current, state.previous_path.as_deref(), home)
                };

                let Some(candidate) = candidate else {
                    return;
                };

                // Silently confirm via SFTP without touching the PTY
                if let Ok(resolved) = sftp.canonicalize(&candidate).await {
                    if sftp.is_dir(&resolved).await.unwrap_or(false) {
                        let changed = cwd_state
                            .lock()
                            .map(|mut s| s.set_current(resolved.clone()))
                            .unwrap_or(false);
                        if changed {
                            on_cwd_changed(sid, resolved, "heuristic");
                        }
                    }
                }
            };
            tauri::async_runtime::spawn(task);
        }

        Ok(())
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let provider = self.get_provider(session_id)?;
        provider.resize(cols, rows)
    }

    pub fn mark_disconnected(&self, session_id: &str) {
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(session) = guard.get_mut(session_id) {
                session.info.status = SessionStatus::Disconnected;
                if let Some(ref handle) = session.telemetry_handle {
                    handle.stop();
                }
            }
        }
        if let Some(ref queue) = self.approval_queue {
            queue.cancel_for_session(session_id, "SSH session disconnected");
        }
        if let Some(ref queue) = self.sudo_queue {
            queue.cancel_for_session(session_id, "SSH session disconnected");
        }
    }

    pub fn close_session(&self, session_id: &str) -> AppResult<()> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        if let Some(session) = guard.remove(session_id) {
            if let Some(ref handle) = session.telemetry_handle {
                handle.stop();
            }
            let _ = session.provider.close();
        }
        drop(guard);
        if let Some(ref queue) = self.approval_queue {
            queue.cancel_for_session(session_id, "Session tab closed");
        }
        if let Some(ref queue) = self.sudo_queue {
            queue.cancel_for_session(session_id, "Session tab closed");
        }
        Ok(())
    }

    pub fn get_telemetry_snapshot(&self, session_id: &str) -> AppResult<Option<TelemetrySnapshot>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;
        let snap = session
            .latest_telemetry
            .lock()
            .map(|g| g.clone())
            .unwrap_or(None);
        Ok(snap)
    }

    pub fn list_sessions(&self) -> AppResult<Vec<ActiveSessionInfo>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        Ok(guard.values().map(|s| s.info.clone()).collect())
    }

    pub fn list_active_ssh_sessions(&self, include_off: bool) -> AppResult<Vec<ActiveSessionInfo>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let mut sessions: Vec<ActiveSessionInfo> = guard
            .values()
            .filter(|s| {
                s.info.protocol == ProtocolKind::Ssh
                    && s.info.status == SessionStatus::Connected
                    && (include_off || s.info.ai_policy != AiAccessPolicy::Off)
            })
            .map(|s| s.info.clone())
            .collect();
        sessions.sort_by(|a, b| a.label.cmp(&b.label).then(a.short_id.cmp(&b.short_id)));
        Ok(sessions)
    }

    pub fn resolve_session_id(&self, id_or_short: &str) -> AppResult<String> {
        let trimmed = id_or_short.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation(
                "Session ID cannot be empty".to_string(),
            ));
        }
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        if guard.contains_key(trimmed) {
            return Ok(trimmed.to_string());
        }
        let mut matches = guard
            .values()
            .filter(|s| s.info.short_id.eq_ignore_ascii_case(trimmed))
            .map(|s| s.info.id.clone());
        match (matches.next(), matches.next()) {
            (Some(found), None) => Ok(found),
            (Some(_), Some(_)) => Err(AppError::Validation(format!(
                "Ambiguous short session ID: {trimmed}"
            ))),
            (None, _) => Err(AppError::NotFound(format!(
                "Active session not found: {trimmed}"
            ))),
        }
    }

    pub fn get_session_info(&self, id_or_short: &str) -> AppResult<ActiveSessionInfo> {
        let session_id = self.resolve_session_id(id_or_short)?;
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        guard
            .get(&session_id)
            .map(|s| s.info.clone())
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))
    }

    pub fn set_ai_policy(
        &self,
        id_or_short: &str,
        policy: AiAccessPolicy,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = self.resolve_session_id(id_or_short)?;
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get_mut(&session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;
        if session.info.protocol != ProtocolKind::Ssh && policy != AiAccessPolicy::Off {
            return Err(AppError::Validation(
                "AI access policy can only be enabled on SSH sessions".to_string(),
            ));
        }
        if session.info.status != SessionStatus::Connected && policy != AiAccessPolicy::Off {
            return Err(AppError::Validation(
                "AI access policy cannot be enabled on a disconnected session".to_string(),
            ));
        }
        session.info.ai_policy = policy;
        let updated = session.info.clone();
        drop(guard);
        if policy != AiAccessPolicy::ReadWriteGated {
            if let Some(ref queue) = self.approval_queue {
                queue.cancel_for_session(
                    &session_id,
                    "Session AI policy downgraded from READ_WRITE_GATED",
                );
            }
            if let Some(ref queue) = self.sudo_queue {
                queue.cancel_for_session(
                    &session_id,
                    "Session AI policy downgraded from READ_WRITE_GATED",
                );
            }
        }
        Ok(updated)
    }

    pub fn set_ai_allowed_root(
        &self,
        session_id_or_short: &str,
        allowed_root: Option<String>,
    ) -> AppResult<ActiveSessionInfo> {
        let normalized = match allowed_root {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    if trimmed.contains('\0') {
                        return Err(AppError::Validation(
                            "Allowed AI folder path cannot contain NUL bytes".to_string(),
                        ));
                    }
                    if !trimmed.starts_with('/') {
                        return Err(AppError::Validation(
                            "Allowed AI folder path must be an absolute path".to_string(),
                        ));
                    }
                    Some(crate::security::normalize_posix_path(trimmed))
                }
            }
            None => None,
        };

        let session_id = self.resolve_session_id(session_id_or_short)?;
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get_mut(&session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;
        if session.info.protocol != ProtocolKind::Ssh && normalized.is_some() {
            return Err(AppError::Validation(
                "AI folder scope can only be configured on SSH sessions".to_string(),
            ));
        }
        session.info.ai_allowed_root = normalized;
        Ok(session.info.clone())
    }

    pub fn get_sftp_client(&self, session_id: &str) -> AppResult<Arc<SftpClient>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;
        session.sftp.as_ref().map(Arc::clone).ok_or_else(|| {
            AppError::Validation("SFTP is not available for this session".to_string())
        })
    }

    pub fn get_sftp_status(&self, session_id: &str) -> AppResult<SftpSessionStatus> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;

        let (current_path, home_path) = session
            .cwd_state
            .lock()
            .map(|s| (s.current_path.clone(), s.home_path.clone()))
            .unwrap_or((None, None));

        Ok(SftpSessionStatus {
            available: session.sftp.is_some(),
            current_path,
            home_path,
        })
    }

    pub fn update_session_cwd(&self, session_id: &str, path: String) {
        if let Ok(guard) = self.sessions.lock() {
            if let Some(session) = guard.get(session_id) {
                if let Ok(mut state) = session.cwd_state.lock() {
                    let _ = state.set_current(path);
                }
            }
        }
    }

    pub fn get_ssh_provider(&self, session_id: &str) -> AppResult<Arc<SshProvider>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))?;
        session
            .ssh_provider
            .as_ref()
            .map(Arc::clone)
            .ok_or_else(|| AppError::Validation("Session is not an SSH connection".to_string()))
    }

    fn get_provider(&self, session_id: &str) -> AppResult<Arc<dyn SessionProvider>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("SessionManager lock poisoned".to_string()))?;
        guard
            .get(session_id)
            .map(|s| Arc::clone(&s.provider))
            .ok_or_else(|| AppError::NotFound(format!("Active session not found: {session_id}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyProvider;

    impl SessionProvider for DummyProvider {
        fn protocol(&self) -> ProtocolKind {
            ProtocolKind::Ssh
        }

        fn write_input(&self, _data: &[u8]) -> AppResult<()> {
            Ok(())
        }

        fn resize(&self, _cols: u16, _rows: u16) -> AppResult<()> {
            Ok(())
        }

        fn close(&self) -> AppResult<()> {
            Ok(())
        }
    }

    fn insert_mock_ssh_session(
        manager: &SessionManager,
        label: &str,
        host: &str,
    ) -> ActiveSessionInfo {
        let session_id = Uuid::new_v4().to_string();
        let info = ActiveSessionInfo {
            id: session_id.clone(),
            short_id: short_id_from_uuid(&session_id),
            bookmark_id: Some(format!("bm-{label}")),
            label: label.to_string(),
            protocol: ProtocolKind::Ssh,
            host: host.to_string(),
            port: 22,
            status: SessionStatus::Connected,
            ai_policy: AiAccessPolicy::Off,
            ai_allowed_root: None,
        };
        let mut guard = manager.sessions.lock().expect("lock");
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::new(DummyProvider),
                ssh_provider: None,
                sftp: None,
                cwd_state: Arc::new(Mutex::new(SessionCwdState::default())),
                cd_tracker: Mutex::new(CdHeuristicTracker::new()),
                on_cwd_changed: None,
                telemetry_handle: None,
                latest_telemetry: Arc::new(Mutex::new(None)),
            },
        );
        info
    }

    #[test]
    fn ssh_sessions_start_off_and_update_ai_policy_by_id_or_short_id() {
        let manager = SessionManager::new();
        let prod = insert_mock_ssh_session(&manager, "Prod Web", "10.0.0.10");
        let db = insert_mock_ssh_session(&manager, "Staging DB", "10.0.0.20");

        assert_eq!(prod.short_id.len(), 8);
        assert!(!prod.short_id.contains('-'));
        assert_eq!(prod.ai_policy, AiAccessPolicy::Off);
        assert_eq!(db.ai_policy, AiAccessPolicy::Off);

        // OFF sessions are never returned when include_off = false
        assert!(manager
            .list_active_ssh_sessions(false)
            .expect("list enabled")
            .is_empty());
        assert_eq!(
            manager
                .list_active_ssh_sessions(true)
                .expect("list all")
                .len(),
            2
        );

        // Update via full ID
        let updated = manager
            .set_ai_policy(&prod.id, AiAccessPolicy::ReadOnly)
            .expect("set read only");
        assert_eq!(updated.ai_policy, AiAccessPolicy::ReadOnly);

        // Update via short ID
        let updated_gated = manager
            .set_ai_policy(&db.short_id, AiAccessPolicy::ReadWriteGated)
            .expect("set gated via short_id");
        assert_eq!(updated_gated.ai_policy, AiAccessPolicy::ReadWriteGated);

        let enabled = manager
            .list_active_ssh_sessions(false)
            .expect("list enabled");
        assert_eq!(enabled.len(), 2);
        assert_eq!(enabled[0].label, "Prod Web");
        assert_eq!(enabled[1].label, "Staging DB");

        // Disconnecting removes it from active connected SSH list and blocks enabling policy
        manager.mark_disconnected(&prod.id);
        assert!(manager
            .set_ai_policy(&prod.id, AiAccessPolicy::ReadOnly)
            .is_err());
        let enabled_after_disc = manager
            .list_active_ssh_sessions(false)
            .expect("list enabled after disconnect");
        assert_eq!(enabled_after_disc.len(), 1);
        assert_eq!(enabled_after_disc[0].id, db.id);
    }

    #[test]
    fn local_shell_cannot_enable_ai_access_policy() {
        let manager = SessionManager::new();
        let shell = manager
            .open_local_shell(
                "Local Shell".to_string(),
                None,
                &[],
                80,
                24,
                |_id, _bytes| {},
                |_id, _reason| {},
            )
            .expect("open local shell");

        let err = manager
            .set_ai_policy(&shell.id, AiAccessPolicy::ReadOnly)
            .expect_err("local shell should reject AI policy");
        match err {
            AppError::Validation(msg) => assert!(msg.contains("SSH"), "unexpected: {msg}"),
            other => panic!("expected Validation error, got {other:?}"),
        }
        manager.close_session(&shell.id).expect("close");
    }

    #[test]
    fn new_local_shell_starts_with_ai_policy_off_and_closes_cleanly() {
        let manager = SessionManager::new();
        let info = manager
            .open_local_shell(
                "Local Shell".to_string(),
                None,
                &[],
                80,
                24,
                |_id, _bytes| {},
                |_id, _reason| {},
            )
            .expect("open local shell");

        assert_eq!(info.ai_policy, AiAccessPolicy::Off);
        assert_eq!(info.status, SessionStatus::Connected);
        assert_eq!(manager.list_sessions().expect("list").len(), 1);

        let sftp_status = manager.get_sftp_status(&info.id).expect("sftp status");
        assert!(!sftp_status.available);

        manager.resize(&info.id, 120, 40).expect("resize");
        manager.close_session(&info.id).expect("close");
        assert!(manager.list_sessions().expect("list empty").is_empty());
    }

    #[tokio::test]
    async fn open_bookmark_requires_credential_for_sftp_bookmarks() {
        use crate::vault::bookmarks::BookmarkInput;
        use crate::vault::crypto::Argon2Config;
        use std::time::{SystemTime, UNIX_EPOCH};
        use zeroize::Zeroizing;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("warden-sftp-check-{nanos}.db"));
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("master-sftp-123".to_string()))
            .expect("create vault");
        let bm = vault
            .create_bookmark(BookmarkInput {
                name: "Prod Files".to_string(),
                folder: None,
                protocol: ProtocolKind::Sftp,
                host: "10.0.0.10".to_string(),
                port: 22,
                credential_id: None,
            })
            .expect("create sftp bookmark");

        let vault = Arc::new(Mutex::new(vault));
        let manager = SessionManager::new();
        let err = manager
            .open_bookmark(
                vault,
                bm.id,
                &[],
                80,
                24,
                |_id, _bytes| {},
                |_id, _reason| {},
                Arc::new(|_id, _path, _src| {}),
                Arc::new(|_snap| {}),
            )
            .await
            .expect_err("sftp bookmark without credential should fail validation");

        match err {
            AppError::Validation(msg) => assert!(msg.contains("Credential"), "unexpected: {msg}"),
            other => panic!("expected Validation error, got {other:?}"),
        }

        let _ = std::fs::remove_file(&path);
    }
}

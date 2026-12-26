use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::mcp::McpServerStatus;
use crate::providers::sftp::{SftpCwdPayload, SFTP_CWD_CHANGED_EVENT};
use crate::session_manager::{
    ActiveSessionInfo, AiAccessPolicy, SessionPolicyPayload, SessionStatus, SessionStatusPayload,
    TerminalOutputPayload, SESSION_POLICY_EVENT, SESSION_STATUS_EVENT, TERMINAL_OUTPUT_EVENT,
};
use crate::telemetry::{TelemetrySnapshot, TELEMETRY_UPDATE_EVENT};
use crate::{McpServerState, SessionManagerState, VaultState};
use zeroize::Zeroizing;

fn read_mcp_shell_env(
    mcp: &State<'_, McpServerState>,
) -> AppResult<Vec<(String, Zeroizing<String>)>> {
    let guard = mcp
        .0
        .lock()
        .map_err(|_| AppError::Internal("MCP server state lock poisoned".to_string()))?;
    Ok(guard
        .as_ref()
        .map(|srv| srv.embedded_shell_env())
        .unwrap_or_default())
}

#[tauri::command]
pub fn session_open_local_shell(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    mcp: State<'_, McpServerState>,
    label: Option<String>,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
) -> AppResult<ActiveSessionInfo> {
    let app_out = app.clone();
    let app_disc = app.clone();
    let manager_disc = Arc::clone(&sessions.0);
    let extra_env = read_mcp_shell_env(&mcp)?;

    sessions.0.open_local_shell(
        label.unwrap_or_else(|| "Local Shell".to_string()),
        cwd.as_deref(),
        &extra_env,
        cols,
        rows,
        move |session_id, bytes| {
            let _ = app_out.emit(
                TERMINAL_OUTPUT_EVENT,
                TerminalOutputPayload { session_id, bytes },
            );
        },
        move |session_id, reason| {
            manager_disc.mark_disconnected(&session_id);
            let _ = app_disc.emit(
                SESSION_STATUS_EVENT,
                SessionStatusPayload {
                    session_id,
                    status: SessionStatus::Disconnected,
                    reason: Some(reason),
                },
            );
        },
    )
}

#[tauri::command]
pub async fn session_open_bookmark(
    app: AppHandle,
    vault: State<'_, VaultState>,
    sessions: State<'_, SessionManagerState>,
    mcp: State<'_, McpServerState>,
    bookmark_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<ActiveSessionInfo> {
    let app_out = app.clone();
    let app_disc = app.clone();
    let app_cwd = app.clone();
    let app_tel = app.clone();
    let manager_disc = Arc::clone(&sessions.0);
    let local_shell_env = read_mcp_shell_env(&mcp)?;

    sessions
        .0
        .open_bookmark(
            Arc::clone(&vault.0),
            bookmark_id,
            &local_shell_env,
            cols,
            rows,
            move |session_id, bytes| {
                let _ = app_out.emit(
                    TERMINAL_OUTPUT_EVENT,
                    TerminalOutputPayload { session_id, bytes },
                );
            },
            move |session_id, reason| {
                manager_disc.mark_disconnected(&session_id);
                let _ = app_disc.emit(
                    SESSION_STATUS_EVENT,
                    SessionStatusPayload {
                        session_id,
                        status: SessionStatus::Disconnected,
                        reason: Some(reason),
                    },
                );
            },
            Arc::new(move |session_id, path, source| {
                let _ = app_cwd.emit(
                    SFTP_CWD_CHANGED_EVENT,
                    SftpCwdPayload {
                        session_id,
                        path,
                        source: source.to_string(),
                    },
                );
            }),
            Arc::new(move |snapshot| {
                let _ = app_tel.emit(TELEMETRY_UPDATE_EVENT, snapshot);
            }),
        )
        .await
}

#[tauri::command]
pub fn session_write_input(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    sessions.0.write_input(&session_id, data.as_bytes())
}

#[tauri::command]
pub fn session_resize(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    sessions.0.resize(&session_id, cols, rows)
}

#[tauri::command]
pub fn session_close(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
) -> AppResult<()> {
    sessions.0.close_session(&session_id)
}

#[tauri::command]
pub fn session_list(sessions: State<'_, SessionManagerState>) -> AppResult<Vec<ActiveSessionInfo>> {
    sessions.0.list_sessions()
}

#[tauri::command]
pub fn session_list_active_ssh(
    sessions: State<'_, SessionManagerState>,
    include_off: Option<bool>,
) -> AppResult<Vec<ActiveSessionInfo>> {
    sessions
        .0
        .list_active_ssh_sessions(include_off.unwrap_or(true))
}

#[tauri::command]
pub fn session_set_ai_policy(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    policy: AiAccessPolicy,
) -> AppResult<ActiveSessionInfo> {
    let updated = sessions.0.set_ai_policy(&session_id, policy)?;
    let _ = app.emit(
        SESSION_POLICY_EVENT,
        SessionPolicyPayload {
            session_id: updated.id.clone(),
            ai_policy: updated.ai_policy,
            ai_allowed_root: updated.ai_allowed_root.clone(),
        },
    );
    Ok(updated)
}

#[tauri::command]
pub fn session_set_ai_scope(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    allowed_root: Option<String>,
) -> AppResult<ActiveSessionInfo> {
    let updated = sessions.0.set_ai_allowed_root(&session_id, allowed_root)?;
    let _ = app.emit(
        SESSION_POLICY_EVENT,
        SessionPolicyPayload {
            session_id: updated.id.clone(),
            ai_policy: updated.ai_policy,
            ai_allowed_root: updated.ai_allowed_root.clone(),
        },
    );
    Ok(updated)
}

#[tauri::command]
pub fn telemetry_get_snapshot(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
) -> AppResult<Option<TelemetrySnapshot>> {
    sessions.0.get_telemetry_snapshot(&session_id)
}

#[tauri::command]
pub fn mcp_get_status(mcp: State<'_, McpServerState>) -> AppResult<McpServerStatus> {
    let guard = mcp
        .0
        .lock()
        .map_err(|_| AppError::Internal("MCP server state lock poisoned".to_string()))?;
    Ok(guard
        .as_ref()
        .map(|srv| srv.status())
        .unwrap_or_else(|| McpServerStatus {
            running: false,
            endpoint: String::new(),
        }))
}

#[tauri::command]
pub async fn mcp_install_warden_skill() -> AppResult<Vec<String>> {
    tokio::task::spawn_blocking(crate::mcp::install_warden_skill)
        .await
        .map_err(|e| AppError::Internal(format!("Skill installation task failed: {e}")))?
}

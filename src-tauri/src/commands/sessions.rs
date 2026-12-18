use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::providers::sftp::{SftpCwdPayload, SFTP_CWD_CHANGED_EVENT};
use crate::session_manager::{
    ActiveSessionInfo, SessionStatus, SessionStatusPayload, TerminalOutputPayload,
    SESSION_STATUS_EVENT, TERMINAL_OUTPUT_EVENT,
};
use crate::telemetry::{TelemetrySnapshot, TELEMETRY_UPDATE_EVENT};
use crate::{SessionManagerState, VaultState};

#[tauri::command]
pub fn session_open_local_shell(
    app: AppHandle,
    sessions: State<'_, SessionManagerState>,
    label: Option<String>,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
) -> AppResult<ActiveSessionInfo> {
    let app_out = app.clone();
    let app_disc = app.clone();
    let manager_disc = Arc::clone(&sessions.0);

    sessions.0.open_local_shell(
        label.unwrap_or_else(|| "Local Shell".to_string()),
        cwd.as_deref(),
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
    bookmark_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<ActiveSessionInfo> {
    let app_out = app.clone();
    let app_disc = app.clone();
    let app_cwd = app.clone();
    let app_tel = app.clone();
    let manager_disc = Arc::clone(&sessions.0);

    sessions
        .0
        .open_bookmark(
            Arc::clone(&vault.0),
            bookmark_id,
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
pub fn telemetry_get_snapshot(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
) -> AppResult<Option<TelemetrySnapshot>> {
    sessions.0.get_telemetry_snapshot(&session_id)
}

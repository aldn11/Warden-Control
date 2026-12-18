pub mod error;
pub mod mcp;
pub mod omarchy;
pub mod providers;
pub mod security;
pub mod session_manager;
pub mod telemetry;
pub mod vault;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use notify::RecommendedWatcher;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::omarchy::ThemeDefinition;
use crate::providers::{protocol_catalog, ProtocolMetadata};
use crate::session_manager::{
    ActiveSessionInfo, SessionManager, SessionStatus, SessionStatusPayload, TerminalOutputPayload,
    SESSION_STATUS_EVENT, TERMINAL_OUTPUT_EVENT,
};
use crate::vault::bookmarks::{BookmarkInput, SessionBookmark};
use crate::vault::credentials::{CredentialInput, CredentialSummary};
use crate::vault::{VaultService, VaultStatus};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
}

pub struct ThemeWatcherState(pub Mutex<Option<RecommendedWatcher>>);
pub struct VaultState(pub Arc<Mutex<VaultService>>);
pub struct SessionManagerState(pub Arc<SessionManager>);

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "Warden Control".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
fn list_builtin_themes() -> Vec<ThemeDefinition> {
    omarchy::builtin_themes()
}

#[tauri::command]
fn get_omarchy_theme() -> Option<ThemeDefinition> {
    omarchy::load_current_omarchy_theme()
}

#[tauri::command]
fn vault_status(state: State<'_, VaultState>) -> AppResult<VaultStatus> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    Ok(guard.status())
}

#[tauri::command]
async fn vault_create(
    state: State<'_, VaultState>,
    master_password: String,
) -> AppResult<VaultStatus> {
    let vault = Arc::clone(&state.0);
    let secret = Zeroizing::new(master_password);
    tokio::task::spawn_blocking(move || {
        let mut guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
        guard.create_vault(secret)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Falha na tarefa de criação do Cofre: {e}")))?
}

#[tauri::command]
async fn vault_unlock(
    state: State<'_, VaultState>,
    master_password: String,
) -> AppResult<VaultStatus> {
    let vault = Arc::clone(&state.0);
    let secret = Zeroizing::new(master_password);
    tokio::task::spawn_blocking(move || {
        let mut guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
        guard.unlock(secret)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Falha na tarefa de desbloqueio do Cofre: {e}")))?
}

#[tauri::command]
fn vault_lock(state: State<'_, VaultState>) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    Ok(guard.lock())
}

#[tauri::command]
fn vault_set_auto_lock(
    state: State<'_, VaultState>,
    minutes: Option<u32>,
) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.set_auto_lock_minutes(minutes)
}

#[tauri::command]
fn vault_export_backup(state: State<'_, VaultState>, destination: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.export_backup(&PathBuf::from(destination))
}

#[tauri::command]
fn vault_import_backup(state: State<'_, VaultState>, source: String) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.import_backup(&PathBuf::from(source))
}

#[tauri::command]
fn credentials_list(state: State<'_, VaultState>) -> AppResult<Vec<CredentialSummary>> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.list_credentials()
}

#[tauri::command]
fn credentials_create(
    state: State<'_, VaultState>,
    input: CredentialInput,
) -> AppResult<CredentialSummary> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.create_credential(input)
}

#[tauri::command]
fn credentials_update(
    state: State<'_, VaultState>,
    id: String,
    input: CredentialInput,
) -> AppResult<CredentialSummary> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.update_credential(&id, input)
}

#[tauri::command]
fn credentials_delete(state: State<'_, VaultState>, id: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.delete_credential(&id)
}

#[tauri::command]
fn protocols_list() -> Vec<ProtocolMetadata> {
    protocol_catalog()
}

#[tauri::command]
fn bookmarks_list(state: State<'_, VaultState>) -> AppResult<Vec<SessionBookmark>> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.list_bookmarks()
}

#[tauri::command]
fn bookmarks_create(
    state: State<'_, VaultState>,
    input: BookmarkInput,
) -> AppResult<SessionBookmark> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.create_bookmark(input)
}

#[tauri::command]
fn bookmarks_update(
    state: State<'_, VaultState>,
    id: String,
    input: BookmarkInput,
) -> AppResult<SessionBookmark> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.update_bookmark(&id, input)
}

#[tauri::command]
fn bookmarks_delete(state: State<'_, VaultState>, id: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
    guard.delete_bookmark(&id)
}

#[tauri::command]
fn session_open_local_shell(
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
        label.unwrap_or_else(|| "Shell Local".to_string()),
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
async fn session_open_bookmark(
    app: AppHandle,
    vault: State<'_, VaultState>,
    sessions: State<'_, SessionManagerState>,
    bookmark_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<ActiveSessionInfo> {
    let app_out = app.clone();
    let app_disc = app.clone();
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
        )
        .await
}

#[tauri::command]
fn session_write_input(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    sessions.0.write_input(&session_id, data.as_bytes())
}

#[tauri::command]
fn session_resize(
    sessions: State<'_, SessionManagerState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    sessions.0.resize(&session_id, cols, rows)
}

#[tauri::command]
fn session_close(sessions: State<'_, SessionManagerState>, session_id: String) -> AppResult<()> {
    sessions.0.close_session(&session_id)
}

#[tauri::command]
fn session_list(sessions: State<'_, SessionManagerState>) -> AppResult<Vec<ActiveSessionInfo>> {
    sessions.0.list_sessions()
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let vault_path = VaultService::default_vault_path()
        .unwrap_or_else(|_| PathBuf::from(".warden-control-vault.db"));
    let vault_service = Arc::new(Mutex::new(VaultService::new(vault_path)));
    let session_manager = Arc::new(SessionManager::new());

    let builder = tauri::Builder::default()
        .manage(VaultState(vault_service))
        .manage(SessionManagerState(session_manager))
        .setup(|app| {
            let watcher = omarchy::start_theme_watcher(app.handle().clone());
            app.manage(ThemeWatcherState(Mutex::new(watcher)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            list_builtin_themes,
            get_omarchy_theme,
            vault_status,
            vault_create,
            vault_unlock,
            vault_lock,
            vault_set_auto_lock,
            vault_export_backup,
            vault_import_backup,
            credentials_list,
            credentials_create,
            credentials_update,
            credentials_delete,
            protocols_list,
            bookmarks_list,
            bookmarks_create,
            bookmarks_update,
            bookmarks_delete,
            session_open_local_shell,
            session_open_bookmark,
            session_write_input,
            session_resize,
            session_close,
            session_list
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!("Erro fatal ao iniciar Warden Control: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_returns_expected_metadata() {
        let info = get_app_info();
        assert_eq!(info.name, "Warden Control");
        assert!(!info.version.is_empty());
        assert!(!info.platform.is_empty());
    }
}

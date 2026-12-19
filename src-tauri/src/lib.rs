pub mod commands;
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
use tauri::{Emitter, Manager};

use crate::mcp::{McpServer, SessionManagerMcpBackend, AI_MIRROR_EVENT};
use crate::omarchy::ThemeDefinition;
use crate::security::approval::{
    ApprovalEvent, ApprovalQueue, APPROVAL_REQUESTED_EVENT, APPROVAL_RESOLVED_EVENT,
};
use crate::security::sudo::{
    SudoPromptEvent, SudoPromptQueue, SUDO_PROMPT_REQUESTED_EVENT, SUDO_PROMPT_RESOLVED_EVENT,
};
use crate::session_manager::SessionManager;
use crate::vault::VaultService;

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
pub struct McpServerState(pub Arc<Mutex<Option<McpServer>>>);
pub struct ApprovalQueueState(pub Arc<ApprovalQueue>);
pub struct SudoPromptQueueState(pub Arc<SudoPromptQueue>);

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
    let approval_queue = Arc::new(ApprovalQueue::new());
    let sudo_queue = Arc::new(SudoPromptQueue::new());
    let session_manager = Arc::new(SessionManager::with_security_queues(
        Arc::clone(&approval_queue),
        Arc::clone(&sudo_queue),
    ));
    let mcp_state: Arc<Mutex<Option<McpServer>>> = Arc::new(Mutex::new(None));
    let sessions_for_mcp = Arc::clone(&session_manager);
    let approvals_for_setup = Arc::clone(&approval_queue);
    let sudo_for_setup = Arc::clone(&sudo_queue);
    let mcp_for_setup = Arc::clone(&mcp_state);

    let builder = tauri::Builder::default()
        .manage(VaultState(vault_service))
        .manage(SessionManagerState(session_manager))
        .manage(McpServerState(mcp_state))
        .manage(ApprovalQueueState(approval_queue))
        .manage(SudoPromptQueueState(sudo_queue))
        .setup(move |app| {
            let watcher = omarchy::start_theme_watcher(app.handle().clone());
            app.manage(ThemeWatcherState(Mutex::new(watcher)));

            let app_for_approvals = app.handle().clone();
            approvals_for_setup.set_event_callback(Arc::new(move |event| match event {
                ApprovalEvent::Requested(req) => {
                    let _ = app_for_approvals.emit(APPROVAL_REQUESTED_EVENT, req);
                }
                ApprovalEvent::Resolved(res) => {
                    let _ = app_for_approvals.emit(APPROVAL_RESOLVED_EVENT, res);
                }
            }));

            let app_for_sudo = app.handle().clone();
            sudo_for_setup.set_event_callback(Arc::new(move |event| match event {
                SudoPromptEvent::Requested(req) => {
                    let _ = app_for_sudo.emit(SUDO_PROMPT_REQUESTED_EVENT, req);
                }
                SudoPromptEvent::Resolved(res) => {
                    let _ = app_for_sudo.emit(SUDO_PROMPT_RESOLVED_EVENT, res);
                }
            }));

            let app_for_mirror = app.handle().clone();
            let backend = Arc::new(SessionManagerMcpBackend::new(
                sessions_for_mcp,
                Arc::clone(&approvals_for_setup),
                Arc::clone(&sudo_for_setup),
                Arc::new(move |payload| {
                    let _ = app_for_mirror.emit(AI_MIRROR_EVENT, payload);
                }),
            ));
            match tauri::async_runtime::block_on(McpServer::start(backend)) {
                Ok(server) => {
                    if let Ok(mut guard) = mcp_for_setup.lock() {
                        *guard = Some(server);
                    }
                }
                Err(err) => {
                    tracing::error!("Failed to start Internal MCP Server: {err}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            list_builtin_themes,
            get_omarchy_theme,
            commands::vault::vault_status,
            commands::vault::vault_create,
            commands::vault::vault_unlock,
            commands::vault::vault_lock,
            commands::vault::vault_set_auto_lock,
            commands::vault::vault_export_backup,
            commands::vault::vault_import_backup,
            commands::vault::credentials_list,
            commands::vault::credentials_create,
            commands::vault::credentials_update,
            commands::vault::credentials_delete,
            commands::vault::protocols_list,
            commands::vault::bookmarks_list,
            commands::vault::bookmarks_create,
            commands::vault::bookmarks_update,
            commands::vault::bookmarks_delete,
            commands::sessions::session_open_local_shell,
            commands::sessions::session_open_bookmark,
            commands::sessions::session_write_input,
            commands::sessions::session_resize,
            commands::sessions::session_close,
            commands::sessions::session_list,
            commands::sessions::session_list_active_ssh,
            commands::sessions::session_set_ai_policy,
            commands::sessions::telemetry_get_snapshot,
            commands::sessions::mcp_get_status,
            commands::sftp::sftp_status,
            commands::sftp::sftp_list_dir,
            commands::sftp::sftp_read_file,
            commands::sftp::sftp_write_file,
            commands::sftp::sftp_upload_bytes,
            commands::sftp::sftp_upload_local_file,
            commands::sftp::sftp_download_file,
            commands::sftp::sftp_create_dir,
            commands::sftp::sftp_create_file,
            commands::sftp::sftp_rename,
            commands::sftp::sftp_delete,
            commands::macros::macros_list,
            commands::macros::macros_create,
            commands::macros::macros_update,
            commands::macros::macros_delete,
            commands::ai::ai_list_pending_approvals,
            commands::ai::ai_resolve_approval,
            commands::ai::ai_list_pending_sudo_prompts,
            commands::ai::ai_resolve_sudo_prompt
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!("Fatal error starting Warden Control: {err}");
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

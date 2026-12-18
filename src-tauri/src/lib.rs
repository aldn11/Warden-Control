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
use tauri::Manager;

use crate::omarchy::ThemeDefinition;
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
            commands::sessions::telemetry_get_snapshot,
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
            commands::macros::macros_delete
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

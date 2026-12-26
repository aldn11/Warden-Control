use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::ssh::{discover_local_ssh_keys, LocalSshKeyInfo};
use crate::providers::{protocol_catalog, ProtocolMetadata};
use crate::vault::bookmarks::{BookmarkInput, SessionBookmark};
use crate::vault::credentials::{CredentialInput, CredentialSummary};
use crate::vault::VaultStatus;
use crate::VaultState;

#[tauri::command]
pub fn vault_status(state: State<'_, VaultState>) -> AppResult<VaultStatus> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    Ok(guard.status())
}

#[tauri::command]
pub async fn vault_create(
    state: State<'_, VaultState>,
    master_password: String,
) -> AppResult<VaultStatus> {
    let vault = Arc::clone(&state.0);
    let secret = Zeroizing::new(master_password);
    tokio::task::spawn_blocking(move || {
        let mut guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.create_vault(secret)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Vault creation task failed: {e}")))?
}

#[tauri::command]
pub async fn vault_unlock(
    state: State<'_, VaultState>,
    master_password: String,
) -> AppResult<VaultStatus> {
    let vault = Arc::clone(&state.0);
    let secret = Zeroizing::new(master_password);
    tokio::task::spawn_blocking(move || {
        let mut guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.unlock(secret)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Vault unlock task failed: {e}")))?
}

#[tauri::command]
pub fn vault_lock(state: State<'_, VaultState>) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    Ok(guard.lock())
}

#[tauri::command]
pub fn vault_set_auto_lock(
    state: State<'_, VaultState>,
    minutes: Option<u32>,
) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.set_auto_lock_minutes(minutes)
}

#[tauri::command]
pub fn vault_export_backup(state: State<'_, VaultState>, destination: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.export_backup(&PathBuf::from(destination))
}

#[tauri::command]
pub fn vault_import_backup(state: State<'_, VaultState>, source: String) -> AppResult<VaultStatus> {
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.import_backup(&PathBuf::from(source))
}

#[tauri::command]
pub fn credentials_list(state: State<'_, VaultState>) -> AppResult<Vec<CredentialSummary>> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.list_credentials()
}

#[tauri::command]
pub fn credentials_create(
    state: State<'_, VaultState>,
    input: CredentialInput,
) -> AppResult<CredentialSummary> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.create_credential(input)
}

#[tauri::command]
pub fn credentials_update(
    state: State<'_, VaultState>,
    id: String,
    input: CredentialInput,
) -> AppResult<CredentialSummary> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.update_credential(&id, input)
}

#[tauri::command]
pub fn credentials_delete(state: State<'_, VaultState>, id: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.delete_credential(&id)
}

#[tauri::command]
pub async fn ssh_list_local_keys() -> AppResult<Vec<LocalSshKeyInfo>> {
    tokio::task::spawn_blocking(discover_local_ssh_keys)
        .await
        .map_err(|e| AppError::Internal(format!("SSH key discovery task failed: {e}")))
}

#[tauri::command]
pub fn protocols_list() -> Vec<ProtocolMetadata> {
    protocol_catalog()
}

#[tauri::command]
pub fn bookmarks_list(state: State<'_, VaultState>) -> AppResult<Vec<SessionBookmark>> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.list_bookmarks()
}

#[tauri::command]
pub fn bookmarks_create(
    state: State<'_, VaultState>,
    input: BookmarkInput,
) -> AppResult<SessionBookmark> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.create_bookmark(input)
}

#[tauri::command]
pub fn bookmarks_update(
    state: State<'_, VaultState>,
    id: String,
    input: BookmarkInput,
) -> AppResult<SessionBookmark> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.update_bookmark(&id, input)
}

#[tauri::command]
pub fn bookmarks_delete(state: State<'_, VaultState>, id: String) -> AppResult<()> {
    let guard = state
        .0
        .lock()
        .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
    guard.delete_bookmark(&id)
}

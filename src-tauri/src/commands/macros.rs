use std::sync::Arc;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::vault::macros::{MacroInput, MacroRecord};
use crate::VaultState;

#[tauri::command]
pub async fn macros_list(state: State<'_, VaultState>) -> AppResult<Vec<MacroRecord>> {
    let vault = Arc::clone(&state.0);
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.list_macros()
    })
    .await
    .map_err(|e| AppError::Internal(format!("Macro list task failed: {e}")))?
}

#[tauri::command]
pub async fn macros_create(
    state: State<'_, VaultState>,
    input: MacroInput,
) -> AppResult<MacroRecord> {
    let vault = Arc::clone(&state.0);
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.create_macro(input)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Macro create task failed: {e}")))?
}

#[tauri::command]
pub async fn macros_update(
    state: State<'_, VaultState>,
    id: String,
    input: MacroInput,
) -> AppResult<MacroRecord> {
    let vault = Arc::clone(&state.0);
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.update_macro(&id, input)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Macro update task failed: {e}")))?
}

#[tauri::command]
pub async fn macros_delete(state: State<'_, VaultState>, id: String) -> AppResult<()> {
    let vault = Arc::clone(&state.0);
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.delete_macro(&id)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Macro delete task failed: {e}")))?
}

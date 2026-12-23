use std::sync::Arc;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::security::approval::{ApprovalDecision, ApprovalRequest};
use crate::security::sudo::{SudoPromptInput, SudoPromptRequest};
use crate::vault::audit::{AuditLogEntry, AuditLogFilter};
use crate::{ApprovalQueueState, SudoPromptQueueState, VaultState};

#[tauri::command]
pub fn ai_list_pending_approvals(
    approvals: State<'_, ApprovalQueueState>,
) -> AppResult<Vec<ApprovalRequest>> {
    approvals.0.list_pending()
}

#[tauri::command]
pub fn ai_resolve_approval(
    approvals: State<'_, ApprovalQueueState>,
    request_id: String,
    decision: ApprovalDecision,
) -> AppResult<()> {
    approvals.0.resolve(&request_id, decision)
}

#[tauri::command]
pub fn ai_list_pending_sudo_prompts(
    sudo_prompts: State<'_, SudoPromptQueueState>,
) -> AppResult<Vec<SudoPromptRequest>> {
    sudo_prompts.0.list_pending()
}

#[tauri::command]
pub fn ai_resolve_sudo_prompt(
    sudo_prompts: State<'_, SudoPromptQueueState>,
    input: SudoPromptInput,
) -> AppResult<()> {
    sudo_prompts.0.resolve(input)
}

#[tauri::command]
pub async fn ai_list_audit_logs(
    vault: State<'_, VaultState>,
    filter: Option<AuditLogFilter>,
) -> AppResult<Vec<AuditLogEntry>> {
    let vault = Arc::clone(&vault.0);
    let filter = filter.unwrap_or_default();
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.list_audit_entries(&filter)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Audit log query task failed: {e}")))?
}

#[tauri::command]
pub async fn ai_clear_audit_logs(
    vault: State<'_, VaultState>,
    session_id: Option<String>,
    host: Option<String>,
) -> AppResult<usize> {
    let vault = Arc::clone(&vault.0);
    tokio::task::spawn_blocking(move || {
        let guard = vault
            .lock()
            .map_err(|_| AppError::Internal("Failed to access Vault state".to_string()))?;
        guard.clear_audit_entries(session_id.as_deref(), host.as_deref())
    })
    .await
    .map_err(|e| AppError::Internal(format!("Audit log clear task failed: {e}")))?
}

use tauri::State;

use crate::error::AppResult;
use crate::security::approval::{ApprovalDecision, ApprovalRequest};
use crate::security::sudo::{SudoPromptInput, SudoPromptRequest};
use crate::{ApprovalQueueState, SudoPromptQueueState};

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

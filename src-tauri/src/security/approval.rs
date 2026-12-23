use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::error::{AppError, AppResult};

pub const APPROVAL_REQUESTED_EVENT: &str = "ai-approval-requested";
pub const APPROVAL_RESOLVED_EVENT: &str = "ai-approval-resolved";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub request_id: String,
    pub session_id: String,
    pub session_short_id: String,
    pub session_label: String,
    pub host: String,
    pub port: u16,
    pub command: String,
    pub cwd: Option<String>,
    pub reasons: Vec<String>,
    pub requires_sudo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approve,
    EditAndApprove {
        #[serde(rename = "editedCommand")]
        edited_command: String,
    },
    Deny {
        reason: Option<String>,
    },
    Cancelled {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResolutionPayload {
    pub request_id: String,
    pub session_id: String,
    pub outcome: String,
}

#[derive(Debug, Clone)]
pub enum ApprovalEvent {
    Requested(ApprovalRequest),
    Resolved(ApprovalResolutionPayload),
}

pub type ApprovalEventCallback = Arc<dyn Fn(ApprovalEvent) + Send + Sync>;

struct PendingApproval {
    request: ApprovalRequest,
    tx: oneshot::Sender<ApprovalDecision>,
}

pub struct ApprovalQueue {
    pending: Mutex<HashMap<String, PendingApproval>>,
    on_event: Mutex<Option<ApprovalEventCallback>>,
}

impl Default for ApprovalQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ApprovalQueue {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            on_event: Mutex::new(None),
        }
    }

    pub fn set_event_callback(&self, cb: ApprovalEventCallback) {
        if let Ok(mut guard) = self.on_event.lock() {
            *guard = Some(cb);
        }
    }

    fn emit(&self, event: ApprovalEvent) {
        let cb = self.on_event.lock().ok().and_then(|g| g.clone());
        if let Some(callback) = cb {
            callback(event);
        }
    }

    pub fn request_approval(
        &self,
        request: ApprovalRequest,
    ) -> AppResult<oneshot::Receiver<ApprovalDecision>> {
        let (tx, rx) = oneshot::channel();
        {
            let mut guard = self
                .pending
                .lock()
                .map_err(|_| AppError::Internal("ApprovalQueue lock poisoned".to_string()))?;
            guard.insert(
                request.request_id.clone(),
                PendingApproval {
                    request: request.clone(),
                    tx,
                },
            );
        }
        self.emit(ApprovalEvent::Requested(request));
        Ok(rx)
    }

    pub fn resolve(&self, request_id: &str, decision: ApprovalDecision) -> AppResult<()> {
        if let ApprovalDecision::EditAndApprove { ref edited_command } = decision {
            if edited_command.trim().is_empty() {
                return Err(AppError::Validation(
                    "Edited command cannot be empty".to_string(),
                ));
            }
        }

        let removed = {
            let mut guard = self
                .pending
                .lock()
                .map_err(|_| AppError::Internal("ApprovalQueue lock poisoned".to_string()))?;
            guard.remove(request_id)
        };

        let Some(entry) = removed else {
            return Err(AppError::NotFound(format!(
                "Pending approval request not found: {request_id}"
            )));
        };

        let outcome = match &decision {
            ApprovalDecision::Approve => "approved",
            ApprovalDecision::EditAndApprove { .. } => "edited",
            ApprovalDecision::Deny { .. } => "denied",
            ApprovalDecision::Cancelled { .. } => "cancelled",
        };

        let session_id = entry.request.session_id.clone();
        let _ = entry.tx.send(decision);
        self.emit(ApprovalEvent::Resolved(ApprovalResolutionPayload {
            request_id: request_id.to_string(),
            session_id,
            outcome: outcome.to_string(),
        }));
        Ok(())
    }

    pub fn cancel_request(&self, request_id: &str, reason: &str) -> bool {
        let removed = {
            let Ok(mut guard) = self.pending.lock() else {
                return false;
            };
            guard.remove(request_id)
        };

        let Some(entry) = removed else {
            return false;
        };

        let sid = entry.request.session_id.clone();
        let _ = entry.tx.send(ApprovalDecision::Cancelled {
            reason: reason.to_string(),
        });
        self.emit(ApprovalEvent::Resolved(ApprovalResolutionPayload {
            request_id: request_id.to_string(),
            session_id: sid,
            outcome: "cancelled".to_string(),
        }));
        true
    }

    pub fn cancel_for_session(&self, session_id: &str, reason: &str) -> usize {
        let to_cancel: Vec<PendingApproval> = {
            let Ok(mut guard) = self.pending.lock() else {
                return 0;
            };
            let keys: Vec<String> = guard
                .iter()
                .filter(|(_, entry)| entry.request.session_id == session_id)
                .map(|(k, _)| k.clone())
                .collect();
            let mut removed = Vec::with_capacity(keys.len());
            for key in keys {
                if let Some(entry) = guard.remove(&key) {
                    removed.push(entry);
                }
            }
            removed
        };

        let count = to_cancel.len();
        for entry in to_cancel {
            let req_id = entry.request.request_id.clone();
            let sid = entry.request.session_id.clone();
            let _ = entry.tx.send(ApprovalDecision::Cancelled {
                reason: reason.to_string(),
            });
            self.emit(ApprovalEvent::Resolved(ApprovalResolutionPayload {
                request_id: req_id,
                session_id: sid,
                outcome: "cancelled".to_string(),
            }));
        }
        count
    }

    pub fn list_pending(&self) -> AppResult<Vec<ApprovalRequest>> {
        let guard = self
            .pending
            .lock()
            .map_err(|_| AppError::Internal("ApprovalQueue lock poisoned".to_string()))?;
        Ok(guard.values().map(|p| p.request.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request(id: &str, session_id: &str) -> ApprovalRequest {
        ApprovalRequest {
            request_id: id.to_string(),
            session_id: session_id.to_string(),
            session_short_id: "deadbeef".to_string(),
            session_label: "Prod Web".to_string(),
            host: "10.0.0.10".to_string(),
            port: 22,
            command: "systemctl restart nginx".to_string(),
            cwd: Some("/etc/nginx".to_string()),
            reasons: vec!["'systemctl restart' is not a read-only subcommand".to_string()],
            requires_sudo: false,
        }
    }

    #[tokio::test]
    async fn approval_queue_handles_approve_edit_deny_and_session_cancel() {
        let queue = ApprovalQueue::new();

        // Approve
        let rx_approve = queue
            .request_approval(sample_request("req-1", "sess-a"))
            .expect("req 1");
        queue
            .resolve("req-1", ApprovalDecision::Approve)
            .expect("approve");
        assert_eq!(rx_approve.await.expect("recv 1"), ApprovalDecision::Approve);

        // Edit & Approve (rejects blank edit first)
        let rx_edit = queue
            .request_approval(sample_request("req-2", "sess-a"))
            .expect("req 2");
        assert!(queue
            .resolve(
                "req-2",
                ApprovalDecision::EditAndApprove {
                    edited_command: "   ".to_string(),
                }
            )
            .is_err());
        queue
            .resolve(
                "req-2",
                ApprovalDecision::EditAndApprove {
                    edited_command: "systemctl reload nginx".to_string(),
                },
            )
            .expect("edit approve");
        assert_eq!(
            rx_edit.await.expect("recv 2"),
            ApprovalDecision::EditAndApprove {
                edited_command: "systemctl reload nginx".to_string(),
            }
        );

        // Deny
        let rx_deny = queue
            .request_approval(sample_request("req-3", "sess-a"))
            .expect("req 3");
        queue
            .resolve(
                "req-3",
                ApprovalDecision::Deny {
                    reason: Some("Not during peak hours".to_string()),
                },
            )
            .expect("deny");
        assert_eq!(
            rx_deny.await.expect("recv 3"),
            ApprovalDecision::Deny {
                reason: Some("Not during peak hours".to_string()),
            }
        );

        // Session cancellation cancels only matching session
        let rx_a = queue
            .request_approval(sample_request("req-4", "sess-a"))
            .expect("req 4");
        let _rx_b = queue
            .request_approval(sample_request("req-5", "sess-b"))
            .expect("req 5");
        let cancelled = queue.cancel_for_session("sess-a", "Session tab closed");
        assert_eq!(cancelled, 1);
        assert_eq!(
            rx_a.await.expect("recv cancel"),
            ApprovalDecision::Cancelled {
                reason: "Session tab closed".to_string(),
            }
        );
        assert_eq!(queue.list_pending().expect("pending").len(), 1);
    }
}

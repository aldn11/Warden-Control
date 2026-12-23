use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tree_sitter::{Node, Parser};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{AppError, AppResult};

pub const SUDO_PROMPT_REQUESTED_EVENT: &str = "ai-sudo-prompt-requested";
pub const SUDO_PROMPT_RESOLVED_EVENT: &str = "ai-sudo-prompt-resolved";
pub const SUDO_PROMPT_MARKER: &str = "__WARDEN_SUDO_PROMPT__:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SudoPromptRequest {
    pub request_id: String,
    pub session_id: String,
    pub session_short_id: String,
    pub session_label: String,
    pub host: String,
    pub port: u16,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SudoPromptResolutionPayload {
    pub request_id: String,
    pub session_id: String,
    pub outcome: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SudoPromptInput {
    pub request_id: String,
    pub cancelled: bool,
    pub password: Option<Zeroizing<String>>,
}

impl fmt::Debug for SudoPromptInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SudoPromptInput")
            .field("request_id", &self.request_id)
            .field("cancelled", &self.cancelled)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

pub enum SudoPromptDecision {
    ProvidePassword(Zeroizing<String>),
    Cancelled { reason: String },
}

impl fmt::Debug for SudoPromptDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProvidePassword(_) => {
                write!(f, "SudoPromptDecision::ProvidePassword([REDACTED])")
            }
            Self::Cancelled { reason } => f
                .debug_struct("SudoPromptDecision::Cancelled")
                .field("reason", reason)
                .finish(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum SudoPromptEvent {
    Requested(SudoPromptRequest),
    Resolved(SudoPromptResolutionPayload),
}

pub type SudoPromptEventCallback = Arc<dyn Fn(SudoPromptEvent) + Send + Sync>;

struct PendingSudoPrompt {
    request: SudoPromptRequest,
    tx: oneshot::Sender<SudoPromptDecision>,
}

pub struct SudoPromptQueue {
    pending: Mutex<HashMap<String, PendingSudoPrompt>>,
    on_event: Mutex<Option<SudoPromptEventCallback>>,
}

impl Default for SudoPromptQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl SudoPromptQueue {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            on_event: Mutex::new(None),
        }
    }

    pub fn set_event_callback(&self, cb: SudoPromptEventCallback) {
        if let Ok(mut guard) = self.on_event.lock() {
            *guard = Some(cb);
        }
    }

    fn emit(&self, event: SudoPromptEvent) {
        let cb = self.on_event.lock().ok().and_then(|g| g.clone());
        if let Some(callback) = cb {
            callback(event);
        }
    }

    pub fn request_password(
        &self,
        request: SudoPromptRequest,
    ) -> AppResult<oneshot::Receiver<SudoPromptDecision>> {
        let (tx, rx) = oneshot::channel();
        {
            let mut guard = self
                .pending
                .lock()
                .map_err(|_| AppError::Internal("SudoPromptQueue lock poisoned".to_string()))?;
            guard.insert(
                request.request_id.clone(),
                PendingSudoPrompt {
                    request: request.clone(),
                    tx,
                },
            );
        }
        self.emit(SudoPromptEvent::Requested(request));
        Ok(rx)
    }

    pub fn resolve(&self, input: SudoPromptInput) -> AppResult<()> {
        let decision = if input.cancelled {
            SudoPromptDecision::Cancelled {
                reason: "Sudo prompt cancelled by user".to_string(),
            }
        } else {
            let pwd = input.password.ok_or_else(|| {
                AppError::Validation("Sudo password is required unless cancelled".to_string())
            })?;
            if pwd.is_empty() {
                return Err(AppError::Validation(
                    "Sudo password cannot be empty".to_string(),
                ));
            }
            SudoPromptDecision::ProvidePassword(pwd)
        };

        let removed = {
            let mut guard = self
                .pending
                .lock()
                .map_err(|_| AppError::Internal("SudoPromptQueue lock poisoned".to_string()))?;
            guard.remove(&input.request_id)
        };

        let Some(entry) = removed else {
            return Err(AppError::NotFound(format!(
                "Pending sudo prompt not found: {}",
                input.request_id
            )));
        };

        let outcome = match &decision {
            SudoPromptDecision::ProvidePassword(_) => "submitted",
            SudoPromptDecision::Cancelled { .. } => "cancelled",
        };
        let session_id = entry.request.session_id.clone();
        let _ = entry.tx.send(decision);
        self.emit(SudoPromptEvent::Resolved(SudoPromptResolutionPayload {
            request_id: input.request_id,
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
        let _ = entry.tx.send(SudoPromptDecision::Cancelled {
            reason: reason.to_string(),
        });
        self.emit(SudoPromptEvent::Resolved(SudoPromptResolutionPayload {
            request_id: request_id.to_string(),
            session_id: sid,
            outcome: "cancelled".to_string(),
        }));
        true
    }

    pub fn cancel_for_session(&self, session_id: &str, reason: &str) -> usize {
        let to_cancel: Vec<PendingSudoPrompt> = {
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
            let _ = entry.tx.send(SudoPromptDecision::Cancelled {
                reason: reason.to_string(),
            });
            self.emit(SudoPromptEvent::Resolved(SudoPromptResolutionPayload {
                request_id: req_id,
                session_id: sid,
                outcome: "cancelled".to_string(),
            }));
        }
        count
    }

    pub fn list_pending(&self) -> AppResult<Vec<SudoPromptRequest>> {
        let guard = self
            .pending
            .lock()
            .map_err(|_| AppError::Internal("SudoPromptQueue lock poisoned".to_string()))?;
        Ok(guard.values().map(|p| p.request.clone()).collect())
    }
}

/// Uses `tree-sitter-bash` to rewrite `sudo ...` invocations into `sudo -S -p '__WARDEN_SUDO_PROMPT__:' ...`
/// so passwords can be injected safely over stdin on a parallel `exec` channel without echo.
pub fn rewrite_sudo_for_stdin(command: &str) -> AppResult<String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .map_err(|e| AppError::Internal(format!("Failed to initialize bash AST parser: {e}")))?;

    let tree = parser.parse(command, None).ok_or_else(|| {
        AppError::Internal("Failed to parse command for sudo rewrite".to_string())
    })?;

    let mut insert_offsets = Vec::new();
    collect_sudo_insert_offsets(tree.root_node(), command.as_bytes(), &mut insert_offsets);
    insert_offsets.sort_unstable();
    insert_offsets.dedup();

    let mut rewritten = command.to_string();
    let injection = format!(" -S -p '{SUDO_PROMPT_MARKER}'");
    for offset in insert_offsets.into_iter().rev() {
        rewritten.insert_str(offset, &injection);
    }
    Ok(rewritten)
}

fn collect_sudo_insert_offsets(node: Node<'_>, src: &[u8], out: &mut Vec<usize>) {
    if node.kind() == "command_name" {
        let resolved = super::extract_unquoted_text(node, src);
        if super::is_elevation_command(&resolved) {
            out.push(node.end_byte());
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_sudo_insert_offsets(child, src, out);
    }
}

/// Incremental byte/text stream sanitizer that strips `sudo` prompt markers and scrubs
/// any accidental echo of the sudo password across arbitrary chunk boundaries (including 1-byte chunks).
pub struct SudoStreamSanitizer {
    secret: Option<Zeroizing<String>>,
    pending: String,
}

impl fmt::Debug for SudoStreamSanitizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SudoStreamSanitizer")
            .field("has_secret", &self.secret.is_some())
            .field("pending_len", &self.pending.len())
            .finish()
    }
}

impl Drop for SudoStreamSanitizer {
    #[allow(clippy::disallowed_methods)]
    fn drop(&mut self) {
        self.pending.zeroize();
    }
}

impl SudoStreamSanitizer {
    pub fn new(secret: Option<Zeroizing<String>>) -> Self {
        let filtered_secret = secret.filter(|s| !s.is_empty());
        Self {
            secret: filtered_secret,
            pending: String::new(),
        }
    }

    pub fn feed(&mut self, chunk: &str) -> String {
        if chunk.is_empty() {
            return String::new();
        }
        self.pending.push_str(chunk);
        self.drain(false)
    }

    pub fn finish(&mut self) -> String {
        self.drain(true)
    }

    fn drain(&mut self, flush_all: bool) -> String {
        // 1. Strip exact custom sudo prompt marker
        while let Some(idx) = self.pending.find(SUDO_PROMPT_MARKER) {
            self.pending
                .replace_range(idx..idx + SUDO_PROMPT_MARKER.len(), "");
        }

        // 2. Scrub any accidental echo of the password itself
        if let Some(ref secret) = self.secret {
            let needle = secret.as_str();
            while let Some(idx) = self.pending.find(needle) {
                self.pending.replace_range(idx..idx + needle.len(), "");
            }
        }

        if flush_all {
            let out = std::mem::take(&mut self.pending);
            return out;
        }

        // Keep enough trailing bytes so a partial marker or partial secret split across
        // chunk boundaries is never emitted prematurely.
        let secret_len = self.secret.as_ref().map_or(0, |s| s.len());
        let hold_back = SUDO_PROMPT_MARKER.len().max(secret_len).saturating_sub(1);

        if self.pending.len() <= hold_back {
            return String::new();
        }

        let mut split_at = self.pending.len() - hold_back;
        while split_at > 0 && !self.pending.is_char_boundary(split_at) {
            split_at -= 1;
        }
        let remainder = self.pending.split_off(split_at);
        std::mem::replace(&mut self.pending, remainder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_in_debug_implementations() {
        let input = SudoPromptInput {
            request_id: "req-1".to_string(),
            cancelled: false,
            password: Some(Zeroizing::new("super-secret-sudo-pw".to_string())),
        };
        let decision =
            SudoPromptDecision::ProvidePassword(Zeroizing::new("super-secret-sudo-pw".to_string()));

        let input_dbg = format!("{input:?}");
        let decision_dbg = format!("{decision:?}");
        assert!(!input_dbg.contains("super-secret-sudo-pw"));
        assert!(input_dbg.contains("[REDACTED]"));
        assert!(!decision_dbg.contains("super-secret-sudo-pw"));
        assert!(decision_dbg.contains("[REDACTED]"));
    }

    #[test]
    fn rewrites_sudo_commands_using_ast_for_stdin_injection() {
        let rewritten =
            rewrite_sudo_for_stdin("sudo systemctl restart nginx").expect("rewrite single");
        assert_eq!(
            rewritten,
            format!("sudo -S -p '{SUDO_PROMPT_MARKER}' systemctl restart nginx")
        );

        let chained = rewrite_sudo_for_stdin("ls && sudo reboot").expect("rewrite chained");
        assert_eq!(
            chained,
            format!("ls && sudo -S -p '{SUDO_PROMPT_MARKER}' reboot")
        );

        let quoted = rewrite_sudo_for_stdin("\"sudo\" reboot").expect("rewrite double-quoted");
        assert_eq!(
            quoted,
            format!("\"sudo\" -S -p '{SUDO_PROMPT_MARKER}' reboot")
        );

        let escaped = rewrite_sudo_for_stdin("\\sudo reboot").expect("rewrite backslash-escaped");
        assert_eq!(
            escaped,
            format!("\\sudo -S -p '{SUDO_PROMPT_MARKER}' reboot")
        );

        let ansi_c = rewrite_sudo_for_stdin("$'\\x73udo' reboot").expect("rewrite ansi-c");
        assert_eq!(
            ansi_c,
            format!("$'\\x73udo' -S -p '{SUDO_PROMPT_MARKER}' reboot")
        );
    }

    #[test]
    fn stream_sanitizer_strips_marker_and_password_across_1_byte_chunk_boundaries() {
        let secret = "S3cr3t!Pass";
        let raw_stream = format!(
            "{SUDO_PROMPT_MARKER} {secret}\nnginx restarted successfully\n{SUDO_PROMPT_MARKER}done"
        );

        // Bulk feed
        let mut bulk = SudoStreamSanitizer::new(Some(Zeroizing::new(secret.to_string())));
        let mut bulk_out = bulk.feed(&raw_stream);
        bulk_out.push_str(&bulk.finish());

        // 1-character-at-a-time chunk boundary feed
        let mut byte_by_byte = SudoStreamSanitizer::new(Some(Zeroizing::new(secret.to_string())));
        let mut chunked_out = String::new();
        for ch in raw_stream.chars() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            chunked_out.push_str(&byte_by_byte.feed(s));
        }
        chunked_out.push_str(&byte_by_byte.finish());

        assert_eq!(chunked_out, bulk_out);
        assert!(!chunked_out.contains(secret));
        assert!(!chunked_out.contains(SUDO_PROMPT_MARKER));
        assert!(chunked_out.contains("nginx restarted successfully"));
        assert!(chunked_out.contains("done"));
    }

    #[tokio::test]
    async fn sudo_prompt_queue_handles_password_cancel_and_session_close() {
        let queue = SudoPromptQueue::new();
        let req = SudoPromptRequest {
            request_id: "sudo-1".to_string(),
            session_id: "sess-1".to_string(),
            session_short_id: "deadbeef".to_string(),
            session_label: "Prod".to_string(),
            host: "10.0.0.10".to_string(),
            port: 22,
            command: "sudo systemctl restart nginx".to_string(),
        };

        let rx = queue.request_password(req.clone()).expect("request");
        queue
            .resolve(SudoPromptInput {
                request_id: "sudo-1".to_string(),
                cancelled: false,
                password: Some(Zeroizing::new("my-sudo-pass".to_string())),
            })
            .expect("resolve");
        match rx.await.expect("recv") {
            SudoPromptDecision::ProvidePassword(pw) => assert_eq!(pw.as_str(), "my-sudo-pass"),
            other => panic!("expected password, got {other:?}"),
        }

        let rx2 = queue
            .request_password(SudoPromptRequest {
                request_id: "sudo-2".to_string(),
                ..req
            })
            .expect("request 2");
        assert_eq!(queue.cancel_for_session("sess-1", "Tab closed"), 1);
        match rx2.await.expect("recv 2") {
            SudoPromptDecision::Cancelled { reason } => assert!(reason.contains("Tab closed")),
            other => panic!("expected cancelled, got {other:?}"),
        }
    }
}

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::providers::local_shell::{DisconnectCallback, LocalShellProvider, OutputCallback};
use crate::providers::ssh::SshProvider;
use crate::providers::{ProtocolKind, SessionProvider};
use crate::vault::bookmarks::SessionBookmark;
use crate::vault::credentials::ResolvedCredentialSecret;
use crate::vault::VaultService;

pub const TERMINAL_OUTPUT_EVENT: &str = "terminal-output";
pub const SESSION_STATUS_EVENT: &str = "session-status-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiAccessPolicy {
    Off,
    ReadOnly,
    ReadWriteGated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSessionInfo {
    pub id: String,
    pub bookmark_id: Option<String>,
    pub label: String,
    pub protocol: ProtocolKind,
    pub host: String,
    pub port: u16,
    pub status: SessionStatus,
    pub ai_policy: AiAccessPolicy,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutputPayload {
    pub session_id: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatusPayload {
    pub session_id: String,
    pub status: SessionStatus,
    pub reason: Option<String>,
}

struct ManagedSession {
    info: ActiveSessionInfo,
    provider: Arc<dyn SessionProvider>,
}

#[derive(Default)]
pub struct SessionManager {
    sessions: Mutex<HashMap<String, ManagedSession>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_local_shell(
        &self,
        label: String,
        cwd: Option<&str>,
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let out_id = session_id.clone();
        let disc_id = session_id.clone();

        let output_cb: OutputCallback = Arc::new(move |bytes| on_output(out_id.clone(), bytes));
        let disconnect_cb: DisconnectCallback =
            Arc::new(move |reason| on_disconnect(disc_id.clone(), reason));

        let provider = LocalShellProvider::spawn(cwd, cols, rows, output_cb, disconnect_cb)?;

        let info = ActiveSessionInfo {
            id: session_id.clone(),
            bookmark_id: None,
            label,
            protocol: ProtocolKind::Shell,
            host: "localhost".to_string(),
            port: 0,
            status: SessionStatus::Connected,
            // Regra inviolável: toda Sessão Ativa nasce com política OFF
            ai_policy: AiAccessPolicy::Off,
        };

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Lock do SessionManager corrompido".to_string()))?;
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::new(provider),
            },
        );
        Ok(info)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open_bookmark(
        &self,
        vault: Arc<Mutex<VaultService>>,
        bookmark_id: String,
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
    ) -> AppResult<ActiveSessionInfo> {
        let vault_for_read = Arc::clone(&vault);
        let (bookmark, resolved_cred) = tokio::task::spawn_blocking(move || {
            let guard = vault_for_read
                .lock()
                .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
            let bm = guard.get_bookmark(&bookmark_id)?;
            let cred = match bm.credential_id.as_deref() {
                Some(cid) => Some(guard.resolve_credential_secret(cid)?),
                None => None,
            };
            Ok::<_, AppError>((bm, cred))
        })
        .await
        .map_err(|e| AppError::Internal(format!("Falha na tarefa de leitura do Cofre: {e}")))??;

        match bookmark.protocol {
            ProtocolKind::Shell => {
                self.open_local_shell(bookmark.name, None, cols, rows, on_output, on_disconnect)
            }
            ProtocolKind::Ssh => {
                let credential = resolved_cred.ok_or_else(|| {
                    AppError::Validation(
                        "Vincule uma credencial da Lista de Usuários a este bookmark antes de conectar"
                            .to_string(),
                    )
                })?;
                self.open_ssh_session(
                    &bookmark,
                    credential,
                    vault,
                    cols,
                    rows,
                    on_output,
                    on_disconnect,
                )
                .await
            }
            ProtocolKind::Sftp => Err(AppError::Validation(
                "Sessões SFTP estarão disponíveis em breve na Milestone 2".to_string(),
            )),
            other => Err(AppError::Validation(format!(
                "Protocolo {} não disponível na V1",
                other.metadata().name
            ))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open_ssh_session(
        &self,
        bookmark: &SessionBookmark,
        credential: ResolvedCredentialSecret,
        vault: Arc<Mutex<VaultService>>,
        cols: u16,
        rows: u16,
        on_output: impl Fn(String, Vec<u8>) + Send + Sync + 'static,
        on_disconnect: impl Fn(String, String) + Send + Sync + 'static,
    ) -> AppResult<ActiveSessionInfo> {
        let session_id = Uuid::new_v4().to_string();
        let out_id = session_id.clone();
        let disc_id = session_id.clone();

        let output_cb: OutputCallback = Arc::new(move |bytes| on_output(out_id.clone(), bytes));
        let disconnect_cb: DisconnectCallback =
            Arc::new(move |reason| on_disconnect(disc_id.clone(), reason));

        let provider = SshProvider::connect(
            &bookmark.host,
            bookmark.port,
            credential,
            vault,
            cols,
            rows,
            output_cb,
            disconnect_cb,
        )
        .await?;

        let info = ActiveSessionInfo {
            id: session_id.clone(),
            bookmark_id: Some(bookmark.id.clone()),
            label: bookmark.name.clone(),
            protocol: ProtocolKind::Ssh,
            host: bookmark.host.clone(),
            port: bookmark.port,
            status: SessionStatus::Connected,
            // Regra inviolável: toda Sessão Ativa nasce com política OFF
            ai_policy: AiAccessPolicy::Off,
        };

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Lock do SessionManager corrompido".to_string()))?;
        guard.insert(
            session_id,
            ManagedSession {
                info: info.clone(),
                provider: Arc::new(provider),
            },
        );
        Ok(info)
    }

    pub fn write_input(&self, session_id: &str, data: &[u8]) -> AppResult<()> {
        let provider = self.get_provider(session_id)?;
        provider.write_input(data)
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let provider = self.get_provider(session_id)?;
        provider.resize(cols, rows)
    }

    pub fn mark_disconnected(&self, session_id: &str) {
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(session) = guard.get_mut(session_id) {
                session.info.status = SessionStatus::Disconnected;
            }
        }
    }

    pub fn close_session(&self, session_id: &str) -> AppResult<()> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Lock do SessionManager corrompido".to_string()))?;
        if let Some(session) = guard.remove(session_id) {
            let _ = session.provider.close();
        }
        Ok(())
    }

    pub fn list_sessions(&self) -> AppResult<Vec<ActiveSessionInfo>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Lock do SessionManager corrompido".to_string()))?;
        Ok(guard.values().map(|s| s.info.clone()).collect())
    }

    fn get_provider(&self, session_id: &str) -> AppResult<Arc<dyn SessionProvider>> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Lock do SessionManager corrompido".to_string()))?;
        guard
            .get(session_id)
            .map(|s| Arc::clone(&s.provider))
            .ok_or_else(|| AppError::NotFound(format!("Sessão ativa não encontrada: {session_id}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_local_shell_starts_with_ai_policy_off_and_closes_cleanly() {
        let manager = SessionManager::new();
        let info = manager
            .open_local_shell(
                "Shell Local".to_string(),
                None,
                80,
                24,
                |_id, _bytes| {},
                |_id, _reason| {},
            )
            .expect("open local shell");

        assert_eq!(info.ai_policy, AiAccessPolicy::Off);
        assert_eq!(info.status, SessionStatus::Connected);
        assert_eq!(manager.list_sessions().expect("list").len(), 1);

        manager.resize(&info.id, 120, 40).expect("resize");
        manager.close_session(&info.id).expect("close");
        assert!(manager.list_sessions().expect("list empty").is_empty());
    }

    #[tokio::test]
    async fn open_bookmark_rejects_sftp_with_m2_notice() {
        use crate::vault::bookmarks::BookmarkInput;
        use crate::vault::crypto::Argon2Config;
        use std::time::{SystemTime, UNIX_EPOCH};
        use zeroize::Zeroizing;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("warden-sftp-check-{nanos}.db"));
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("master-sftp-123".to_string()))
            .expect("create vault");
        let bm = vault
            .create_bookmark(BookmarkInput {
                name: "Arquivos Prod".to_string(),
                folder: None,
                protocol: ProtocolKind::Sftp,
                host: "10.0.0.10".to_string(),
                port: 22,
                credential_id: None,
            })
            .expect("create sftp bookmark");

        let vault = Arc::new(Mutex::new(vault));
        let manager = SessionManager::new();
        let err = manager
            .open_bookmark(vault, bm.id, 80, 24, |_id, _bytes| {}, |_id, _reason| {})
            .await
            .expect_err("sftp should not open ssh shell");

        match err {
            AppError::Validation(msg) => assert!(msg.contains("Milestone 2"), "unexpected: {msg}"),
            other => panic!("expected Validation error, got {other:?}"),
        }

        let _ = std::fs::remove_file(&path);
    }
}

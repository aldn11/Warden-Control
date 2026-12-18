use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client;
use russh::keys::{decode_secret_key, load_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKey};
use russh::ChannelMsg;
use tokio::sync::mpsc;

use crate::error::{AppError, AppResult};
use crate::providers::local_shell::{DisconnectCallback, OutputCallback};
use crate::providers::{ProtocolKind, SessionProvider};
use crate::vault::credentials::{CredentialAuthKind, ResolvedCredentialSecret};
use crate::vault::{HostKeyCheck, VaultService};

struct SshClientHandler {
    host: String,
    port: u16,
    vault: Arc<Mutex<VaultService>>,
    host_key_error: Arc<Mutex<Option<String>>>,
}

impl SshClientHandler {
    fn record_error(&self, message: String) {
        if let Ok(mut guard) = self.host_key_error.lock() {
            *guard = Some(message);
        }
    }
}

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKey,
    ) -> Result<bool, Self::Error> {
        let fingerprint = server_public_key.fingerprint(HashAlg::Sha256).to_string();
        let key_type = server_public_key.algorithm().as_str().to_string();
        let host = self.host.clone();
        let port = self.port;
        let vault = Arc::clone(&self.vault);

        let check_result = tokio::task::spawn_blocking(move || {
            let guard = vault
                .lock()
                .map_err(|_| AppError::Internal("Falha ao acessar estado do Cofre".to_string()))?;
            guard.verify_or_trust_host_key(&host, port, &key_type, &fingerprint)
        })
        .await;

        match check_result {
            Ok(Ok(HostKeyCheck::TrustedFirstUse)) => {
                tracing::info!(
                    host = %self.host,
                    port = self.port,
                    "SSH TOFU: chave do host registrada no primeiro uso"
                );
                Ok(true)
            }
            Ok(Ok(HostKeyCheck::Matched)) => Ok(true),
            Ok(Ok(HostKeyCheck::Mismatch { expected, actual })) => {
                let message = format!(
                    "ALERTA DE SEGURANÇA: a chave SSH de {}:{} mudou! Esperada: {expected}, recebida: {actual}. Conexão bloqueada.",
                    self.host, self.port
                );
                tracing::warn!(host = %self.host, port = self.port, "Host key SSH alterada (possível MITM)");
                self.record_error(message);
                Ok(false)
            }
            Ok(Err(err)) => {
                self.record_error(format!("Falha ao validar host key SSH: {err}"));
                Ok(false)
            }
            Err(err) => {
                self.record_error(format!(
                    "Falha na tarefa de validação de host key SSH: {err}"
                ));
                Ok(false)
            }
        }
    }
}

enum SshControlMsg {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Close,
}

pub struct SshProvider {
    control_tx: mpsc::UnboundedSender<SshControlMsg>,
    _handle: Arc<client::Handle<SshClientHandler>>,
}

impl SshProvider {
    #[allow(clippy::too_many_arguments)]
    pub async fn connect(
        host: &str,
        port: u16,
        credential: ResolvedCredentialSecret,
        vault: Arc<Mutex<VaultService>>,
        cols: u16,
        rows: u16,
        on_output: OutputCallback,
        on_disconnect: DisconnectCallback,
    ) -> AppResult<Self> {
        let config = Arc::new(client::Config {
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        });

        let host_key_error = Arc::new(Mutex::new(None));
        let handler = SshClientHandler {
            host: host.to_string(),
            port,
            vault,
            host_key_error: Arc::clone(&host_key_error),
        };

        let mut handle = client::connect(config, (host, port), handler)
            .await
            .map_err(|e| {
                if let Ok(mut guard) = host_key_error.lock() {
                    if let Some(msg) = guard.take() {
                        return AppError::Connection(msg);
                    }
                }
                AppError::Connection(format!("Falha ao conectar SSH em {host}:{port}: {e}"))
            })?;

        authenticate(&mut handle, credential).await?;

        let mut channel = handle
            .channel_open_session()
            .await
            .map_err(|e| AppError::Connection(format!("Falha ao abrir canal SSH: {e}")))?;

        channel
            .request_pty(
                false,
                "xterm-256color",
                u32::from(cols.max(10)),
                u32::from(rows.max(4)),
                0,
                0,
                &[],
            )
            .await
            .map_err(|e| AppError::Connection(format!("Falha ao solicitar PTY SSH: {e}")))?;

        channel
            .request_shell(false)
            .await
            .map_err(|e| AppError::Connection(format!("Falha ao iniciar shell remoto: {e}")))?;

        let (control_tx, mut control_rx) = mpsc::unbounded_channel::<SshControlMsg>();
        let shared_handle = Arc::new(handle);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    maybe_ctrl = control_rx.recv() => {
                        match maybe_ctrl {
                            Some(SshControlMsg::Input(bytes)) => {
                                if let Err(err) = channel.data(&bytes[..]).await {
                                    on_disconnect(format!("Erro ao enviar dados SSH: {err}"));
                                    break;
                                }
                            }
                            Some(SshControlMsg::Resize { cols, rows }) => {
                                let _ = channel
                                    .window_change(
                                        u32::from(cols.max(10)),
                                        u32::from(rows.max(4)),
                                        0,
                                        0,
                                    )
                                    .await;
                            }
                            Some(SshControlMsg::Close) | None => {
                                let _ = channel.eof().await;
                                let _ = channel.close().await;
                                on_disconnect("Sessão SSH encerrada".to_string());
                                break;
                            }
                        }
                    }
                    maybe_msg = channel.wait() => {
                        match maybe_msg {
                            Some(ChannelMsg::Data { data }) => {
                                on_output(data.to_vec());
                            }
                            Some(ChannelMsg::ExtendedData { data, .. }) => {
                                on_output(data.to_vec());
                            }
                            Some(ChannelMsg::Eof | ChannelMsg::Close) | None => {
                                on_disconnect("Conexão SSH encerrada pelo host remoto".to_string());
                                break;
                            }
                            Some(ChannelMsg::ExitStatus { exit_status }) => {
                                on_disconnect(format!("Shell remoto finalizado (código {exit_status})"));
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        Ok(Self {
            control_tx,
            _handle: shared_handle,
        })
    }
}

async fn authenticate(
    handle: &mut client::Handle<SshClientHandler>,
    credential: ResolvedCredentialSecret,
) -> AppResult<()> {
    let username = credential.username;
    let auth_result = match credential.auth_kind {
        CredentialAuthKind::Password => {
            let pwd = credential.password.as_deref().ok_or_else(|| {
                AppError::Validation("Credencial de senha sem senha salva".to_string())
            })?;
            handle
                .authenticate_password(&username, pwd.as_str())
                .await
                .map_err(|e| AppError::Connection(format!("Erro na autenticação por senha: {e}")))?
        }
        CredentialAuthKind::LocalKeyPath => {
            let raw_path = credential.key_path.as_deref().ok_or_else(|| {
                AppError::Validation("Caminho da chave SSH não configurado".to_string())
            })?;
            let expanded = expand_tilde(raw_path);
            let passphrase = credential.passphrase;
            let key = tokio::task::spawn_blocking(move || {
                let pass_ref = passphrase.as_deref().map(String::as_str);
                load_secret_key(&expanded, pass_ref).map_err(|e| {
                    AppError::Connection(format!(
                        "Falha ao carregar chave SSH '{}': {e}",
                        expanded.display()
                    ))
                })
            })
            .await
            .map_err(|e| {
                AppError::Internal(format!("Falha na tarefa de leitura de chave SSH: {e}"))
            })??;
            let hash_alg = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            handle
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg),
                )
                .await
                .map_err(|e| {
                    AppError::Connection(format!("Erro na autenticação por chave local: {e}"))
                })?
        }
        CredentialAuthKind::ImportedKey => {
            let pem = credential.private_key_pem.ok_or_else(|| {
                AppError::Validation("Chave privada importada ausente no Cofre".to_string())
            })?;
            let passphrase = credential.passphrase;
            let key = tokio::task::spawn_blocking(move || {
                let pass_ref = passphrase.as_deref().map(String::as_str);
                decode_secret_key(pem.as_str(), pass_ref).map_err(|e| {
                    AppError::Connection(format!("Falha ao decodificar chave importada: {e}"))
                })
            })
            .await
            .map_err(|e| {
                AppError::Internal(format!(
                    "Falha na tarefa de decodificação de chave SSH: {e}"
                ))
            })??;
            let hash_alg = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            handle
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg),
                )
                .await
                .map_err(|e| {
                    AppError::Connection(format!("Erro na autenticação por chave importada: {e}"))
                })?
        }
    };

    if !auth_result.success() {
        return Err(AppError::Connection(
            "Autenticação SSH recusada pelo servidor".to_string(),
        ));
    }
    Ok(())
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

impl SessionProvider for SshProvider {
    fn protocol(&self) -> ProtocolKind {
        ProtocolKind::Ssh
    }

    fn write_input(&self, data: &[u8]) -> AppResult<()> {
        self.control_tx
            .send(SshControlMsg::Input(data.to_vec()))
            .map_err(|_| AppError::Connection("Canal SSH desconectado".to_string()))
    }

    fn resize(&self, cols: u16, rows: u16) -> AppResult<()> {
        self.control_tx
            .send(SshControlMsg::Resize { cols, rows })
            .map_err(|_| AppError::Connection("Canal SSH desconectado".to_string()))
    }

    fn close(&self) -> AppResult<()> {
        let _ = self.control_tx.send(SshControlMsg::Close);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_home_tilde_paths() {
        let expanded = expand_tilde("~/.ssh/id_ed25519");
        assert!(expanded.ends_with(".ssh/id_ed25519"));
        assert!(!expanded.to_string_lossy().starts_with("~/"));
    }
}

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client;
use russh::keys::{decode_secret_key, load_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKey};
use russh::ChannelMsg;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::error::{AppError, AppResult};
use crate::providers::local_shell::{DisconnectCallback, OutputCallback};
use crate::providers::{ProtocolKind, SessionProvider};
use crate::security::sudo::SudoStreamSanitizer;
use crate::vault::credentials::{CredentialAuthKind, ResolvedCredentialSecret};
use crate::vault::{HostKeyCheck, VaultService};
use zeroize::Zeroizing;

pub(crate) struct SshClientHandler {
    host: String,
    port: u16,
    vault: Arc<Mutex<VaultService>>,
    host_key_error: Arc<Mutex<Option<String>>>,
    on_disconnect: Option<DisconnectCallback>,
    disconnect_notified: Arc<AtomicBool>,
}

impl SshClientHandler {
    fn record_error(&self, message: String) {
        if let Ok(mut guard) = self.host_key_error.lock() {
            *guard = Some(message);
        }
    }

    fn notify_disconnect_once(&self, reason: String) {
        if let Some(ref cb) = self.on_disconnect {
            if !self.disconnect_notified.swap(true, Ordering::SeqCst) {
                cb(reason);
            }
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

    async fn disconnected(
        &mut self,
        reason: client::DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        let message = match reason {
            client::DisconnectReason::ReceivedDisconnect(info) => {
                if info.message.trim().is_empty() {
                    "SFTP connection closed by remote host".to_string()
                } else {
                    format!("SFTP connection closed by remote host: {}", info.message)
                }
            }
            client::DisconnectReason::Error(err) => {
                format!("SFTP connection lost: {err}")
            }
        };
        self.notify_disconnect_once(message);
        Ok(())
    }
}

enum SshControlMsg {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Close,
}

pub struct SshProvider {
    protocol: ProtocolKind,
    control_tx: mpsc::UnboundedSender<SshControlMsg>,
    handle: Arc<client::Handle<SshClientHandler>>,
}

#[derive(Debug, Clone)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<u32>,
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
            on_disconnect: None,
            disconnect_notified: Arc::new(AtomicBool::new(false)),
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
            protocol: ProtocolKind::Ssh,
            control_tx,
            handle: shared_handle,
        })
    }

    pub async fn connect_sftp_only(
        host: &str,
        port: u16,
        credential: ResolvedCredentialSecret,
        vault: Arc<Mutex<VaultService>>,
        on_disconnect: DisconnectCallback,
    ) -> AppResult<Self> {
        let config = Arc::new(client::Config {
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        });

        let host_key_error = Arc::new(Mutex::new(None));
        let disconnect_notified = Arc::new(AtomicBool::new(false));
        let handler = SshClientHandler {
            host: host.to_string(),
            port,
            vault,
            host_key_error: Arc::clone(&host_key_error),
            on_disconnect: Some(Arc::clone(&on_disconnect)),
            disconnect_notified: Arc::clone(&disconnect_notified),
        };

        let mut handle = client::connect(config, (host, port), handler)
            .await
            .map_err(|e| {
                if let Ok(mut guard) = host_key_error.lock() {
                    if let Some(msg) = guard.take() {
                        return AppError::Connection(msg);
                    }
                }
                AppError::Connection(format!("Failed to connect SFTP to {host}:{port}: {e}"))
            })?;

        authenticate(&mut handle, credential).await?;

        let (control_tx, mut control_rx) = mpsc::unbounded_channel::<SshControlMsg>();
        let shared_handle = Arc::new(handle);
        let handle_for_close = Arc::clone(&shared_handle);

        tokio::spawn(async move {
            while let Some(msg) = control_rx.recv().await {
                if matches!(msg, SshControlMsg::Close) {
                    let _ = handle_for_close
                        .disconnect(russh::Disconnect::ByApplication, "", "en")
                        .await;
                    if !disconnect_notified.swap(true, Ordering::SeqCst) {
                        on_disconnect("SFTP session closed".to_string());
                    }
                    break;
                }
            }
        });

        Ok(Self {
            protocol: ProtocolKind::Sftp,
            control_tx,
            handle: shared_handle,
        })
    }

    pub(crate) fn ssh_handle(&self) -> Arc<client::Handle<SshClientHandler>> {
        Arc::clone(&self.handle)
    }

    /// Runs a command on a parallel SSH `exec` channel without touching the interactive PTY.
    pub async fn exec_command(&self, command: &str, timeout: Duration) -> AppResult<ExecOutput> {
        self.exec_command_streaming(command, timeout, |_| {}, |_| {})
            .await
    }

    /// Runs a command on a parallel SSH `exec` channel, streaming stdout/stderr chunks live
    /// without touching the user's interactive PTY.
    pub async fn exec_command_streaming<FOut, FErr>(
        &self,
        command: &str,
        timeout: Duration,
        on_stdout: FOut,
        on_stderr: FErr,
    ) -> AppResult<ExecOutput>
    where
        FOut: FnMut(&str) + Send,
        FErr: FnMut(&str) + Send,
    {
        self.exec_command_streaming_with_stdin(command, None, timeout, on_stdout, on_stderr)
            .await
    }

    /// Runs a command on a parallel SSH `exec` channel, optionally injecting a zeroized secret
    /// (e.g. `sudo -S` password) over stdin and scrubbing any marker/secret from all output streams.
    pub async fn exec_command_streaming_with_stdin<FOut, FErr>(
        &self,
        command: &str,
        stdin_secret: Option<Zeroizing<String>>,
        timeout: Duration,
        mut on_stdout: FOut,
        mut on_stderr: FErr,
    ) -> AppResult<ExecOutput>
    where
        FOut: FnMut(&str) + Send,
        FErr: FnMut(&str) + Send,
    {
        let handle = Arc::clone(&self.handle);
        let cmd = command.to_string();

        tokio::time::timeout(timeout, async move {
            let mut channel = handle.channel_open_session().await.map_err(|e| {
                AppError::Connection(format!("Failed to open SSH exec channel: {e}"))
            })?;

            channel.exec(true, cmd).await.map_err(|e| {
                AppError::Connection(format!("Failed to execute remote command: {e}"))
            })?;

            let mut out_sanitizer = SudoStreamSanitizer::new(stdin_secret.clone());
            let mut err_sanitizer = SudoStreamSanitizer::new(stdin_secret.clone());

            if let Some(secret) = stdin_secret {
                let payload = Zeroizing::new(format!("{}\n", secret.as_str()));
                let send_res = channel.data(payload.as_bytes()).await;
                let _ = channel.eof().await;
                drop(payload);
                drop(secret);
                send_res.map_err(|e| {
                    AppError::Connection(format!(
                        "Failed to send elevation secret to exec channel: {e}"
                    ))
                })?;
            }

            let mut stdout = String::new();
            let mut stderr = String::new();
            let mut exit_code = None;

            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { data } => {
                        let raw = String::from_utf8_lossy(&data);
                        let clean = out_sanitizer.feed(&raw);
                        if !clean.is_empty() {
                            on_stdout(&clean);
                            stdout.push_str(&clean);
                        }
                    }
                    ChannelMsg::ExtendedData { data, ext: 1 } => {
                        let raw = String::from_utf8_lossy(&data);
                        let clean = err_sanitizer.feed(&raw);
                        if !clean.is_empty() {
                            on_stderr(&clean);
                            stderr.push_str(&clean);
                        }
                    }
                    ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }

            let tail_out = out_sanitizer.finish();
            if !tail_out.is_empty() {
                on_stdout(&tail_out);
                stdout.push_str(&tail_out);
            }
            let tail_err = err_sanitizer.finish();
            if !tail_err.is_empty() {
                on_stderr(&tail_err);
                stderr.push_str(&tail_err);
            }

            Ok(ExecOutput {
                stdout,
                stderr,
                exit_code,
            })
        })
        .await
        .map_err(|_| AppError::Connection("Remote exec command timed out".to_string()))?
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
            let rsa_hash = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let hash_alg = if key.algorithm().is_rsa() {
                rsa_hash
            } else {
                None
            };
            handle
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg),
                )
                .await
                .map_err(|e| {
                    AppError::Connection(format!("Local SSH key authentication error: {e}"))
                })?
        }
        CredentialAuthKind::ImportedKey => {
            let pem = credential.private_key_pem.ok_or_else(|| {
                AppError::Validation("Imported private key is missing from Vault".to_string())
            })?;
            let passphrase = credential.passphrase;
            let key = tokio::task::spawn_blocking(move || {
                let pass_ref = passphrase.as_deref().map(String::as_str);
                decode_secret_key(pem.as_str(), pass_ref).map_err(|e| {
                    AppError::Connection(format!("Failed to decode imported private key: {e}"))
                })
            })
            .await
            .map_err(|e| AppError::Internal(format!("SSH key decode task failed: {e}")))??;
            let rsa_hash = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let hash_alg = if key.algorithm().is_rsa() {
                rsa_hash
            } else {
                None
            };
            handle
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg),
                )
                .await
                .map_err(|e| {
                    AppError::Connection(format!("Imported SSH key authentication error: {e}"))
                })?
        }
        CredentialAuthKind::SshAgent => {
            let mut agent = russh::keys::agent::client::AgentClient::connect_env()
                .await
                .map_err(|e| {
                    AppError::Connection(format!(
                        "Failed to connect to SSH agent (check SSH_AUTH_SOCK): {e}"
                    ))
                })?;
            let identities = agent.request_identities().await.map_err(|e| {
                AppError::Connection(format!("Failed to list keys from SSH agent: {e}"))
            })?;
            if identities.is_empty() {
                return Err(AppError::Connection(
                    "SSH agent has no loaded identities (run `ssh-add` to add a key)".to_string(),
                ));
            }
            let rsa_hash = handle
                .best_supported_rsa_hash()
                .await
                .ok()
                .flatten()
                .flatten();
            let mut last_result = None;
            for pubkey in identities {
                let hash_alg = if pubkey.algorithm().is_rsa() {
                    rsa_hash
                } else {
                    None
                };
                match handle
                    .authenticate_publickey_with(&username, pubkey, hash_alg, &mut agent)
                    .await
                {
                    Ok(res) if res.success() => {
                        last_result = Some(res);
                        break;
                    }
                    Ok(res) => {
                        last_result = Some(res);
                    }
                    Err(e) => {
                        tracing::debug!("SSH agent key attempt failed: {e}");
                    }
                }
            }
            last_result.ok_or_else(|| {
                AppError::Connection(
                    "SSH authentication rejected for all keys in SSH agent".to_string(),
                )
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSshKeyInfo {
    pub path: String,
    pub filename: String,
    pub has_pub_key: bool,
}

fn looks_like_private_key_file(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 64];
    let Ok(n) = file.read(&mut header) else {
        return false;
    };
    let prefix = String::from_utf8_lossy(&header[..n]);
    prefix.trim_start().starts_with("-----BEGIN ") && prefix.contains("PRIVATE KEY-----")
}

pub fn discover_local_ssh_keys_in(ssh_dir: &Path) -> Vec<LocalSshKeyInfo> {
    let Ok(entries) = std::fs::read_dir(ssh_dir) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if filename.ends_with(".pub")
            || filename.starts_with("known_hosts")
            || filename == "config"
            || filename.starts_with("authorized_keys")
        {
            continue;
        }
        if !looks_like_private_key_file(&path) {
            continue;
        }
        let has_pub_key = ssh_dir.join(format!("{filename}.pub")).is_file();
        keys.push(LocalSshKeyInfo {
            path: format!("~/.ssh/{filename}"),
            filename: filename.to_string(),
            has_pub_key,
        });
    }
    keys.sort_by(|a, b| a.filename.cmp(&b.filename));
    keys
}

pub fn discover_local_ssh_keys() -> Vec<LocalSshKeyInfo> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    discover_local_ssh_keys_in(&home.join(".ssh"))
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
        self.protocol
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

    #[test]
    fn discovers_private_keys_in_ssh_directory() {
        let dir = std::env::temp_dir().join(format!(
            "warden-ssh-discover-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("id_ed25519"),
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\n",
        )
        .expect("write key");
        std::fs::write(dir.join("id_ed25519.pub"), "ssh-ed25519 AAAA...").expect("write pub");
        std::fs::write(
            dir.join("prod_rsa"),
            "-----BEGIN RSA PRIVATE KEY-----\nxyz\n-----END RSA PRIVATE KEY-----\n",
        )
        .expect("write rsa");
        std::fs::write(dir.join("known_hosts"), "example.com ssh-ed25519 AAAA")
            .expect("write known_hosts");
        std::fs::write(dir.join("config"), "Host *\n  User admin\n").expect("write config");

        let found = discover_local_ssh_keys_in(&dir);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].filename, "id_ed25519");
        assert_eq!(found[0].path, "~/.ssh/id_ed25519");
        assert!(found[0].has_pub_key);
        assert_eq!(found[1].filename, "prod_rsa");
        assert!(!found[1].has_pub_key);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

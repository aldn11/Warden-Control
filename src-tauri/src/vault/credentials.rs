use std::fmt;

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::vault::VaultService;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialAuthKind {
    Password,
    LocalKeyPath,
    ImportedKey,
    SshAgent,
}

impl CredentialAuthKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::LocalKeyPath => "local_key_path",
            Self::ImportedKey => "imported_key",
            Self::SshAgent => "ssh_agent",
        }
    }

    pub fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "password" => Ok(Self::Password),
            "local_key_path" => Ok(Self::LocalKeyPath),
            "imported_key" => Ok(Self::ImportedKey),
            "ssh_agent" => Ok(Self::SshAgent),
            other => Err(AppError::Storage(format!(
                "Unknown authentication type in vault: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialSummary {
    pub id: String,
    pub label: String,
    pub username: String,
    pub auth_kind: CredentialAuthKind,
    pub key_path: Option<String>,
    pub has_secret: bool,
    pub has_passphrase: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialInput {
    pub label: String,
    pub username: String,
    pub auth_kind: CredentialAuthKind,
    pub password: Option<Zeroizing<String>>,
    pub key_path: Option<String>,
    pub private_key_pem: Option<Zeroizing<String>>,
    pub passphrase: Option<Zeroizing<String>>,
}

impl fmt::Debug for CredentialInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialInput")
            .field("label", &self.label)
            .field("username", &self.username)
            .field("auth_kind", &self.auth_kind)
            .field("key_path", &self.key_path)
            .field("password", &"[REDACTED]")
            .field("private_key_pem", &"[REDACTED]")
            .field("passphrase", &"[REDACTED]")
            .finish()
    }
}

pub struct ResolvedCredentialSecret {
    pub username: String,
    pub auth_kind: CredentialAuthKind,
    pub password: Option<Zeroizing<String>>,
    pub key_path: Option<String>,
    pub private_key_pem: Option<Zeroizing<String>>,
    pub passphrase: Option<Zeroizing<String>>,
}

impl fmt::Debug for ResolvedCredentialSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedCredentialSecret")
            .field("username", &self.username)
            .field("auth_kind", &self.auth_kind)
            .field("key_path", &self.key_path)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

impl VaultService {
    pub fn list_credentials(&self) -> AppResult<Vec<CredentialSummary>> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, label, username, auth_kind, encrypted_secret, encrypted_passphrase,
                        key_path, created_at, updated_at
                 FROM credentials
                 ORDER BY label COLLATE NOCASE ASC",
            )
            .map_err(|e| AppError::Storage(format!("Falha ao consultar credenciais: {e}")))?;

        let rows = stmt
            .query_map([], |row| {
                let auth_kind_str: String = row.get(3)?;
                let enc_secret: Option<Vec<u8>> = row.get(4)?;
                let enc_passphrase: Option<Vec<u8>> = row.get(5)?;
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    auth_kind_str,
                    enc_secret.is_some(),
                    enc_passphrase.is_some(),
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .map_err(|e| AppError::Storage(format!("Falha ao ler credenciais: {e}")))?;

        let mut list = Vec::new();
        for row in rows {
            let (
                id,
                label,
                username,
                auth_kind_str,
                has_secret,
                has_passphrase,
                key_path,
                created_at,
                updated_at,
            ) = row.map_err(|e| AppError::Storage(format!("Erro de linha SQLite: {e}")))?;
            list.push(CredentialSummary {
                id,
                label,
                username,
                auth_kind: CredentialAuthKind::from_db(&auth_kind_str)?,
                key_path,
                has_secret,
                has_passphrase,
                created_at,
                updated_at,
            });
        }
        Ok(list)
    }

    pub fn create_credential(&self, input: CredentialInput) -> AppResult<CredentialSummary> {
        validate_credential_input(&input, true)?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();

        let (encrypted_secret, key_path) = match input.auth_kind {
            CredentialAuthKind::Password => {
                let pwd = input.password.unwrap_or_default();
                (Some(self.encrypt_field(pwd.as_bytes())?), None)
            }
            CredentialAuthKind::LocalKeyPath => (
                None,
                input
                    .key_path
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty()),
            ),
            CredentialAuthKind::ImportedKey => {
                let pem = input.private_key_pem.unwrap_or_default();
                (Some(self.encrypt_field(pem.as_bytes())?), None)
            }
            CredentialAuthKind::SshAgent => (None, None),
        };

        let encrypted_passphrase = if matches!(
            input.auth_kind,
            CredentialAuthKind::Password | CredentialAuthKind::SshAgent
        ) {
            None
        } else {
            match input.passphrase.filter(|p| !p.is_empty()) {
                Some(pass) => Some(self.encrypt_field(pass.as_bytes())?),
                None => None,
            }
        };

        let conn = self.open_connection()?;
        conn.execute(
            "INSERT INTO credentials (
                id, label, username, auth_kind, encrypted_secret, encrypted_passphrase,
                key_path, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                input.label.trim(),
                input.username.trim(),
                input.auth_kind.as_str(),
                encrypted_secret,
                encrypted_passphrase,
                key_path,
                now,
                now,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao salvar credencial: {e}")))?;

        Ok(CredentialSummary {
            id,
            label: input.label.trim().to_string(),
            username: input.username.trim().to_string(),
            auth_kind: input.auth_kind,
            key_path,
            has_secret: encrypted_secret.is_some(),
            has_passphrase: encrypted_passphrase.is_some(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_credential(
        &self,
        id: &str,
        input: CredentialInput,
    ) -> AppResult<CredentialSummary> {
        validate_credential_input(&input, false)?;
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }

        struct ExistingRow {
            auth_kind: String,
            secret: Option<Vec<u8>>,
            passphrase: Option<Vec<u8>>,
            created_at: String,
        }

        let conn = self.open_connection()?;
        let existing = conn
            .query_row(
                "SELECT auth_kind, encrypted_secret, encrypted_passphrase, created_at
                 FROM credentials WHERE id = ?1",
                params![id],
                |row| {
                    Ok(ExistingRow {
                        auth_kind: row.get(0)?,
                        secret: row.get(1)?,
                        passphrase: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|e| AppError::Storage(format!("Falha ao buscar credencial: {e}")))?;

        let ExistingRow {
            auth_kind: prev_auth_kind_str,
            secret: prev_secret,
            passphrase: prev_passphrase,
            created_at,
        } = existing
            .ok_or_else(|| AppError::NotFound(format!("Credencial não encontrada: {id}")))?;
        let prev_auth_kind = CredentialAuthKind::from_db(&prev_auth_kind_str)?;
        let same_auth_kind = prev_auth_kind == input.auth_kind;

        let (encrypted_secret, key_path) = match input.auth_kind {
            CredentialAuthKind::Password => {
                let next = match input.password.filter(|p| !p.is_empty()) {
                    Some(pwd) => Some(self.encrypt_field(pwd.as_bytes())?),
                    None if same_auth_kind && prev_secret.is_some() => prev_secret,
                    None => {
                        return Err(AppError::Validation(
                            "A senha é obrigatória ao alterar o tipo de autenticação para Senha"
                                .to_string(),
                        ));
                    }
                };
                (next, None)
            }
            CredentialAuthKind::LocalKeyPath => (
                None,
                input
                    .key_path
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty()),
            ),
            CredentialAuthKind::ImportedKey => {
                let next = match input.private_key_pem.filter(|p| !p.trim().is_empty()) {
                    Some(pem) => Some(self.encrypt_field(pem.as_bytes())?),
                    None if same_auth_kind && prev_secret.is_some() => prev_secret,
                    None => {
                        return Err(AppError::Validation(
                            "A chave privada é obrigatória ao alterar o tipo de autenticação para Chave Importada"
                                .to_string(),
                        ));
                    }
                };
                (next, None)
            }
            CredentialAuthKind::SshAgent => (None, None),
        };

        let encrypted_passphrase = if matches!(
            input.auth_kind,
            CredentialAuthKind::Password | CredentialAuthKind::SshAgent
        ) {
            None
        } else {
            match input.passphrase {
                Some(pass) if !pass.is_empty() => Some(self.encrypt_field(pass.as_bytes())?),
                Some(_) => None,
                None if matches!(
                    prev_auth_kind,
                    CredentialAuthKind::Password | CredentialAuthKind::SshAgent
                ) =>
                {
                    None
                }
                None => prev_passphrase,
            }
        };

        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE credentials
             SET label = ?1, username = ?2, auth_kind = ?3,
                 encrypted_secret = ?4, encrypted_passphrase = ?5,
                 key_path = ?6, updated_at = ?7
             WHERE id = ?8",
            params![
                input.label.trim(),
                input.username.trim(),
                input.auth_kind.as_str(),
                encrypted_secret,
                encrypted_passphrase,
                key_path,
                now,
                id,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao atualizar credencial: {e}")))?;

        Ok(CredentialSummary {
            id: id.to_string(),
            label: input.label.trim().to_string(),
            username: input.username.trim().to_string(),
            auth_kind: input.auth_kind,
            key_path,
            has_secret: encrypted_secret.is_some(),
            has_passphrase: encrypted_passphrase.is_some(),
            created_at,
            updated_at: now,
        })
    }

    pub fn delete_credential(&self, id: &str) -> AppResult<()> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        let affected = conn
            .execute("DELETE FROM credentials WHERE id = ?1", params![id])
            .map_err(|e| AppError::Storage(format!("Falha ao excluir credencial: {e}")))?;
        if affected == 0 {
            return Err(AppError::NotFound(format!(
                "Credencial não encontrada: {id}"
            )));
        }
        Ok(())
    }

    pub fn resolve_credential_secret(&self, id: &str) -> AppResult<ResolvedCredentialSecret> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        struct SecretRow {
            username: String,
            auth_kind: String,
            enc_secret: Option<Vec<u8>>,
            enc_passphrase: Option<Vec<u8>>,
            key_path: Option<String>,
        }

        let conn = self.open_connection()?;
        let row = conn
            .query_row(
                "SELECT username, auth_kind, encrypted_secret, encrypted_passphrase, key_path
                 FROM credentials WHERE id = ?1",
                params![id],
                |r| {
                    Ok(SecretRow {
                        username: r.get(0)?,
                        auth_kind: r.get(1)?,
                        enc_secret: r.get(2)?,
                        enc_passphrase: r.get(3)?,
                        key_path: r.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(|e| AppError::Storage(format!("Falha ao resolver credencial: {e}")))?;

        let SecretRow {
            username,
            auth_kind: auth_kind_str,
            enc_secret,
            enc_passphrase,
            key_path,
        } = row.ok_or_else(|| AppError::NotFound(format!("Credencial não encontrada: {id}")))?;
        let auth_kind = CredentialAuthKind::from_db(&auth_kind_str)?;

        let decrypted_secret = match enc_secret {
            Some(blob) => Some(self.decrypt_string(&blob)?),
            None => None,
        };

        let passphrase = match enc_passphrase {
            Some(blob) => Some(self.decrypt_string(&blob)?),
            None => None,
        };

        let (password, private_key_pem) = match auth_kind {
            CredentialAuthKind::Password => (decrypted_secret, None),
            CredentialAuthKind::ImportedKey => (None, decrypted_secret),
            CredentialAuthKind::LocalKeyPath | CredentialAuthKind::SshAgent => (None, None),
        };

        Ok(ResolvedCredentialSecret {
            username,
            auth_kind,
            password,
            key_path,
            private_key_pem,
            passphrase,
        })
    }
}

fn validate_credential_input(input: &CredentialInput, is_create: bool) -> AppResult<()> {
    if input.label.trim().is_empty() {
        return Err(AppError::Validation(
            "O apelido da credencial é obrigatório".to_string(),
        ));
    }
    if input.username.trim().is_empty() {
        return Err(AppError::Validation(
            "O nome de usuário é obrigatório".to_string(),
        ));
    }
    match input.auth_kind {
        CredentialAuthKind::Password => {
            if is_create && input.password.as_deref().is_none_or(|p| p.is_empty()) {
                return Err(AppError::Validation(
                    "A senha é obrigatória para autenticação por senha".to_string(),
                ));
            }
        }
        CredentialAuthKind::LocalKeyPath => {
            if input.key_path.as_deref().unwrap_or("").trim().is_empty() {
                return Err(AppError::Validation(
                    "O caminho da chave SSH local é obrigatório".to_string(),
                ));
            }
        }
        CredentialAuthKind::ImportedKey => {
            if is_create
                && input
                    .private_key_pem
                    .as_deref()
                    .is_none_or(|p| p.trim().is_empty())
            {
                return Err(AppError::Validation(
                    "Private key PEM contents are required for import".to_string(),
                ));
            }
        }
        CredentialAuthKind::SshAgent => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::crypto::Argon2Config;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unlocked_test_vault(name: &str) -> (VaultService, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("warden-creds-{name}-{nanos}.db"));
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("test-master".to_string()))
            .expect("create vault");
        (vault, path)
    }

    #[test]
    fn crud_credentials_and_encrypts_imported_private_key() {
        let (vault, path) = unlocked_test_vault("crud");

        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nSUPER_SECRET_KEY_MATERIAL\n-----END OPENSSH PRIVATE KEY-----";
        let created = vault
            .create_credential(CredentialInput {
                label: "Prod Root".to_string(),
                username: "root".to_string(),
                auth_kind: CredentialAuthKind::ImportedKey,
                password: None,
                key_path: None,
                private_key_pem: Some(Zeroizing::new(pem.to_string())),
                passphrase: Some(Zeroizing::new("key-passphrase-99".to_string())),
            })
            .expect("create imported key");

        assert!(created.has_secret);
        assert!(created.has_passphrase);

        // Raw database file MUST NOT contain plaintext PEM or passphrase
        let raw = fs::read(&path).expect("read db");
        let raw_text = String::from_utf8_lossy(&raw);
        assert!(!raw_text.contains("SUPER_SECRET_KEY_MATERIAL"));
        assert!(!raw_text.contains("key-passphrase-99"));

        // Resolve secret returns exact decrypted values
        let resolved = vault
            .resolve_credential_secret(&created.id)
            .expect("resolve");
        assert_eq!(
            resolved.private_key_pem.as_deref().map(String::as_str),
            Some(pem)
        );
        assert_eq!(
            resolved.passphrase.as_deref().map(String::as_str),
            Some("key-passphrase-99")
        );

        // Update label & switch to local key path
        let updated = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "Prod Deploy".to_string(),
                    username: "deploy".to_string(),
                    auth_kind: CredentialAuthKind::LocalKeyPath,
                    password: None,
                    key_path: Some("~/.ssh/id_ed25519".to_string()),
                    private_key_pem: None,
                    passphrase: None,
                },
            )
            .expect("update");
        assert_eq!(updated.label, "Prod Deploy");
        assert_eq!(updated.key_path.as_deref(), Some("~/.ssh/id_ed25519"));
        assert!(!updated.has_secret);

        let all = vault.list_credentials().expect("list");
        assert_eq!(all.len(), 1);

        vault.delete_credential(&created.id).expect("delete");
        assert!(vault
            .list_credentials()
            .expect("list after delete")
            .is_empty());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn update_rejects_switching_secret_kind_without_new_secret_and_allows_clearing_passphrase() {
        let (vault, path) = unlocked_test_vault("update-switch");

        let created = vault
            .create_credential(CredentialInput {
                label: "App Server".to_string(),
                username: "deploy".to_string(),
                auth_kind: CredentialAuthKind::Password,
                password: Some(Zeroizing::new("super-password".to_string())),
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            })
            .expect("create password cred");

        // Switching from Password to ImportedKey without PEM must fail (never reuse old password!)
        let err = vault.update_credential(
            &created.id,
            CredentialInput {
                label: "App Server".to_string(),
                username: "deploy".to_string(),
                auth_kind: CredentialAuthKind::ImportedKey,
                password: None,
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            },
        );
        assert!(matches!(err, Err(AppError::Validation(_))));

        // Switching to ImportedKey WITH a PEM and passphrase succeeds
        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nTEST\n-----END OPENSSH PRIVATE KEY-----";
        let switched = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "App Server".to_string(),
                    username: "deploy".to_string(),
                    auth_kind: CredentialAuthKind::ImportedKey,
                    password: None,
                    key_path: None,
                    private_key_pem: Some(Zeroizing::new(pem.to_string())),
                    passphrase: Some(Zeroizing::new("secret-passphrase".to_string())),
                },
            )
            .expect("switch to imported key");
        assert!(switched.has_secret);
        assert!(switched.has_passphrase);

        // Switching back to Password without a new password must also fail
        let err_back = vault.update_credential(
            &created.id,
            CredentialInput {
                label: "App Server".to_string(),
                username: "deploy".to_string(),
                auth_kind: CredentialAuthKind::Password,
                password: None,
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            },
        );
        assert!(matches!(err_back, Err(AppError::Validation(_))));

        // Clearing passphrase with Some("") removes it while preserving existing PEM
        let cleared = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "App Server".to_string(),
                    username: "deploy".to_string(),
                    auth_kind: CredentialAuthKind::ImportedKey,
                    password: None,
                    key_path: None,
                    private_key_pem: None,
                    passphrase: Some(Zeroizing::new(String::new())),
                },
            )
            .expect("clear passphrase");
        assert!(cleared.has_secret);
        assert!(!cleared.has_passphrase);

        let resolved = vault
            .resolve_credential_secret(&created.id)
            .expect("resolve after clear");
        assert_eq!(
            resolved.private_key_pem.as_deref().map(String::as_str),
            Some(pem)
        );
        assert!(resolved.passphrase.is_none());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn ssh_agent_credential_requires_no_secret_or_key_path() {
        let (vault, path) = unlocked_test_vault("ssh-agent");

        let created = vault
            .create_credential(CredentialInput {
                label: "Agent Deploy".to_string(),
                username: "deploy".to_string(),
                auth_kind: CredentialAuthKind::SshAgent,
                password: None,
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            })
            .expect("create ssh agent credential");

        assert_eq!(created.auth_kind, CredentialAuthKind::SshAgent);
        assert!(!created.has_secret);
        assert!(!created.has_passphrase);
        assert!(created.key_path.is_none());

        let resolved = vault
            .resolve_credential_secret(&created.id)
            .expect("resolve ssh agent credential");
        assert_eq!(resolved.auth_kind, CredentialAuthKind::SshAgent);
        assert_eq!(resolved.username, "deploy");
        assert!(resolved.password.is_none());
        assert!(resolved.private_key_pem.is_none());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn update_credential_handles_ssh_agent_variant_transitions() {
        let (vault, path) = unlocked_test_vault("ssh-agent-transitions");

        // 1. Start with Password -> switch to SshAgent: must clear encrypted_secret
        let created = vault
            .create_credential(CredentialInput {
                label: "Edge Host".to_string(),
                username: "ops".to_string(),
                auth_kind: CredentialAuthKind::Password,
                password: Some(Zeroizing::new("initial-secret".to_string())),
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            })
            .expect("create password credential");
        assert!(created.has_secret);

        let as_agent = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "Edge Host".to_string(),
                    username: "ops".to_string(),
                    auth_kind: CredentialAuthKind::SshAgent,
                    password: None,
                    key_path: Some("~/.ssh/ignored".to_string()),
                    private_key_pem: None,
                    passphrase: Some(Zeroizing::new("ignored-passphrase".to_string())),
                },
            )
            .expect("switch password -> ssh_agent");
        assert_eq!(as_agent.auth_kind, CredentialAuthKind::SshAgent);
        assert!(!as_agent.has_secret);
        assert!(!as_agent.has_passphrase);
        assert!(as_agent.key_path.is_none());

        let resolved = vault
            .resolve_credential_secret(&created.id)
            .expect("resolve after password -> ssh_agent");
        assert!(resolved.password.is_none());
        assert!(resolved.private_key_pem.is_none());
        assert!(resolved.passphrase.is_none());

        // 2. SshAgent -> Password without new password must be rejected
        let err_pwd = vault.update_credential(
            &created.id,
            CredentialInput {
                label: "Edge Host".to_string(),
                username: "ops".to_string(),
                auth_kind: CredentialAuthKind::Password,
                password: None,
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            },
        );
        assert!(matches!(err_pwd, Err(AppError::Validation(_))));

        // 3. SshAgent -> ImportedKey without new PEM must be rejected
        let err_pem = vault.update_credential(
            &created.id,
            CredentialInput {
                label: "Edge Host".to_string(),
                username: "ops".to_string(),
                auth_kind: CredentialAuthKind::ImportedKey,
                password: None,
                key_path: None,
                private_key_pem: None,
                passphrase: None,
            },
        );
        assert!(matches!(err_pem, Err(AppError::Validation(_))));

        // 4. SshAgent -> ImportedKey WITH PEM and passphrase succeeds
        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nAGENT_TRANSITION_KEY\n-----END OPENSSH PRIVATE KEY-----";
        let as_imported = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "Edge Host".to_string(),
                    username: "ops".to_string(),
                    auth_kind: CredentialAuthKind::ImportedKey,
                    password: None,
                    key_path: None,
                    private_key_pem: Some(Zeroizing::new(pem.to_string())),
                    passphrase: Some(Zeroizing::new("key-pass".to_string())),
                },
            )
            .expect("switch ssh_agent -> imported_key");
        assert!(as_imported.has_secret);
        assert!(as_imported.has_passphrase);

        // 5. ImportedKey -> SshAgent must clear both encrypted_secret and encrypted_passphrase
        let back_to_agent = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "Edge Host".to_string(),
                    username: "ops".to_string(),
                    auth_kind: CredentialAuthKind::SshAgent,
                    password: None,
                    key_path: None,
                    private_key_pem: None,
                    passphrase: None,
                },
            )
            .expect("switch imported_key -> ssh_agent");
        assert_eq!(back_to_agent.auth_kind, CredentialAuthKind::SshAgent);
        assert!(!back_to_agent.has_secret);
        assert!(!back_to_agent.has_passphrase);

        let resolved_agent = vault
            .resolve_credential_secret(&created.id)
            .expect("resolve after imported_key -> ssh_agent");
        assert!(resolved_agent.private_key_pem.is_none());
        assert!(resolved_agent.passphrase.is_none());

        // 6. SshAgent -> LocalKeyPath without passphrase succeeds with no stale passphrase
        let as_local = vault
            .update_credential(
                &created.id,
                CredentialInput {
                    label: "Edge Host".to_string(),
                    username: "ops".to_string(),
                    auth_kind: CredentialAuthKind::LocalKeyPath,
                    password: None,
                    key_path: Some("~/.ssh/id_ed25519".to_string()),
                    private_key_pem: None,
                    passphrase: None,
                },
            )
            .expect("switch ssh_agent -> local_key_path");
        assert_eq!(as_local.auth_kind, CredentialAuthKind::LocalKeyPath);
        assert!(!as_local.has_secret);
        assert!(!as_local.has_passphrase);

        let _ = fs::remove_file(&path);
    }
}

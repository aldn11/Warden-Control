pub mod audit;
pub mod bookmarks;
pub mod credentials;
pub mod crypto;
pub mod macros;

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::vault::crypto::{
    decrypt_bytes, derive_kek, encrypt_bytes, generate_random_key, generate_salt, Argon2Config,
    SecretKey,
};

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyCheck {
    TrustedFirstUse,
    Matched,
    Mismatch { expected: String, actual: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub initialized: bool,
    pub unlocked: bool,
    pub auto_lock_minutes: Option<u32>,
    pub vault_path: String,
}

pub struct VaultService {
    db_path: PathBuf,
    argon2_config: Argon2Config,
    dek: Option<SecretKey>,
    auto_lock_minutes: Option<u32>,
}

impl VaultService {
    pub fn new(db_path: PathBuf) -> Self {
        Self::with_config(db_path, Argon2Config::production())
    }

    pub fn with_config(db_path: PathBuf, argon2_config: Argon2Config) -> Self {
        let auto_lock_minutes = read_auto_lock_setting(&db_path).unwrap_or(None);
        Self {
            db_path,
            argon2_config,
            dek: None,
            auto_lock_minutes,
        }
    }

    pub fn default_vault_path() -> AppResult<PathBuf> {
        let base = dirs::data_dir().ok_or_else(|| {
            AppError::Storage("Não foi possível determinar XDG_DATA_HOME".to_string())
        })?;
        Ok(base.join("warden-control").join("vault.db"))
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn argon2_config(&self) -> Argon2Config {
        self.argon2_config
    }

    pub fn is_initialized(&self) -> bool {
        if !self.db_path.exists() {
            return false;
        }
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.query_row("SELECT 1 FROM vault_meta WHERE id = 1", [], |row| {
            row.get::<_, i64>(0)
        })
        .optional()
        .ok()
        .flatten()
        .is_some()
    }

    pub fn is_unlocked(&self) -> bool {
        self.dek.is_some()
    }

    pub fn status(&self) -> VaultStatus {
        VaultStatus {
            initialized: self.is_initialized(),
            unlocked: self.is_unlocked(),
            auto_lock_minutes: self.auto_lock_minutes,
            vault_path: self.db_path.display().to_string(),
        }
    }

    pub fn create_vault(&mut self, master_password: Zeroizing<String>) -> AppResult<VaultStatus> {
        if master_password.len() < 4 {
            return Err(AppError::Validation(
                "A Senha Mestra deve ter pelo menos 4 caracteres".to_string(),
            ));
        }
        if self.is_initialized() {
            return Err(AppError::Validation(
                "O Cofre já foi inicializado neste caminho".to_string(),
            ));
        }

        if let Some(parent) = self.db_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let salt = generate_salt();
        let kek = derive_kek(master_password.as_bytes(), &salt, self.argon2_config)?;
        let dek = generate_random_key();
        let wrapped_dek = encrypt_bytes(&kek, dek.as_bytes())?;

        let conn = self.open_connection()?;
        initialize_schema(&conn)?;

        conn.execute(
            "INSERT INTO vault_meta (
                id, schema_version, kdf_salt, kdf_m_cost, kdf_t_cost, kdf_p_cost,
                wrapped_dek, auto_lock_minutes
            ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, NULL)",
            params![
                SCHEMA_VERSION,
                salt.as_slice(),
                self.argon2_config.m_cost,
                self.argon2_config.t_cost,
                self.argon2_config.p_cost,
                wrapped_dek.as_slice(),
            ],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao salvar metadados do cofre: {e}")))?;

        self.dek = Some(dek);
        self.auto_lock_minutes = None;
        Ok(self.status())
    }

    pub fn unlock(&mut self, master_password: Zeroizing<String>) -> AppResult<VaultStatus> {
        if !self.is_initialized() {
            return Err(AppError::NotFound("Cofre não inicializado".to_string()));
        }

        let conn = self.open_connection()?;
        let (salt, m_cost, t_cost, p_cost, wrapped_dek, auto_lock): (
            Vec<u8>,
            u32,
            u32,
            u32,
            Vec<u8>,
            Option<u32>,
        ) = conn
            .query_row(
                "SELECT kdf_salt, kdf_m_cost, kdf_t_cost, kdf_p_cost, wrapped_dek, auto_lock_minutes
                 FROM vault_meta WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .map_err(|e| AppError::Storage(format!("Falha ao ler metadados do cofre: {e}")))?;

        let cfg = Argon2Config {
            m_cost,
            t_cost,
            p_cost,
        };
        let kek = derive_kek(master_password.as_bytes(), &salt, cfg)?;
        let dek_vec = decrypt_bytes(&kek, &wrapped_dek)?;
        let dek = SecretKey::try_from_slice(dek_vec.as_slice())?;

        self.dek = Some(dek);
        self.auto_lock_minutes = auto_lock;
        Ok(self.status())
    }

    pub fn lock(&mut self) -> VaultStatus {
        self.dek = None;
        self.status()
    }

    pub fn set_auto_lock_minutes(&mut self, minutes: Option<u32>) -> AppResult<VaultStatus> {
        self.require_dek()?;
        if let Some(m) = minutes {
            if m == 0 || m > 1_440 {
                return Err(AppError::Validation(
                    "O tempo de auto-bloqueio deve estar entre 1 e 1440 minutos".to_string(),
                ));
            }
        }
        let conn = self.open_connection()?;
        conn.execute(
            "UPDATE vault_meta SET auto_lock_minutes = ?1 WHERE id = 1",
            params![minutes],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao atualizar auto-bloqueio: {e}")))?;

        self.auto_lock_minutes = minutes;
        Ok(self.status())
    }

    pub fn export_backup(&self, destination: &Path) -> AppResult<()> {
        if !self.is_initialized() {
            return Err(AppError::NotFound("Cofre não inicializado".to_string()));
        }
        if let Some(parent) = destination.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        if destination.exists() {
            fs::remove_file(destination)?;
        }

        let src_conn = self.open_connection()?;
        let mut dst_conn = Connection::open(destination)
            .map_err(|e| AppError::Storage(format!("Falha ao criar arquivo de backup: {e}")))?;
        let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn)
            .map_err(|e| AppError::Storage(format!("Falha ao iniciar backup SQLite: {e}")))?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|e| AppError::Storage(format!("Falha ao concluir backup SQLite: {e}")))?;
        Ok(())
    }

    pub fn import_backup(&mut self, source: &Path) -> AppResult<VaultStatus> {
        if !source.exists() {
            return Err(AppError::NotFound(format!(
                "Arquivo de backup não encontrado: {}",
                source.display()
            )));
        }

        // Validate that the source file is a valid Warden Control vault
        let check_conn = Connection::open(source)
            .map_err(|e| AppError::Validation(format!("Arquivo SQLite inválido: {e}")))?;
        let valid: Option<i64> = check_conn
            .query_row("SELECT 1 FROM vault_meta WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|_| {
                AppError::Validation("Arquivo não é um Cofre válido do Warden Control".to_string())
            })?;
        if valid.is_none() {
            return Err(AppError::Validation(
                "Arquivo não contém metadados válidos do Cofre".to_string(),
            ));
        }
        drop(check_conn);

        if let Some(parent) = self.db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        self.dek = None;
        fs::copy(source, &self.db_path)?;
        self.auto_lock_minutes = read_auto_lock_setting(&self.db_path).unwrap_or(None);
        Ok(self.status())
    }

    pub fn encrypt_field(&self, plaintext: &[u8]) -> AppResult<Vec<u8>> {
        let dek = self.require_dek()?;
        encrypt_bytes(dek, plaintext)
    }

    pub fn decrypt_field(&self, blob: &[u8]) -> AppResult<Zeroizing<Vec<u8>>> {
        let dek = self.require_dek()?;
        decrypt_bytes(dek, blob)
    }

    pub fn decrypt_string(&self, blob: &[u8]) -> AppResult<Zeroizing<String>> {
        let mut decrypted = self.decrypt_field(blob)?;
        let raw_bytes = std::mem::take(&mut *decrypted);
        let text = String::from_utf8(raw_bytes).map_err(|err| {
            let _invalid = Zeroizing::new(err.into_bytes());
            AppError::Crypto("Invalid UTF-8 in decrypted vault field".to_string())
        })?;
        Ok(Zeroizing::new(text))
    }

    pub fn verify_or_trust_host_key(
        &self,
        host: &str,
        port: u16,
        key_type: &str,
        fingerprint: &str,
    ) -> AppResult<HostKeyCheck> {
        let conn = self.open_connection()?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS known_hosts (
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                key_type TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (host, port)
            );",
        )
        .map_err(|e| AppError::Storage(format!("Falha ao preparar tabela known_hosts: {e}")))?;

        let existing: Option<String> = conn
            .query_row(
                "SELECT fingerprint FROM known_hosts WHERE host = ?1 AND port = ?2",
                params![host, port],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| AppError::Storage(format!("Falha ao consultar known_hosts: {e}")))?;

        match existing {
            Some(expected) if expected == fingerprint => Ok(HostKeyCheck::Matched),
            Some(expected) => Ok(HostKeyCheck::Mismatch {
                expected,
                actual: fingerprint.to_string(),
            }),
            None => {
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "INSERT INTO known_hosts (host, port, key_type, fingerprint, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![host, port, key_type, fingerprint, now],
                )
                .map_err(|e| AppError::Storage(format!("Falha ao registrar host key TOFU: {e}")))?;
                Ok(HostKeyCheck::TrustedFirstUse)
            }
        }
    }

    pub fn open_connection(&self) -> AppResult<Connection> {
        let conn = Connection::open(&self.db_path)
            .map_err(|e| AppError::Storage(format!("Falha ao abrir SQLite do cofre: {e}")))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| AppError::Storage(format!("Falha ao configurar PRAGMA SQLite: {e}")))?;
        Ok(conn)
    }

    fn require_dek(&self) -> AppResult<&SecretKey> {
        self.dek.as_ref().ok_or(AppError::VaultLocked)
    }
}

fn read_auto_lock_setting(db_path: &Path) -> AppResult<Option<u32>> {
    if !db_path.exists() {
        return Ok(None);
    }
    let conn = Connection::open(db_path)
        .map_err(|e| AppError::Storage(format!("Falha ao abrir SQLite: {e}")))?;
    let val: Option<Option<u32>> = conn
        .query_row(
            "SELECT auto_lock_minutes FROM vault_meta WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| AppError::Storage(format!("Falha ao ler auto_lock_minutes: {e}")))?;
    Ok(val.flatten())
}

fn initialize_schema(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS vault_meta (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            schema_version INTEGER NOT NULL,
            kdf_salt BLOB NOT NULL,
            kdf_m_cost INTEGER NOT NULL,
            kdf_t_cost INTEGER NOT NULL,
            kdf_p_cost INTEGER NOT NULL,
            wrapped_dek BLOB NOT NULL,
            auto_lock_minutes INTEGER
        );

        CREATE TABLE IF NOT EXISTS credentials (
            id TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            username TEXT NOT NULL,
            auth_kind TEXT NOT NULL,
            encrypted_secret BLOB,
            encrypted_passphrase BLOB,
            key_path TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS bookmarks (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            folder TEXT,
            protocol TEXT NOT NULL,
            host TEXT NOT NULL,
            port INTEGER NOT NULL,
            credential_id TEXT REFERENCES credentials(id) ON DELETE SET NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS known_hosts (
            host TEXT NOT NULL,
            port INTEGER NOT NULL,
            key_type TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (host, port)
        );

        CREATE TABLE IF NOT EXISTS macros (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            encrypted_sequence BLOB NOT NULL,
            shortcut TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        ",
    )
    .map_err(|e| AppError::Storage(format!("Falha ao criar schema do cofre: {e}")))?;
    audit::ensure_audit_schema(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_vault_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("warden-vault-{name}-{nanos}.db"))
    }

    #[test]
    fn creates_unlocks_locks_and_rejects_wrong_password() {
        let path = temp_vault_path("lifecycle");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());

        assert!(!vault.is_initialized());
        assert!(!vault.is_unlocked());

        let status = vault
            .create_vault(Zeroizing::new("master-secret-123".to_string()))
            .expect("create vault");
        assert!(status.initialized);
        assert!(status.unlocked);
        // Auto-lock MUST be disabled by default
        assert_eq!(status.auto_lock_minutes, None);

        // Encrypt & decrypt field while unlocked
        let blob = vault.encrypt_field(b"ssh-password-42").expect("encrypt");
        assert!(!String::from_utf8_lossy(&blob).contains("ssh-password-42"));
        let plain = vault.decrypt_field(&blob).expect("decrypt");
        assert_eq!(plain.as_slice(), b"ssh-password-42");

        // Lock clears key in memory
        let locked = vault.lock();
        assert!(!locked.unlocked);
        assert!(vault.encrypt_field(b"x").is_err());

        // Wrong password fails
        let bad = vault.unlock(Zeroizing::new("wrong-password".to_string()));
        assert!(matches!(bad, Err(AppError::InvalidMasterPassword)));

        // Correct password restores access and decrypts previously encrypted blob
        let unlocked = vault
            .unlock(Zeroizing::new("master-secret-123".to_string()))
            .expect("unlock");
        assert!(unlocked.unlocked);
        let plain2 = vault.decrypt_field(&blob).expect("decrypt after unlock");
        assert_eq!(plain2.as_slice(), b"ssh-password-42");

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn exports_and_imports_portable_backup_in_another_directory() {
        let src_path = temp_vault_path("export-src");
        let backup_path = temp_vault_path("export-backup");
        let dst_path = temp_vault_path("export-dst");

        let mut src = VaultService::with_config(src_path.clone(), Argon2Config::fast_for_tests());
        src.create_vault(Zeroizing::new("portable-pass".to_string()))
            .expect("create");
        src.set_auto_lock_minutes(Some(15)).expect("set auto lock");
        let secret_blob = src.encrypt_field(b"my-private-key").expect("encrypt");
        src.export_backup(&backup_path).expect("export backup");

        // Verify raw SQLite file does not contain master password
        let raw_bytes = fs::read(&backup_path).expect("read backup");
        assert!(!String::from_utf8_lossy(&raw_bytes).contains("portable-pass"));

        // Import into a brand new location and unlock with the same master password
        let mut dst = VaultService::with_config(dst_path.clone(), Argon2Config::fast_for_tests());
        let imported = dst.import_backup(&backup_path).expect("import backup");
        assert!(imported.initialized);
        assert!(!imported.unlocked);
        assert_eq!(imported.auto_lock_minutes, Some(15));

        dst.unlock(Zeroizing::new("portable-pass".to_string()))
            .expect("unlock imported");
        let recovered = dst.decrypt_field(&secret_blob).expect("decrypt imported");
        assert_eq!(recovered.as_slice(), b"my-private-key");

        let _ = fs::remove_file(&src_path);
        let _ = fs::remove_file(&backup_path);
        let _ = fs::remove_file(&dst_path);
    }

    #[test]
    fn host_key_tofu_trusts_first_use_matches_same_and_blocks_changed_key() {
        let path = temp_vault_path("tofu");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("tofu-pass".to_string()))
            .expect("create vault");

        let first = vault
            .verify_or_trust_host_key("10.0.0.5", 22, "ssh-ed25519", "SHA256:aaa111")
            .expect("first use");
        assert_eq!(first, HostKeyCheck::TrustedFirstUse);

        let second = vault
            .verify_or_trust_host_key("10.0.0.5", 22, "ssh-ed25519", "SHA256:aaa111")
            .expect("second use");
        assert_eq!(second, HostKeyCheck::Matched);

        let mismatch = vault
            .verify_or_trust_host_key("10.0.0.5", 22, "ssh-ed25519", "SHA256:evil999")
            .expect("mismatch");
        assert_eq!(
            mismatch,
            HostKeyCheck::Mismatch {
                expected: "SHA256:aaa111".to_string(),
                actual: "SHA256:evil999".to_string(),
            }
        );

        // Different port on same host is tracked independently
        let diff_port = vault
            .verify_or_trust_host_key("10.0.0.5", 2222, "ssh-ed25519", "SHA256:bbb222")
            .expect("different port");
        assert_eq!(diff_port, HostKeyCheck::TrustedFirstUse);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn decrypt_string_roundtrips_utf8_and_rejects_invalid_bytes() {
        let path = temp_vault_path("decrypt-string");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("utf8-pass-123".to_string()))
            .expect("create vault");

        let valid_blob = vault
            .encrypt_field("secret-token-42".as_bytes())
            .expect("encrypt valid");
        let plain = vault.decrypt_string(&valid_blob).expect("decrypt valid");
        assert_eq!(plain.as_str(), "secret-token-42");

        let invalid_blob = vault
            .encrypt_field(&[0xff, 0xfe, 0xfd])
            .expect("encrypt invalid utf8");
        let err = vault.decrypt_string(&invalid_blob);
        assert!(matches!(err, Err(AppError::Crypto(_))));

        let _ = fs::remove_file(&path);
    }
}

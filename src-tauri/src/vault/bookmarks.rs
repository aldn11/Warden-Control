use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::providers::ProtocolKind;
use crate::vault::VaultService;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBookmark {
    pub id: String,
    pub name: String,
    pub folder: Option<String>,
    pub protocol: ProtocolKind,
    pub host: String,
    pub port: u16,
    pub credential_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkInput {
    pub name: String,
    pub folder: Option<String>,
    pub protocol: ProtocolKind,
    pub host: String,
    pub port: u16,
    pub credential_id: Option<String>,
}

impl VaultService {
    pub fn list_bookmarks(&self) -> AppResult<Vec<SessionBookmark>> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, folder, protocol, host, port, credential_id, created_at, updated_at
                 FROM bookmarks
                 ORDER BY COALESCE(folder, '') COLLATE NOCASE ASC, name COLLATE NOCASE ASC",
            )
            .map_err(|e| AppError::Storage(format!("Falha ao consultar bookmarks: {e}")))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, u16>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .map_err(|e| AppError::Storage(format!("Falha ao ler bookmarks: {e}")))?;

        let mut list = Vec::new();
        for row in rows {
            let (id, name, folder, protocol_str, host, port, credential_id, created_at, updated_at) =
                row.map_err(|e| AppError::Storage(format!("Erro de linha SQLite: {e}")))?;
            list.push(SessionBookmark {
                id,
                name,
                folder,
                protocol: ProtocolKind::from_db(&protocol_str)?,
                host,
                port,
                credential_id,
                created_at,
                updated_at,
            });
        }
        Ok(list)
    }

    pub fn get_bookmark(&self, id: &str) -> AppResult<SessionBookmark> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        let row = conn
            .query_row(
                "SELECT id, name, folder, protocol, host, port, credential_id, created_at, updated_at
                 FROM bookmarks WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, u16>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, String>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::Storage(format!("Falha ao buscar bookmark: {e}")))?;

        let (id, name, folder, protocol_str, host, port, credential_id, created_at, updated_at) =
            row.ok_or_else(|| AppError::NotFound(format!("Bookmark não encontrado: {id}")))?;

        Ok(SessionBookmark {
            id,
            name,
            folder,
            protocol: ProtocolKind::from_db(&protocol_str)?,
            host,
            port,
            credential_id,
            created_at,
            updated_at,
        })
    }

    pub fn create_bookmark(&self, input: BookmarkInput) -> AppResult<SessionBookmark> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        validate_bookmark_input(&input)?;

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let folder = input
            .folder
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty());
        let credential_id = input
            .credential_id
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty());

        let conn = self.open_connection()?;
        conn.execute(
            "INSERT INTO bookmarks (
                id, name, folder, protocol, host, port, credential_id, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                input.name.trim(),
                folder,
                input.protocol.as_str(),
                input.host.trim(),
                input.port,
                credential_id,
                now,
                now,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao salvar bookmark: {e}")))?;

        Ok(SessionBookmark {
            id,
            name: input.name.trim().to_string(),
            folder,
            protocol: input.protocol,
            host: input.host.trim().to_string(),
            port: input.port,
            credential_id,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_bookmark(&self, id: &str, input: BookmarkInput) -> AppResult<SessionBookmark> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        validate_bookmark_input(&input)?;

        let existing = self.get_bookmark(id)?;
        let now = Utc::now().to_rfc3339();
        let folder = input
            .folder
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty());
        let credential_id = input
            .credential_id
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty());

        let conn = self.open_connection()?;
        conn.execute(
            "UPDATE bookmarks
             SET name = ?1, folder = ?2, protocol = ?3, host = ?4, port = ?5,
                 credential_id = ?6, updated_at = ?7
             WHERE id = ?8",
            params![
                input.name.trim(),
                folder,
                input.protocol.as_str(),
                input.host.trim(),
                input.port,
                credential_id,
                now,
                id,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Falha ao atualizar bookmark: {e}")))?;

        Ok(SessionBookmark {
            id: id.to_string(),
            name: input.name.trim().to_string(),
            folder,
            protocol: input.protocol,
            host: input.host.trim().to_string(),
            port: input.port,
            credential_id,
            created_at: existing.created_at,
            updated_at: now,
        })
    }

    pub fn delete_bookmark(&self, id: &str) -> AppResult<()> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        let affected = conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])
            .map_err(|e| AppError::Storage(format!("Falha ao excluir bookmark: {e}")))?;
        if affected == 0 {
            return Err(AppError::NotFound(format!("Bookmark não encontrado: {id}")));
        }
        Ok(())
    }
}

fn validate_bookmark_input(input: &BookmarkInput) -> AppResult<()> {
    if input.name.trim().is_empty() {
        return Err(AppError::Validation(
            "O nome do bookmark é obrigatório".to_string(),
        ));
    }
    let meta = input.protocol.metadata();
    if !meta.available_in_v1 {
        return Err(AppError::Validation(format!(
            "O protocolo {} está planejado para V2+ e indisponível na V1",
            meta.name
        )));
    }
    if meta.requires_host {
        if input.host.trim().is_empty() {
            return Err(AppError::Validation(
                "O host/endereço é obrigatório para este protocolo".to_string(),
            ));
        }
        if input.port == 0 {
            return Err(AppError::Validation(
                "A porta deve estar entre 1 e 65535".to_string(),
            ));
        }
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
    use zeroize::Zeroizing;

    fn unlocked_test_vault(name: &str) -> (VaultService, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("warden-bm-{name}-{nanos}.db"));
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("test-master".to_string()))
            .expect("create vault");
        (vault, path)
    }

    #[test]
    fn crud_bookmarks_and_rejects_v2_protocols() {
        let (vault, path) = unlocked_test_vault("crud");

        let v2_attempt = vault.create_bookmark(BookmarkInput {
            name: "Win Desktop".to_string(),
            folder: None,
            protocol: ProtocolKind::Rdp,
            host: "10.0.0.5".to_string(),
            port: 3389,
            credential_id: None,
        });
        assert!(matches!(v2_attempt, Err(AppError::Validation(_))));

        let created = vault
            .create_bookmark(BookmarkInput {
                name: "Termux Phone".to_string(),
                folder: Some("Mobile".to_string()),
                protocol: ProtocolKind::Ssh,
                host: "192.168.1.42".to_string(),
                port: 8022,
                credential_id: None,
            })
            .expect("create ssh bookmark");
        assert_eq!(created.port, 8022);
        assert_eq!(created.folder.as_deref(), Some("Mobile"));

        let updated = vault
            .update_bookmark(
                &created.id,
                BookmarkInput {
                    name: "Termux Android".to_string(),
                    folder: Some("Mobile".to_string()),
                    protocol: ProtocolKind::Ssh,
                    host: "192.168.1.42".to_string(),
                    port: 8022,
                    credential_id: None,
                },
            )
            .expect("update bookmark");
        assert_eq!(updated.name, "Termux Android");

        let list = vault.list_bookmarks().expect("list bookmarks");
        assert_eq!(list.len(), 1);

        vault.delete_bookmark(&created.id).expect("delete bookmark");
        assert!(vault.list_bookmarks().expect("list empty").is_empty());

        let _ = fs::remove_file(&path);
    }
}

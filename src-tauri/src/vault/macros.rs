use std::fmt;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::vault::VaultService;

const RESERVED_SHORTCUTS: &[&str] = &[
    "Ctrl+Shift+B",
    "Ctrl+Shift+C",
    "Ctrl+Shift+V",
    "Ctrl+Shift+T",
    "Ctrl+1",
    "Ctrl+2",
    "Ctrl+3",
    "Ctrl+,",
];

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroRecord {
    pub id: String,
    pub name: String,
    pub sequence: Zeroizing<String>,
    pub shortcut: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl fmt::Debug for MacroRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MacroRecord")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("sequence", &"[REDACTED]")
            .field("shortcut", &self.shortcut)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroInput {
    pub name: String,
    pub sequence: Zeroizing<String>,
    pub shortcut: Option<String>,
}

impl fmt::Debug for MacroInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MacroInput")
            .field("name", &self.name)
            .field("sequence", &"[REDACTED]")
            .field("shortcut", &self.shortcut)
            .finish()
    }
}

pub fn normalize_and_validate_shortcut(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Shortcut cannot be empty".to_string()));
    }

    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut key_part: Option<String> = None;

    for token in trimmed.split('+').map(str::trim).filter(|t| !t.is_empty()) {
        match token.to_lowercase().as_str() {
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "option" => has_alt = true,
            "shift" => has_shift = true,
            _ => {
                if key_part.is_some() {
                    return Err(AppError::Validation(format!(
                        "Invalid shortcut '{raw}': specify only one main key"
                    )));
                }
                let normalized_key = if token.len() == 1 {
                    token.to_uppercase()
                } else {
                    let mut chars = token.chars();
                    match chars.next() {
                        Some(first) => {
                            format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase())
                        }
                        None => continue,
                    }
                };
                key_part = Some(normalized_key);
            }
        }
    }

    let key = key_part.ok_or_else(|| {
        AppError::Validation(format!("Invalid shortcut '{raw}': missing main key"))
    })?;

    if !((has_ctrl && has_shift) || has_alt) {
        return Err(AppError::Validation(
            "Macro shortcuts must use Ctrl+Shift+<key> or Alt+<key> to avoid terminal/TUI conflicts"
                .to_string(),
        ));
    }

    let mut parts = Vec::new();
    if has_ctrl {
        parts.push("Ctrl".to_string());
    }
    if has_alt {
        parts.push("Alt".to_string());
    }
    if has_shift {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    let normalized = parts.join("+");

    if RESERVED_SHORTCUTS
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(&normalized))
    {
        return Err(AppError::Validation(format!(
            "Shortcut '{normalized}' is reserved by Warden Control"
        )));
    }

    Ok(normalized)
}

fn ensure_macros_table(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS macros (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            encrypted_sequence BLOB NOT NULL,
            shortcut TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )
    .map_err(|e| AppError::Storage(format!("Failed to initialize macros table: {e}")))
}

impl VaultService {
    pub fn list_macros(&self) -> AppResult<Vec<MacroRecord>> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        ensure_macros_table(&conn)?;

        let mut stmt = conn
            .prepare(
                "SELECT id, name, encrypted_sequence, shortcut, created_at, updated_at
                 FROM macros
                 ORDER BY LOWER(name) ASC",
            )
            .map_err(|e| AppError::Storage(format!("Failed to query macros: {e}")))?;

        struct RawMacroRow {
            id: String,
            name: String,
            encrypted_seq: Vec<u8>,
            shortcut: Option<String>,
            created_at: String,
            updated_at: String,
        }

        let raw_rows: Vec<RawMacroRow> = stmt
            .query_map([], |row| {
                Ok(RawMacroRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    encrypted_seq: row.get(2)?,
                    shortcut: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })
            .map_err(|e| AppError::Storage(format!("Failed to iterate macros: {e}")))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Storage(format!("Failed to decode macros: {e}")))?;

        let mut records = Vec::with_capacity(raw_rows.len());
        for row in raw_rows {
            let sequence = self.decrypt_string(&row.encrypted_seq)?;
            records.push(MacroRecord {
                id: row.id,
                name: row.name,
                sequence,
                shortcut: row.shortcut,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }

        Ok(records)
    }

    pub fn create_macro(&self, input: MacroInput) -> AppResult<MacroRecord> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::Validation("Macro name is required".to_string()));
        }
        if input.sequence.is_empty() {
            return Err(AppError::Validation(
                "Macro command sequence cannot be empty".to_string(),
            ));
        }

        let shortcut = match input.shortcut.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(normalize_and_validate_shortcut(s)?),
            _ => None,
        };

        let conn = self.open_connection()?;
        ensure_macros_table(&conn)?;
        if let Some(ref sc) = shortcut {
            check_shortcut_conflict(&conn, sc, None)?;
        }

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let encrypted_seq = self.encrypt_field(input.sequence.as_bytes())?;

        conn.execute(
            "INSERT INTO macros (id, name, encrypted_sequence, shortcut, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, name, encrypted_seq, shortcut, now, now],
        )
        .map_err(|e| AppError::Storage(format!("Failed to save macro: {e}")))?;

        Ok(MacroRecord {
            id,
            name,
            sequence: input.sequence,
            shortcut,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_macro(&self, id: &str, input: MacroInput) -> AppResult<MacroRecord> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::Validation("Macro name is required".to_string()));
        }
        if input.sequence.is_empty() {
            return Err(AppError::Validation(
                "Macro command sequence cannot be empty".to_string(),
            ));
        }

        let shortcut = match input.shortcut.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(normalize_and_validate_shortcut(s)?),
            _ => None,
        };

        let conn = self.open_connection()?;
        ensure_macros_table(&conn)?;

        let created_at: String = conn
            .query_row("SELECT created_at FROM macros WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| AppError::Storage(format!("Failed to look up macro: {e}")))?
            .ok_or_else(|| AppError::NotFound(format!("Macro not found: {id}")))?;

        if let Some(ref sc) = shortcut {
            check_shortcut_conflict(&conn, sc, Some(id))?;
        }

        let updated_at = Utc::now().to_rfc3339();
        let encrypted_seq = self.encrypt_field(input.sequence.as_bytes())?;

        conn.execute(
            "UPDATE macros
             SET name = ?1, encrypted_sequence = ?2, shortcut = ?3, updated_at = ?4
             WHERE id = ?5",
            params![name, encrypted_seq, shortcut, updated_at, id],
        )
        .map_err(|e| AppError::Storage(format!("Failed to update macro: {e}")))?;

        Ok(MacroRecord {
            id: id.to_string(),
            name,
            sequence: input.sequence,
            shortcut,
            created_at,
            updated_at,
        })
    }

    pub fn delete_macro(&self, id: &str) -> AppResult<()> {
        if !self.is_unlocked() {
            return Err(AppError::VaultLocked);
        }
        let conn = self.open_connection()?;
        ensure_macros_table(&conn)?;

        let affected = conn
            .execute("DELETE FROM macros WHERE id = ?1", [id])
            .map_err(|e| AppError::Storage(format!("Failed to delete macro: {e}")))?;
        if affected == 0 {
            return Err(AppError::NotFound(format!("Macro not found: {id}")));
        }
        Ok(())
    }
}

fn check_shortcut_conflict(
    conn: &Connection,
    shortcut: &str,
    exclude_id: Option<&str>,
) -> AppResult<()> {
    let existing: Option<(String, String)> = conn
        .query_row(
            "SELECT id, name FROM macros WHERE LOWER(shortcut) = LOWER(?1)",
            [shortcut],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::Storage(format!("Failed to check shortcut conflict: {e}")))?;

    if let Some((existing_id, existing_name)) = existing {
        if exclude_id != Some(existing_id.as_str()) {
            return Err(AppError::Validation(format!(
                "Shortcut '{shortcut}' is already assigned to macro '{existing_name}'"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::crypto::Argon2Config;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zeroize::Zeroizing;

    fn temp_vault_path(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("warden-macro-{name}-{nanos}.db"))
    }

    #[test]
    fn normalizes_and_validates_macro_shortcuts() {
        assert_eq!(
            normalize_and_validate_shortcut("shift+ctrl+m").expect("valid"),
            "Ctrl+Shift+M"
        );
        assert_eq!(
            normalize_and_validate_shortcut("alt+k").expect("valid"),
            "Alt+K"
        );
        // Reserved app shortcut rejected
        assert!(normalize_and_validate_shortcut("Ctrl+Shift+B").is_err());
        // Single-modifier Ctrl+<key> shortcuts rejected to preserve Bash/nano/TUI bindings
        for unsafe_combo in [
            "Ctrl+A", "Ctrl+C", "Ctrl+E", "Ctrl+K", "Ctrl+U", "Ctrl+X", "Ctrl+Z",
        ] {
            assert!(
                normalize_and_validate_shortcut(unsafe_combo).is_err(),
                "{unsafe_combo} must be rejected"
            );
        }
        // Bare key and Shift-only rejected
        assert!(normalize_and_validate_shortcut("M").is_err());
        assert!(normalize_and_validate_shortcut("Shift+M").is_err());
    }

    #[test]
    fn crud_macros_encrypts_sequences_and_detects_shortcut_conflicts() {
        let path = temp_vault_path("crud");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("macro-master-123".to_string()))
            .expect("create vault");

        let created = vault
            .create_macro(MacroInput {
                name: "Tail Nginx".to_string(),
                sequence: Zeroizing::new("tail -f /var/log/nginx/error.log\n".to_string()),
                shortcut: Some("ctrl+shift+n".to_string()),
            })
            .expect("create macro");
        assert_eq!(created.shortcut.as_deref(), Some("Ctrl+Shift+N"));

        // Verify sequence is encrypted in SQLite (not stored in plaintext)
        let raw_db = std::fs::read(&path).expect("read db bytes");
        assert!(
            !raw_db
                .windows(b"nginx/error.log".len())
                .any(|w| w == b"nginx/error.log"),
            "macro sequence must be encrypted at rest"
        );

        // Duplicate shortcut rejected
        let conflict = vault.create_macro(MacroInput {
            name: "Other Macro".to_string(),
            sequence: Zeroizing::new("uptime\n".to_string()),
            shortcut: Some("Ctrl+Shift+N".to_string()),
        });
        assert!(conflict.is_err());

        // Updating same macro with its own shortcut succeeds
        let updated = vault
            .update_macro(
                &created.id,
                MacroInput {
                    name: "Tail Nginx Access".to_string(),
                    sequence: Zeroizing::new("tail -f /var/log/nginx/access.log\n".to_string()),
                    shortcut: Some("Ctrl+Shift+N".to_string()),
                },
            )
            .expect("update macro");
        assert_eq!(updated.name, "Tail Nginx Access");

        let listed = vault.list_macros().expect("list macros");
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed[0].sequence.as_str(),
            "tail -f /var/log/nginx/access.log\n"
        );

        vault.delete_macro(&created.id).expect("delete macro");
        assert!(vault.list_macros().expect("empty list").is_empty());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn debug_impl_redacts_macro_sequence() {
        let secret = "export API_TOKEN=super-secret-value\n";
        let input = MacroInput {
            name: "Deploy".to_string(),
            sequence: Zeroizing::new(secret.to_string()),
            shortcut: Some("Ctrl+Shift+D".to_string()),
        };
        let record = MacroRecord {
            id: "m-1".to_string(),
            name: "Deploy".to_string(),
            sequence: Zeroizing::new(secret.to_string()),
            shortcut: Some("Ctrl+Shift+D".to_string()),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        };

        let input_debug = format!("{input:?}");
        let record_debug = format!("{record:?}");
        assert!(input_debug.contains("[REDACTED]"));
        assert!(!input_debug.contains("super-secret-value"));
        assert!(record_debug.contains("[REDACTED]"));
        assert!(!record_debug.contains("super-secret-value"));
    }
}

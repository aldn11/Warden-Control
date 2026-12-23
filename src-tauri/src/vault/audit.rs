use std::fs;

use chrono::Utc;
use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::security::CommandClassification;
use crate::vault::VaultService;

pub const AI_AUDIT_RECORDED_EVENT: &str = "ai-audit-recorded";
const DEFAULT_AUDIT_LIMIT: usize = 200;
const MAX_AUDIT_LIMIT: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditClassification {
    SafeRead,
    RequiresApproval,
    ParseError,
}

impl AuditClassification {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SafeRead => "SAFE_READ",
            Self::RequiresApproval => "REQUIRES_APPROVAL",
            Self::ParseError => "PARSE_ERROR",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "SAFE_READ" => Self::SafeRead,
            "REQUIRES_APPROVAL" => Self::RequiresApproval,
            _ => Self::ParseError,
        }
    }
}

impl From<CommandClassification> for AuditClassification {
    fn from(value: CommandClassification) -> Self {
        match value {
            CommandClassification::SafeRead => Self::SafeRead,
            CommandClassification::RequiresApproval => Self::RequiresApproval,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuditDecision {
    AutoAllowed,
    Approved,
    EditedAndApproved,
    Denied,
    PolicyBlocked,
    Cancelled,
    SudoCancelled,
    Error,
}

impl AuditDecision {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AutoAllowed => "AUTO_ALLOWED",
            Self::Approved => "APPROVED",
            Self::EditedAndApproved => "EDITED_AND_APPROVED",
            Self::Denied => "DENIED",
            Self::PolicyBlocked => "POLICY_BLOCKED",
            Self::Cancelled => "CANCELLED",
            Self::SudoCancelled => "SUDO_CANCELLED",
            Self::Error => "ERROR",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "AUTO_ALLOWED" => Self::AutoAllowed,
            "APPROVED" => Self::Approved,
            "EDITED_AND_APPROVED" => Self::EditedAndApproved,
            "DENIED" => Self::Denied,
            "POLICY_BLOCKED" => Self::PolicyBlocked,
            "CANCELLED" => Self::Cancelled,
            "SUDO_CANCELLED" => Self::SudoCancelled,
            _ => Self::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: String,
    pub timestamp: String,
    pub session_id: String,
    pub session_short_id: String,
    pub session_label: String,
    pub host: String,
    pub port: u16,
    pub command: String,
    pub executed_command: Option<String>,
    pub cwd: Option<String>,
    pub classification: AuditClassification,
    pub decision: AuditDecision,
    pub exit_code: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAuditLogEntry {
    pub session_id: String,
    pub session_short_id: String,
    pub session_label: String,
    pub host: String,
    pub port: u16,
    pub command: String,
    pub executed_command: Option<String>,
    pub cwd: Option<String>,
    pub classification: AuditClassification,
    pub decision: AuditDecision,
    pub exit_code: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogFilter {
    pub session_id: Option<String>,
    pub host: Option<String>,
    pub decision: Option<AuditDecision>,
    pub classification: Option<AuditClassification>,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

pub fn ensure_audit_schema(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS ai_audit_log (
            id TEXT PRIMARY KEY,
            timestamp TEXT NOT NULL,
            session_id TEXT NOT NULL,
            session_short_id TEXT NOT NULL,
            session_label TEXT NOT NULL,
            host TEXT NOT NULL,
            port INTEGER NOT NULL,
            command TEXT NOT NULL,
            executed_command TEXT,
            cwd TEXT,
            classification TEXT NOT NULL,
            decision TEXT NOT NULL,
            exit_code INTEGER,
            detail TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_ai_audit_log_timestamp
            ON ai_audit_log (timestamp DESC);

        CREATE INDEX IF NOT EXISTS idx_ai_audit_log_session
            ON ai_audit_log (session_id);
        ",
    )
    .map_err(|e| AppError::Storage(format!("Failed to prepare ai_audit_log table: {e}")))?;
    Ok(())
}

impl VaultService {
    pub fn record_audit_entry(&self, entry: NewAuditLogEntry) -> AppResult<AuditLogEntry> {
        if let Some(parent) = self.db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = self.open_connection()?;
        ensure_audit_schema(&conn)?;

        let id = Uuid::new_v4().to_string();
        let timestamp = Utc::now().to_rfc3339();
        let exit_code_sql: Option<i64> = entry.exit_code.map(i64::from);

        conn.execute(
            "INSERT INTO ai_audit_log (
                id, timestamp, session_id, session_short_id, session_label, host, port,
                command, executed_command, cwd, classification, decision, exit_code, detail
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                id,
                timestamp,
                entry.session_id,
                entry.session_short_id,
                entry.session_label,
                entry.host,
                i64::from(entry.port),
                entry.command,
                entry.executed_command,
                entry.cwd,
                entry.classification.as_str(),
                entry.decision.as_str(),
                exit_code_sql,
                entry.detail,
            ],
        )
        .map_err(|e| AppError::Storage(format!("Failed to insert AI audit log entry: {e}")))?;

        Ok(AuditLogEntry {
            id,
            timestamp,
            session_id: entry.session_id,
            session_short_id: entry.session_short_id,
            session_label: entry.session_label,
            host: entry.host,
            port: entry.port,
            command: entry.command,
            executed_command: entry.executed_command,
            cwd: entry.cwd,
            classification: entry.classification,
            decision: entry.decision,
            exit_code: entry.exit_code,
            detail: entry.detail,
        })
    }

    pub fn list_audit_entries(&self, filter: &AuditLogFilter) -> AppResult<Vec<AuditLogEntry>> {
        self.require_dek()?;
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = self.open_connection()?;
        ensure_audit_schema(&conn)?;

        let mut sql = String::from(
            "SELECT id, timestamp, session_id, session_short_id, session_label, host, port,
                    command, executed_command, cwd, classification, decision, exit_code, detail
             FROM ai_audit_log",
        );
        let mut clauses: Vec<String> = Vec::new();
        let mut bind_values: Vec<SqlValue> = Vec::new();

        if let Some(session_id) = filter
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            bind_values.push(SqlValue::Text(session_id.to_string()));
            let idx = bind_values.len();
            clauses.push(format!(
                "(session_id = ?{idx} OR session_short_id = ?{idx})"
            ));
        }

        if let Some(host) = filter
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            bind_values.push(SqlValue::Text(host.to_string()));
            clauses.push(format!("host = ?{}", bind_values.len()));
        }

        if let Some(decision) = filter.decision {
            bind_values.push(SqlValue::Text(decision.as_str().to_string()));
            clauses.push(format!("decision = ?{}", bind_values.len()));
        }

        if let Some(classification) = filter.classification {
            bind_values.push(SqlValue::Text(classification.as_str().to_string()));
            clauses.push(format!("classification = ?{}", bind_values.len()));
        }

        if let Some(search) = filter
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pattern = format!("%{}%", search.to_lowercase());
            bind_values.push(SqlValue::Text(pattern));
            let idx = bind_values.len();
            clauses.push(format!(
                "(LOWER(command) LIKE ?{idx}
                  OR LOWER(COALESCE(executed_command, '')) LIKE ?{idx}
                  OR LOWER(session_label) LIKE ?{idx}
                  OR LOWER(host) LIKE ?{idx}
                  OR LOWER(COALESCE(detail, '')) LIKE ?{idx})"
            ));
        }

        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }

        let limit = filter
            .limit
            .unwrap_or(DEFAULT_AUDIT_LIMIT)
            .clamp(1, MAX_AUDIT_LIMIT);
        bind_values.push(SqlValue::Integer(limit as i64));
        sql.push_str(&format!(
            " ORDER BY timestamp DESC, rowid DESC LIMIT ?{}",
            bind_values.len()
        ));

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::Storage(format!("Failed to prepare AI audit query: {e}")))?;

        let rows = stmt
            .query_map(params_from_iter(bind_values), |row| {
                let port_i64: i64 = row.get(6)?;
                let classification_raw: String = row.get(10)?;
                let decision_raw: String = row.get(11)?;
                let exit_code_i64: Option<i64> = row.get(12)?;
                Ok(AuditLogEntry {
                    id: row.get(0)?,
                    timestamp: row.get(1)?,
                    session_id: row.get(2)?,
                    session_short_id: row.get(3)?,
                    session_label: row.get(4)?,
                    host: row.get(5)?,
                    port: u16::try_from(port_i64).unwrap_or(0),
                    command: row.get(7)?,
                    executed_command: row.get(8)?,
                    cwd: row.get(9)?,
                    classification: AuditClassification::from_db_str(&classification_raw),
                    decision: AuditDecision::from_db_str(&decision_raw),
                    exit_code: exit_code_i64.and_then(|v| u32::try_from(v).ok()),
                    detail: row.get(13)?,
                })
            })
            .map_err(|e| AppError::Storage(format!("Failed to query AI audit log: {e}")))?;

        let mut entries = Vec::new();
        for row in rows {
            entries.push(
                row.map_err(|e| AppError::Storage(format!("Failed to decode AI audit row: {e}")))?,
            );
        }
        Ok(entries)
    }

    pub fn clear_audit_entries(
        &self,
        session_id: Option<&str>,
        host: Option<&str>,
    ) -> AppResult<usize> {
        self.require_dek()?;
        if !self.db_path.exists() {
            return Ok(0);
        }
        let conn = self.open_connection()?;
        ensure_audit_schema(&conn)?;

        let sid = session_id.map(str::trim).filter(|s| !s.is_empty());
        let host_filter = host.map(str::trim).filter(|s| !s.is_empty());

        let deleted = match (sid, host_filter) {
            (Some(sid), _) => conn
                .execute(
                    "DELETE FROM ai_audit_log WHERE session_id = ?1 OR session_short_id = ?1",
                    params![sid],
                )
                .map_err(|e| {
                    AppError::Storage(format!("Failed to clear session AI audit log: {e}"))
                })?,
            (None, Some(host_val)) => {
                conn.execute(
                    "DELETE FROM ai_audit_log WHERE host = ?1",
                    params![host_val],
                )
                .map_err(|e| AppError::Storage(format!("Failed to clear host AI audit log: {e}")))?
            }
            (None, None) => conn
                .execute("DELETE FROM ai_audit_log", [])
                .map_err(|e| AppError::Storage(format!("Failed to clear AI audit log: {e}")))?,
        };

        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zeroize::Zeroizing;

    use crate::vault::crypto::Argon2Config;

    fn temp_vault_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("warden-audit-{name}-{nanos}.db"))
    }

    #[test]
    fn records_filters_and_clears_audit_entries() {
        let path = temp_vault_path("crud-filter");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("audit-pass-123".to_string()))
            .expect("create vault");

        let e1 = vault
            .record_audit_entry(NewAuditLogEntry {
                session_id: "sess-prod-1".to_string(),
                session_short_id: "prod1".to_string(),
                session_label: "prod-api".to_string(),
                host: "10.0.0.10".to_string(),
                port: 22,
                command: "df -h && free -m".to_string(),
                executed_command: Some("df -h && free -m".to_string()),
                cwd: Some("/var/log".to_string()),
                classification: AuditClassification::SafeRead,
                decision: AuditDecision::AutoAllowed,
                exit_code: Some(0),
                detail: None,
            })
            .expect("record e1");

        let e2 = vault
            .record_audit_entry(NewAuditLogEntry {
                session_id: "sess-prod-1".to_string(),
                session_short_id: "prod1".to_string(),
                session_label: "prod-api".to_string(),
                host: "10.0.0.10".to_string(),
                port: 22,
                command: "sudo systemctl restart nginx".to_string(),
                executed_command: Some("sudo systemctl reload nginx".to_string()),
                cwd: None,
                classification: AuditClassification::RequiresApproval,
                decision: AuditDecision::EditedAndApproved,
                exit_code: Some(0),
                detail: None,
            })
            .expect("record e2");

        let e3 = vault
            .record_audit_entry(NewAuditLogEntry {
                session_id: "sess-staging-2".to_string(),
                session_short_id: "stg2".to_string(),
                session_label: "staging-db".to_string(),
                host: "10.0.0.20".to_string(),
                port: 2222,
                command: "rm -rf /tmp/cache".to_string(),
                executed_command: None,
                cwd: None,
                classification: AuditClassification::RequiresApproval,
                decision: AuditDecision::Denied,
                exit_code: None,
                detail: Some("Too risky".to_string()),
            })
            .expect("record e3");

        // Default list returns newest first
        let all = vault
            .list_audit_entries(&AuditLogFilter::default())
            .expect("list all");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, e3.id);
        assert_eq!(all[1].id, e2.id);
        assert_eq!(all[2].id, e1.id);

        // Filter by session short_id
        let by_session = vault
            .list_audit_entries(&AuditLogFilter {
                session_id: Some("prod1".to_string()),
                ..Default::default()
            })
            .expect("filter by session");
        assert_eq!(by_session.len(), 2);

        // Filter by decision
        let denied = vault
            .list_audit_entries(&AuditLogFilter {
                decision: Some(AuditDecision::Denied),
                ..Default::default()
            })
            .expect("filter by decision");
        assert_eq!(denied.len(), 1);
        assert_eq!(denied[0].id, e3.id);
        assert_eq!(denied[0].detail.as_deref(), Some("Too risky"));

        // Filter by classification
        let safe = vault
            .list_audit_entries(&AuditLogFilter {
                classification: Some(AuditClassification::SafeRead),
                ..Default::default()
            })
            .expect("filter by classification");
        assert_eq!(safe.len(), 1);
        assert_eq!(safe[0].id, e1.id);

        // Search across executed_command (edited command)
        let by_search = vault
            .list_audit_entries(&AuditLogFilter {
                search: Some("reload nginx".to_string()),
                ..Default::default()
            })
            .expect("filter by search");
        assert_eq!(by_search.len(), 1);
        assert_eq!(by_search[0].id, e2.id);

        // Clear only one session
        let removed = vault
            .clear_audit_entries(Some("sess-prod-1"), None)
            .expect("clear prod");
        assert_eq!(removed, 2);
        let remaining = vault
            .list_audit_entries(&AuditLogFilter::default())
            .expect("list remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, e3.id);

        // Clear by host leaves non-matching entries untouched, and deletes matching host
        let removed_other_host = vault
            .clear_audit_entries(None, Some("10.0.0.99"))
            .expect("clear non-matching host");
        assert_eq!(removed_other_host, 0);
        let removed_host = vault
            .clear_audit_entries(None, Some("10.0.0.20"))
            .expect("clear staging host");
        assert_eq!(removed_host, 1);
        assert!(vault
            .list_audit_entries(&AuditLogFilter::default())
            .expect("list empty")
            .is_empty());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn list_and_clear_fail_closed_when_vault_is_locked() {
        let path = temp_vault_path("locked");
        let mut vault = VaultService::with_config(path.clone(), Argon2Config::fast_for_tests());
        vault
            .create_vault(Zeroizing::new("lock-test-123".to_string()))
            .expect("create vault");
        vault.lock();

        assert!(matches!(
            vault.list_audit_entries(&AuditLogFilter::default()),
            Err(AppError::VaultLocked)
        ));
        assert!(matches!(
            vault.clear_audit_entries(None, None),
            Err(AppError::VaultLocked)
        ));

        let _ = fs::remove_file(&path);
    }
}

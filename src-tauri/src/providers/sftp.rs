use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use russh::client;
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::error::{AppError, AppResult};
use crate::providers::ssh::SshClientHandler;

pub const SFTP_CWD_CHANGED_EVENT: &str = "sftp-cwd-changed";
pub const SFTP_TRANSFER_PROGRESS_EVENT: &str = "sftp-transfer-progress";

const TRANSFER_CHUNK_SIZE: usize = 64 * 1024;
pub const MAX_QUICK_EDIT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub permissions: Option<u32>,
    pub permissions_display: String,
    pub modified: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpDirListing {
    pub path: String,
    pub entries: Vec<SftpEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpSessionStatus {
    pub available: bool,
    pub current_path: Option<String>,
    pub home_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SftpTransferDirection {
    Upload,
    Download,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpTransferProgress {
    pub transfer_id: String,
    pub session_id: String,
    pub direction: SftpTransferDirection,
    pub file_name: String,
    pub remote_path: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpCwdPayload {
    pub session_id: String,
    pub path: String,
    pub source: String,
}

pub struct SftpClient {
    session: Arc<SftpSession>,
    home_path: String,
}

impl SftpClient {
    pub(crate) async fn from_ssh_handle(
        handle: &client::Handle<SshClientHandler>,
    ) -> AppResult<Self> {
        let channel = handle
            .channel_open_session()
            .await
            .map_err(|e| AppError::Connection(format!("Failed to open SFTP channel: {e}")))?;

        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|e| AppError::Connection(format!("Failed to start SFTP subsystem: {e}")))?;

        let sftp = SftpSession::new(channel.into_stream())
            .await
            .map_err(|e| AppError::Connection(format!("Failed to initialize SFTP session: {e}")))?;

        let home_path = sftp
            .canonicalize(".")
            .await
            .unwrap_or_else(|_| "/".to_string());

        Ok(Self {
            session: Arc::new(sftp),
            home_path,
        })
    }

    pub fn home_path(&self) -> &str {
        &self.home_path
    }

    pub async fn canonicalize(&self, path: &str) -> AppResult<String> {
        self.session.canonicalize(path).await.map_err(|e| {
            AppError::Connection(format!("Failed to resolve remote path '{path}': {e}"))
        })
    }

    pub async fn is_dir(&self, path: &str) -> AppResult<bool> {
        let meta = self
            .session
            .metadata(path)
            .await
            .map_err(|e| AppError::NotFound(format!("Remote path not found '{path}': {e}")))?;
        Ok(meta.is_dir())
    }

    pub async fn list_dir(&self, path: Option<&str>) -> AppResult<SftpDirListing> {
        let target = match path {
            Some(p) if !p.trim().is_empty() => p.trim(),
            _ => self.home_path.as_str(),
        };

        let resolved = self
            .session
            .canonicalize(target)
            .await
            .unwrap_or_else(|_| target.to_string());

        let read_dir = self.session.read_dir(&resolved).await.map_err(|e| {
            AppError::Connection(format!("Failed to list remote directory '{resolved}': {e}"))
        })?;

        let mut entries = Vec::new();
        for entry in read_dir {
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let meta = entry.metadata();
            let is_dir = meta.is_dir();
            let is_symlink = meta.is_symlink();
            let size = meta.size.unwrap_or(0);
            let permissions = meta.permissions;
            let permissions_display = format_unix_permissions(
                permissions.unwrap_or(if is_dir { 0o755 } else { 0o644 }),
                is_dir,
                is_symlink,
            );
            let modified = meta.mtime;
            let full_path = join_remote_path(&resolved, &name);

            entries.push(SftpEntry {
                name,
                path: full_path,
                is_dir,
                is_symlink,
                size,
                permissions,
                permissions_display,
                modified,
            });
        }

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        Ok(SftpDirListing {
            path: resolved,
            entries,
        })
    }

    pub async fn read_file_text(&self, path: &str, max_bytes: usize) -> AppResult<String> {
        let meta =
            self.session.metadata(path).await.map_err(|e| {
                AppError::NotFound(format!("Failed to stat remote file '{path}': {e}"))
            })?;

        if meta.is_dir() {
            return Err(AppError::Validation(format!(
                "Cannot open directory '{path}' as a text file"
            )));
        }

        if let Some(size) = meta.size {
            if size > max_bytes as u64 {
                return Err(AppError::Validation(format!(
                    "File '{path}' is too large for quick edit ({size} bytes; limit is {max_bytes} bytes)"
                )));
            }
        }

        let bytes = self.session.read(path).await.map_err(|e| {
            AppError::Connection(format!("Failed to read remote file '{path}': {e}"))
        })?;

        if bytes.len() > max_bytes {
            return Err(AppError::Validation(format!(
                "File '{path}' exceeds quick edit size limit ({max_bytes} bytes)"
            )));
        }

        String::from_utf8(bytes).map_err(|_| {
            AppError::Validation(format!(
                "File '{path}' appears to be binary and cannot be opened in the text editor"
            ))
        })
    }

    pub async fn write_file_text(&self, path: &str, content: &str) -> AppResult<()> {
        self.session
            .write(path, content.as_bytes())
            .await
            .map_err(|e| AppError::Connection(format!("Failed to save remote file '{path}': {e}")))
    }

    pub async fn upload_bytes<F>(
        &self,
        remote_path: &str,
        bytes: &[u8],
        cancel_flag: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> AppResult<()>
    where
        F: FnMut(u64, u64),
    {
        let total = bytes.len() as u64;
        let mut remote_file = self
            .session
            .open_with_flags(
                remote_path,
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
            )
            .await
            .map_err(|e| {
                AppError::Connection(format!(
                    "Failed to open remote file '{remote_path}' for upload: {e}"
                ))
            })?;

        let mut transferred: u64 = 0;
        on_progress(0, total);

        for chunk in bytes.chunks(TRANSFER_CHUNK_SIZE) {
            if cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(AppError::Validation("Transfer cancelled".to_string()));
            }
            remote_file.write_all(chunk).await.map_err(|e| {
                AppError::Connection(format!("Upload failed for '{remote_path}': {e}"))
            })?;
            transferred += chunk.len() as u64;
            on_progress(transferred, total);
        }

        remote_file.flush().await.map_err(|e| {
            AppError::Connection(format!(
                "Failed to flush uploaded file '{remote_path}': {e}"
            ))
        })?;
        Ok(())
    }

    pub async fn upload_local_file<F>(
        &self,
        local_path: &Path,
        remote_path: &str,
        cancel_flag: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> AppResult<()>
    where
        F: FnMut(u64, u64),
    {
        let meta = tokio::fs::metadata(local_path).await.map_err(|e| {
            AppError::NotFound(format!(
                "Failed to read local file '{}': {e}",
                local_path.display()
            ))
        })?;
        if meta.is_dir() {
            return Err(AppError::Validation(format!(
                "'{}' is a directory; upload individual files",
                local_path.display()
            )));
        }

        let total = meta.len();
        let mut local_file = tokio::fs::File::open(local_path).await?;
        let mut remote_file = self
            .session
            .open_with_flags(
                remote_path,
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
            )
            .await
            .map_err(|e| {
                AppError::Connection(format!(
                    "Failed to open remote file '{remote_path}' for upload: {e}"
                ))
            })?;

        let mut buf = vec![0u8; TRANSFER_CHUNK_SIZE];
        let mut transferred: u64 = 0;
        on_progress(0, total);

        loop {
            if cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(AppError::Validation("Transfer cancelled".to_string()));
            }
            let n = local_file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            remote_file.write_all(&buf[..n]).await.map_err(|e| {
                AppError::Connection(format!("Upload failed for '{remote_path}': {e}"))
            })?;
            transferred += n as u64;
            on_progress(transferred, total);
        }

        remote_file.flush().await.map_err(|e| {
            AppError::Connection(format!(
                "Failed to flush uploaded file '{remote_path}': {e}"
            ))
        })?;
        Ok(())
    }

    pub async fn download_to_local_file<F>(
        &self,
        remote_path: &str,
        local_path: &Path,
        cancel_flag: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> AppResult<()>
    where
        F: FnMut(u64, u64),
    {
        let meta = self.session.metadata(remote_path).await.map_err(|e| {
            AppError::NotFound(format!("Remote file not found '{remote_path}': {e}"))
        })?;
        let total = meta.size.unwrap_or(0);

        let mut remote_file = self
            .session
            .open_with_flags(remote_path, OpenFlags::READ)
            .await
            .map_err(|e| {
                AppError::Connection(format!(
                    "Failed to open remote file '{remote_path}' for download: {e}"
                ))
            })?;

        if let Some(parent) = local_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut local_file = tokio::fs::File::create(local_path).await?;

        let mut buf = vec![0u8; TRANSFER_CHUNK_SIZE];
        let mut transferred: u64 = 0;
        on_progress(0, total);

        loop {
            if cancel_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                drop(local_file);
                let _ = tokio::fs::remove_file(local_path).await;
                return Err(AppError::Validation("Transfer cancelled".to_string()));
            }
            let n = remote_file.read(&mut buf).await.map_err(|e| {
                AppError::Connection(format!("Download failed for '{remote_path}': {e}"))
            })?;
            if n == 0 {
                break;
            }
            local_file.write_all(&buf[..n]).await?;
            transferred += n as u64;
            on_progress(transferred, total);
        }

        local_file.flush().await?;
        Ok(())
    }

    pub async fn create_dir(&self, path: &str) -> AppResult<()> {
        self.session.create_dir(path).await.map_err(|e| {
            AppError::Connection(format!("Failed to create remote directory '{path}': {e}"))
        })
    }

    pub async fn create_file(&self, path: &str) -> AppResult<()> {
        let mut file = self
            .session
            .open_with_flags(path, OpenFlags::CREATE | OpenFlags::WRITE)
            .await
            .map_err(|e| {
                AppError::Connection(format!("Failed to create remote file '{path}': {e}"))
            })?;
        let _ = file.flush().await;
        Ok(())
    }

    pub async fn rename(&self, old_path: &str, new_path: &str) -> AppResult<()> {
        self.session.rename(old_path, new_path).await.map_err(|e| {
            AppError::Connection(format!(
                "Failed to rename '{old_path}' to '{new_path}': {e}"
            ))
        })
    }

    pub async fn delete(&self, path: &str, is_dir: bool) -> AppResult<()> {
        if !is_dir {
            return self.session.remove_file(path).await.map_err(|e| {
                AppError::Connection(format!("Failed to delete remote file '{path}': {e}"))
            });
        }

        self.remove_dir_recursive(path).await
    }

    async fn remove_dir_recursive(&self, root: &str) -> AppResult<()> {
        let mut stack: Vec<(String, bool)> = vec![(root.to_string(), false)];
        while let Some((current, expanded)) = stack.pop() {
            if expanded {
                self.session.remove_dir(&current).await.map_err(|e| {
                    AppError::Connection(format!(
                        "Failed to remove remote directory '{current}': {e}"
                    ))
                })?;
                continue;
            }
            stack.push((current.clone(), true));
            let listing = self.session.read_dir(&current).await.map_err(|e| {
                AppError::Connection(format!(
                    "Failed to inspect remote directory '{current}': {e}"
                ))
            })?;
            for entry in listing {
                let name = entry.file_name();
                if name == "." || name == ".." {
                    continue;
                }
                let child_path = join_remote_path(&current, &name);
                if entry.metadata().is_dir() && !entry.metadata().is_symlink() {
                    stack.push((child_path, false));
                } else {
                    self.session.remove_file(&child_path).await.map_err(|e| {
                        AppError::Connection(format!(
                            "Failed to delete remote file '{child_path}': {e}"
                        ))
                    })?;
                }
            }
        }
        Ok(())
    }
}

pub fn format_unix_permissions(mode: u32, is_dir: bool, is_symlink: bool) -> String {
    let file_type = if is_symlink {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    };
    let perms = mode & 0o777;
    let flags = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    let mut out = String::with_capacity(10);
    out.push(file_type);
    for (bit, ch) in flags {
        out.push(if perms & bit != 0 { ch } else { '-' });
    }
    out
}

pub fn join_remote_path(base: &str, name: &str) -> String {
    let trimmed_name = name.trim_start_matches('/');
    if base == "/" || base.is_empty() {
        format!("/{trimmed_name}")
    } else {
        format!("{}/{}", base.trim_end_matches('/'), trimmed_name)
    }
}

pub fn parent_remote_path(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        Some(0) => "/".to_string(),
        Some(idx) => trimmed[..idx].to_string(),
        None => "/".to_string(),
    }
}

/// Streaming parser for OSC 7 current working directory notifications:
/// `ESC ] 7 ; file://<host><percent-encoded-path> (BEL | ESC \)`
#[derive(Debug, Default)]
pub struct Osc7Parser {
    state: Osc7State,
    buffer: Vec<u8>,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Osc7State {
    #[default]
    Normal,
    SawEsc,
    SawOscBracket,
    SawOsc7,
    ReadingPayload,
    ReadingPayloadEsc,
}

const MAX_OSC7_PAYLOAD_LEN: usize = 4096;

impl Osc7Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds raw PTY output bytes and returns any parsed directory paths in order.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut detected = Vec::new();

        for &b in bytes {
            match self.state {
                Osc7State::Normal => {
                    if b == 0x1b {
                        self.state = Osc7State::SawEsc;
                    }
                }
                Osc7State::SawEsc => {
                    if b == b']' {
                        self.state = Osc7State::SawOscBracket;
                    } else if b == 0x1b {
                        self.state = Osc7State::SawEsc;
                    } else {
                        self.state = Osc7State::Normal;
                    }
                }
                Osc7State::SawOscBracket => {
                    if b == b'7' {
                        self.state = Osc7State::SawOsc7;
                    } else {
                        self.state = Osc7State::Normal;
                    }
                }
                Osc7State::SawOsc7 => {
                    if b == b';' {
                        self.buffer.clear();
                        self.state = Osc7State::ReadingPayload;
                    } else {
                        self.state = Osc7State::Normal;
                    }
                }
                Osc7State::ReadingPayload => {
                    if b == 0x07 {
                        if let Some(path) = parse_osc7_uri(&self.buffer) {
                            detected.push(path);
                        }
                        self.buffer.clear();
                        self.state = Osc7State::Normal;
                    } else if b == 0x1b {
                        self.state = Osc7State::ReadingPayloadEsc;
                    } else if self.buffer.len() < MAX_OSC7_PAYLOAD_LEN {
                        self.buffer.push(b);
                    } else {
                        self.buffer.clear();
                        self.state = Osc7State::Normal;
                    }
                }
                Osc7State::ReadingPayloadEsc => {
                    if b == b'\\' {
                        if let Some(path) = parse_osc7_uri(&self.buffer) {
                            detected.push(path);
                        }
                        self.buffer.clear();
                        self.state = Osc7State::Normal;
                    } else {
                        self.buffer.clear();
                        self.state = if b == b']' {
                            Osc7State::SawOscBracket
                        } else {
                            Osc7State::Normal
                        };
                    }
                }
            }
        }

        detected
    }
}

fn parse_osc7_uri(raw: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(raw).ok()?.trim();
    let without_scheme = text.strip_prefix("file://")?;
    let slash_idx = without_scheme.find('/')?;
    let encoded_path = &without_scheme[slash_idx..];
    let decoded = percent_decode(encoded_path)?;
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CdTarget {
    Home,
    Previous,
    Absolute(String),
    Relative(String),
}

/// Heuristic line tracker for user-typed `cd` commands when a remote shell does not emit OSC 7.
#[derive(Debug, Default)]
pub struct CdHeuristicTracker {
    line: String,
    in_escape: bool,
}

impl CdHeuristicTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed_input(&mut self, bytes: &[u8]) -> Option<CdTarget> {
        let mut result = None;

        for &b in bytes {
            if self.in_escape {
                if (0x40..=0x7e).contains(&b) {
                    self.in_escape = false;
                }
                continue;
            }

            match b {
                0x1b => {
                    self.in_escape = true;
                }
                b'\r' | b'\n' => {
                    if let Some(target) = parse_cd_command(&self.line) {
                        result = Some(target);
                    }
                    self.line.clear();
                }
                0x03 | 0x15 | 0x04 => {
                    // Ctrl+C, Ctrl+U, Ctrl+D clear the pending command buffer
                    self.line.clear();
                }
                0x7f | 0x08 => {
                    self.line.pop();
                }
                0x20..=0x7e if self.line.len() < 1024 => {
                    self.line.push(b as char);
                }
                _ => {}
            }
        }

        result
    }
}

pub fn parse_cd_command(line: &str) -> Option<CdTarget> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Take the last segment if commands are chained with `&&` or `;`
    let segment = trimmed
        .rsplit([';', '&'])
        .next()
        .map(str::trim)
        .unwrap_or(trimmed);

    if segment == "cd" {
        return Some(CdTarget::Home);
    }

    let rest = segment.strip_prefix("cd ")?.trim();
    if rest.is_empty() {
        return Some(CdTarget::Home);
    }

    // Strip optional flags like `cd -L /path` or `cd -- /path`
    let arg_raw = if let Some(after_dash) = rest.strip_prefix("-- ") {
        after_dash.trim()
    } else if let Some(after_l) = rest
        .strip_prefix("-L ")
        .or_else(|| rest.strip_prefix("-P "))
    {
        after_l.trim()
    } else {
        rest
    };

    let arg = unquote_single_arg(arg_raw)?;
    if arg.is_empty() || arg == "~" {
        return Some(CdTarget::Home);
    }
    if arg == "-" {
        return Some(CdTarget::Previous);
    }
    if let Some(sub) = arg.strip_prefix("~/") {
        return Some(CdTarget::Relative(format!("~/{sub}")));
    }
    if arg.starts_with('/') {
        return Some(CdTarget::Absolute(arg));
    }
    Some(CdTarget::Relative(arg))
}

fn unquote_single_arg(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    // Unquoted: take first whitespace-delimited token (handling escaped spaces `\ `)
    let mut out = String::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else if ch.is_whitespace() {
            break;
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

pub fn resolve_cd_target(
    target: &CdTarget,
    current_path: &str,
    previous_path: Option<&str>,
    home_path: &str,
) -> Option<String> {
    match target {
        CdTarget::Home => Some(home_path.to_string()),
        CdTarget::Previous => previous_path.map(ToString::to_string),
        CdTarget::Absolute(p) => Some(normalize_posix_path(p)),
        CdTarget::Relative(rel) => {
            if let Some(sub) = rel.strip_prefix("~/") {
                Some(normalize_posix_path(&join_remote_path(home_path, sub)))
            } else {
                Some(normalize_posix_path(&join_remote_path(current_path, rel)))
            }
        }
    }
}

pub fn normalize_posix_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc7_parser_extracts_bel_and_st_terminated_paths() {
        let mut parser = Osc7Parser::new();
        let out = parser.feed(b"\x1b]7;file://prod-01/var/log\x07user@prod:~$ ");
        assert_eq!(out, vec!["/var/log"]);

        let out2 = parser.feed(b"hello \x1b]7;file://prod-01/home/dev/my%20projects\x1b\\world");
        assert_eq!(out2, vec!["/home/dev/my projects"]);
    }

    #[test]
    fn osc7_parser_handles_chunked_sequences() {
        let mut parser = Osc7Parser::new();
        assert!(parser.feed(b"prompt \x1b]").is_empty());
        assert!(parser.feed(b"7;file://host").is_empty());
        assert!(parser.feed(b"/etc/nginx").is_empty());
        let detected = parser.feed(b"\x07done");
        assert_eq!(detected, vec!["/etc/nginx"]);
    }

    #[test]
    fn osc7_parser_ignores_non_osc7_sequences() {
        let mut parser = Osc7Parser::new();
        let out = parser.feed(b"\x1b]0;Window Title\x07\x1b[32mgreen\x1b[0m");
        assert!(out.is_empty());
    }

    #[test]
    fn cd_heuristic_parses_absolute_relative_quoted_and_chained_commands() {
        assert_eq!(
            parse_cd_command("cd /var/log"),
            Some(CdTarget::Absolute("/var/log".to_string()))
        );
        assert_eq!(
            parse_cd_command("cd \"/tmp/my logs\""),
            Some(CdTarget::Absolute("/tmp/my logs".to_string()))
        );
        assert_eq!(
            parse_cd_command("cd '../nginx'"),
            Some(CdTarget::Relative("../nginx".to_string()))
        );
        assert_eq!(parse_cd_command("cd"), Some(CdTarget::Home));
        assert_eq!(parse_cd_command("cd -"), Some(CdTarget::Previous));
        assert_eq!(
            parse_cd_command("ls -la && cd /opt/app"),
            Some(CdTarget::Absolute("/opt/app".to_string()))
        );
        assert_eq!(parse_cd_command("echo cd /var/log"), None);
    }

    #[test]
    fn cd_heuristic_tracker_handles_backspace_and_ctrl_c() {
        let mut tracker = CdHeuristicTracker::new();
        assert_eq!(
            tracker.feed_input(b"cd /var/lox\x7fg\r"),
            Some(CdTarget::Absolute("/var/log".to_string()))
        );

        // Ctrl+C cancels partial line
        assert_eq!(tracker.feed_input(b"cd /tmp\x03\r"), None);
    }

    #[test]
    fn resolves_and_normalizes_cd_targets() {
        assert_eq!(
            resolve_cd_target(
                &CdTarget::Relative("../etc".to_string()),
                "/var/log",
                None,
                "/home/user"
            ),
            Some("/var/etc".to_string())
        );
        assert_eq!(
            resolve_cd_target(&CdTarget::Home, "/var/log", None, "/home/user"),
            Some("/home/user".to_string())
        );
        assert_eq!(
            resolve_cd_target(&CdTarget::Previous, "/var/log", Some("/opt"), "/home/user"),
            Some("/opt".to_string())
        );
        assert_eq!(
            resolve_cd_target(
                &CdTarget::Relative("~/docs".to_string()),
                "/var/log",
                None,
                "/home/user"
            ),
            Some("/home/user/docs".to_string())
        );
    }

    #[test]
    fn formats_unix_permissions_and_paths() {
        assert_eq!(format_unix_permissions(0o755, true, false), "drwxr-xr-x");
        assert_eq!(format_unix_permissions(0o644, false, false), "-rw-r--r--");
        assert_eq!(format_unix_permissions(0o777, false, true), "lrwxrwxrwx");

        assert_eq!(join_remote_path("/", "var"), "/var");
        assert_eq!(join_remote_path("/var/log", "syslog"), "/var/log/syslog");
        assert_eq!(parent_remote_path("/var/log/syslog"), "/var/log");
        assert_eq!(parent_remote_path("/var"), "/");
        assert_eq!(parent_remote_path("/"), "/");
    }
}

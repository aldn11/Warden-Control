use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::providers::{ProtocolKind, SessionProvider};

pub type OutputCallback = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
pub type DisconnectCallback = Arc<dyn Fn(String) + Send + Sync>;

pub struct LocalShellProvider {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl LocalShellProvider {
    pub fn spawn(
        cwd: Option<&str>,
        extra_env: &[(String, Zeroizing<String>)],
        cols: u16,
        rows: u16,
        on_output: OutputCallback,
        on_disconnect: DisconnectCallback,
    ) -> AppResult<Self> {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        Self::spawn_command(
            &shell,
            &[],
            cwd,
            extra_env,
            cols,
            rows,
            on_output,
            on_disconnect,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_command(
        program: &str,
        args: &[&str],
        cwd: Option<&str>,
        extra_env: &[(String, Zeroizing<String>)],
        cols: u16,
        rows: u16,
        on_output: OutputCallback,
        on_disconnect: DisconnectCallback,
    ) -> AppResult<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(4),
                cols: cols.max(10),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Connection(format!("Failed to open local PTY: {e}")))?;

        let mut cmd = CommandBuilder::new(program);
        for arg in args {
            cmd.arg(arg);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (key, value) in extra_env {
            cmd.env(key, value.as_str());
        }
        if let Some(dir) = cwd {
            if !dir.trim().is_empty() {
                cmd.cwd(dir);
            }
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::Connection(format!("Falha ao iniciar shell local: {e}")))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| AppError::Connection(format!("Falha ao clonar leitor do PTY: {e}")))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| AppError::Connection(format!("Falha ao obter escritor do PTY: {e}")))?;

        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        on_disconnect("Shell local encerrado".to_string());
                        break;
                    }
                    Ok(n) => {
                        on_output(buf[..n].to_vec());
                    }
                    Err(err) => {
                        on_disconnect(format!("Leitura do PTY encerrada: {err}"));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
        })
    }
}

impl SessionProvider for LocalShellProvider {
    fn protocol(&self) -> ProtocolKind {
        ProtocolKind::Shell
    }

    fn write_input(&self, data: &[u8]) -> AppResult<()> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| AppError::Internal("Lock de escrita do PTY corrompido".to_string()))?;
        writer.write_all(data)?;
        writer.flush()?;
        Ok(())
    }

    fn resize(&self, cols: u16, rows: u16) -> AppResult<()> {
        let master = self
            .master
            .lock()
            .map_err(|_| AppError::Internal("Lock do PTY master corrompido".to_string()))?;
        master
            .resize(PtySize {
                rows: rows.max(4),
                cols: cols.max(10),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Connection(format!("Falha ao redimensionar PTY: {e}")))?;
        Ok(())
    }

    fn close(&self) -> AppResult<()> {
        let mut child = self
            .child
            .lock()
            .map_err(|_| AppError::Internal("Lock do processo filho corrompido".to_string()))?;
        let _ = child.kill();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn spawns_local_pty_streams_output_and_resizes() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let (disc_tx, disc_rx) = mpsc::channel::<String>();

        let provider = LocalShellProvider::spawn_command(
            "/bin/sh",
            &["-c", "printf 'warden_pty_ok\\n'"],
            None,
            &[],
            80,
            24,
            Arc::new(move |bytes| {
                let _ = tx.send(bytes);
            }),
            Arc::new(move |reason| {
                let _ = disc_tx.send(reason);
            }),
        )
        .expect("spawn local pty");

        provider.resize(100, 30).expect("resize pty");

        let mut collected = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(100)) {
                collected.push_str(&String::from_utf8_lossy(&chunk));
                if collected.contains("warden_pty_ok") {
                    break;
                }
            }
        }

        assert!(
            collected.contains("warden_pty_ok"),
            "expected pty output to contain marker, got: {collected:?}"
        );
        let _ = disc_rx.recv_timeout(Duration::from_secs(2));
        provider.close().expect("close pty");
    }
}

pub mod local_shell;
pub mod sftp;
pub mod ssh;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolKind {
    Ssh,
    Sftp,
    Shell,
    Mosh,
    Serial,
    Rdp,
    Vnc,
    Xdmcp,
    File,
    Browser,
}

impl ProtocolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Sftp => "sftp",
            Self::Shell => "shell",
            Self::Mosh => "mosh",
            Self::Serial => "serial",
            Self::Rdp => "rdp",
            Self::Vnc => "vnc",
            Self::Xdmcp => "xdmcp",
            Self::File => "file",
            Self::Browser => "browser",
        }
    }

    pub fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "ssh" => Ok(Self::Ssh),
            "sftp" => Ok(Self::Sftp),
            "shell" => Ok(Self::Shell),
            "mosh" => Ok(Self::Mosh),
            "serial" => Ok(Self::Serial),
            "rdp" => Ok(Self::Rdp),
            "vnc" => Ok(Self::Vnc),
            "xdmcp" => Ok(Self::Xdmcp),
            "file" => Ok(Self::File),
            "browser" => Ok(Self::Browser),
            other => Err(AppError::Validation(format!(
                "Protocolo desconhecido: {other}"
            ))),
        }
    }

    pub fn metadata(self) -> ProtocolMetadata {
        match self {
            Self::Ssh => ProtocolMetadata {
                id: Self::Ssh,
                name: "SSH".to_string(),
                default_port: Some(22),
                requires_host: true,
                available_in_v1: true,
                description: "Terminal remoto seguro via SSH (PTY + canais paralelos)".to_string(),
            },
            Self::Sftp => ProtocolMetadata {
                id: Self::Sftp,
                name: "SFTP".to_string(),
                default_port: Some(22),
                requires_host: true,
                available_in_v1: true,
                description: "Transferência e navegação segura de arquivos remotos".to_string(),
            },
            Self::Shell => ProtocolMetadata {
                id: Self::Shell,
                name: "Shell".to_string(),
                default_port: None,
                requires_host: false,
                available_in_v1: true,
                description: "Terminal local embutido do sistema".to_string(),
            },
            Self::Mosh => ProtocolMetadata {
                id: Self::Mosh,
                name: "Mosh".to_string(),
                default_port: Some(60000),
                requires_host: true,
                available_in_v1: false,
                description: "Mobile Shell resiliente a roaming (V2)".to_string(),
            },
            Self::Serial => ProtocolMetadata {
                id: Self::Serial,
                name: "Serial".to_string(),
                default_port: None,
                requires_host: false,
                available_in_v1: false,
                description: "Console serial UART/USB para equipamentos de rede (V2)".to_string(),
            },
            Self::Rdp => ProtocolMetadata {
                id: Self::Rdp,
                name: "RDP".to_string(),
                default_port: Some(3389),
                requires_host: true,
                available_in_v1: false,
                description: "Remote Desktop Protocol (V2)".to_string(),
            },
            Self::Vnc => ProtocolMetadata {
                id: Self::Vnc,
                name: "VNC".to_string(),
                default_port: Some(5900),
                requires_host: true,
                available_in_v1: false,
                description: "Virtual Network Computing (V2)".to_string(),
            },
            Self::Xdmcp => ProtocolMetadata {
                id: Self::Xdmcp,
                name: "XDMCP".to_string(),
                default_port: Some(177),
                requires_host: true,
                available_in_v1: false,
                description: "X Display Manager Control Protocol (V2)".to_string(),
            },
            Self::File => ProtocolMetadata {
                id: Self::File,
                name: "File".to_string(),
                default_port: None,
                requires_host: false,
                available_in_v1: false,
                description: "Explorador de arquivos local (V2)".to_string(),
            },
            Self::Browser => ProtocolMetadata {
                id: Self::Browser,
                name: "Browser".to_string(),
                default_port: Some(443),
                requires_host: true,
                available_in_v1: false,
                description: "Sessão Web embutida (V2)".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolMetadata {
    pub id: ProtocolKind,
    pub name: String,
    pub default_port: Option<u16>,
    pub requires_host: bool,
    pub available_in_v1: bool,
    pub description: String,
}

pub fn protocol_catalog() -> Vec<ProtocolMetadata> {
    [
        ProtocolKind::Ssh,
        ProtocolKind::Sftp,
        ProtocolKind::Shell,
        ProtocolKind::Mosh,
        ProtocolKind::Serial,
        ProtocolKind::Rdp,
        ProtocolKind::Vnc,
        ProtocolKind::Xdmcp,
        ProtocolKind::File,
        ProtocolKind::Browser,
    ]
    .into_iter()
    .map(ProtocolKind::metadata)
    .collect()
}

/// Interface abstrata no backend Rust que padroniza metadados, entrada/redimensionamento
/// e ciclo de vida para diferentes protocolos de sessão (ADR-003).
pub trait SessionProvider: Send + Sync {
    fn protocol(&self) -> ProtocolKind;

    fn default_port(&self) -> Option<u16> {
        self.protocol().metadata().default_port
    }

    fn write_input(&self, data: &[u8]) -> AppResult<()>;

    fn resize(&self, cols: u16, rows: u16) -> AppResult<()>;

    fn close(&self) -> AppResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_ten_protocols_with_expected_defaults() {
        let catalog = protocol_catalog();
        assert_eq!(catalog.len(), 10);

        let ssh = catalog
            .iter()
            .find(|p| p.id == ProtocolKind::Ssh)
            .expect("ssh");
        assert_eq!(ssh.default_port, Some(22));
        assert!(ssh.available_in_v1);

        let rdp = catalog
            .iter()
            .find(|p| p.id == ProtocolKind::Rdp)
            .expect("rdp");
        assert_eq!(rdp.default_port, Some(3389));
        assert!(!rdp.available_in_v1);

        let vnc = catalog
            .iter()
            .find(|p| p.id == ProtocolKind::Vnc)
            .expect("vnc");
        assert_eq!(vnc.default_port, Some(5900));
        assert!(!vnc.available_in_v1);

        let v1_count = catalog.iter().filter(|p| p.available_in_v1).count();
        assert_eq!(v1_count, 3);
    }
}

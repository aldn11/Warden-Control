use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Erro interno: {0}")]
    Internal(String),

    #[error("Entrada inválida: {0}")]
    Validation(String),

    #[error("Não encontrado: {0}")]
    NotFound(String),

    #[error("Cofre bloqueado")]
    VaultLocked,

    #[error("Senha mestra inválida")]
    InvalidMasterPassword,

    #[error("Erro de criptografia: {0}")]
    Crypto(String),

    #[error("Erro de armazenamento: {0}")]
    Storage(String),

    #[error("Erro de conexão: {0}")]
    Connection(String),

    #[error("Erro de I/O: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Internal(_) => "INTERNAL",
            Self::Validation(_) => "VALIDATION",
            Self::NotFound(_) => "NOT_FOUND",
            Self::VaultLocked => "VAULT_LOCKED",
            Self::InvalidMasterPassword => "INVALID_MASTER_PASSWORD",
            Self::Crypto(_) => "CRYPTO",
            Self::Storage(_) => "STORAGE",
            Self::Connection(_) => "CONNECTION",
            Self::Io(_) => "IO",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        SerializedError {
            code: self.code(),
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_error_with_code_and_message() {
        let err = AppError::Validation("porta fora do intervalo".to_string());
        let json = serde_json::to_value(&err).expect("serialize AppError");
        assert_eq!(json["code"], "VALIDATION");
        assert_eq!(json["message"], "Entrada inválida: porta fora do intervalo");
    }
}

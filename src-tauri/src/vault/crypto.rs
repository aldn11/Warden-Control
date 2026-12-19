use std::fmt;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::rngs::OsRng;
use rand::RngCore;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;
pub const SALT_LEN: usize = 16;

#[derive(Clone)]
pub struct SecretKey(Zeroizing<[u8; KEY_LEN]>);

impl SecretKey {
    pub fn try_from_slice(slice: &[u8]) -> AppResult<Self> {
        if slice.len() != KEY_LEN {
            return Err(AppError::Crypto("Tamanho de DEK inválido".to_string()));
        }
        let mut key = Self(Zeroizing::new([0u8; KEY_LEN]));
        key.0.copy_from_slice(slice);
        Ok(key)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey([REDACTED])")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Config {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Argon2Config {
    pub fn production() -> Self {
        Self {
            m_cost: 65_536, // 64 MiB
            t_cost: 3,
            p_cost: 1,
        }
    }

    #[cfg(test)]
    pub fn fast_for_tests() -> Self {
        Self {
            m_cost: 1_024,
            t_cost: 1,
            p_cost: 1,
        }
    }
}

pub fn generate_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    salt
}

pub fn generate_random_key() -> SecretKey {
    let mut key = SecretKey(Zeroizing::new([0u8; KEY_LEN]));
    OsRng.fill_bytes(&mut *key.0);
    key
}

pub fn derive_kek(
    master_password: &[u8],
    salt: &[u8],
    config: Argon2Config,
) -> AppResult<SecretKey> {
    let params = Params::new(config.m_cost, config.t_cost, config.p_cost, Some(KEY_LEN))
        .map_err(|e| AppError::Crypto(format!("Parâmetros Argon2id inválidos: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = SecretKey(Zeroizing::new([0u8; KEY_LEN]));
    argon2
        .hash_password_into(master_password, salt, &mut *key.0)
        .map_err(|e| AppError::Crypto(format!("Falha na derivação Argon2id: {e}")))?;
    Ok(key)
}

pub fn encrypt_bytes(key: &SecretKey, plaintext: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| AppError::Crypto(format!("Chave AES inválida: {e}")))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| AppError::Crypto("Falha ao criptografar payload".to_string()))?;

    let mut combined = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);
    Ok(combined)
}

pub fn decrypt_bytes(key: &SecretKey, blob: &[u8]) -> AppResult<Zeroizing<Vec<u8>>> {
    if blob.len() <= NONCE_LEN {
        return Err(AppError::Crypto(
            "Payload criptografado inválido ou truncado".to_string(),
        ));
    }
    let (nonce_bytes, ciphertext) = blob.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| AppError::Crypto(format!("Chave AES inválida: {e}")))?;
    let nonce = Nonce::from_slice(nonce_bytes);
    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| AppError::InvalidMasterPassword)?;
    Ok(Zeroizing::new(plaintext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_key_debug_is_redacted() {
        let key = generate_random_key();
        let formatted = format!("{key:?}");
        assert_eq!(formatted, "SecretKey([REDACTED])");
    }

    #[test]
    fn argon2_derivation_is_deterministic_for_same_salt() {
        let salt = generate_salt();
        let cfg = Argon2Config::fast_for_tests();
        let k1 = derive_kek(b"senha-mestra-forte", &salt, cfg).expect("derive k1");
        let k2 = derive_kek(b"senha-mestra-forte", &salt, cfg).expect("derive k2");
        let k3 = derive_kek(b"outra-senha", &salt, cfg).expect("derive k3");

        assert_eq!(k1.as_bytes(), k2.as_bytes());
        assert_ne!(k1.as_bytes(), k3.as_bytes());
    }

    #[test]
    fn aes_gcm_roundtrip_and_tamper_detection() {
        let key = generate_random_key();
        let plaintext = b"segredo-super-sensivel";
        let mut encrypted = encrypt_bytes(&key, plaintext).expect("encrypt");
        assert_ne!(&encrypted[NONCE_LEN..], plaintext);

        let decrypted = decrypt_bytes(&key, &encrypted).expect("decrypt");
        assert_eq!(decrypted.as_slice(), plaintext);

        // Tamper with ciphertext
        if let Some(last) = encrypted.last_mut() {
            *last ^= 0xFF;
        }
        assert!(decrypt_bytes(&key, &encrypted).is_err());

        // Wrong key fails
        let wrong_key = generate_random_key();
        let encrypted2 = encrypt_bytes(&key, plaintext).expect("encrypt2");
        assert!(decrypt_bytes(&wrong_key, &encrypted2).is_err());
    }
}

//! Hashing & verifikasi password dengan Argon2 (argon2id, default params —
//! cukup kuat untuk password user, beda dari API key yang dihash SHA-256 biasa
//! karena API key sudah high-entropy random dan tidak butuh slow-hash).

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

#[derive(Debug, thiserror::Error)]
pub enum PasswordError {
    #[error("gagal hash password: {0}")]
    HashFailed(String),
    #[error("password tidak valid")]
    InvalidPassword,
}

pub fn hash_password(plain: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| PasswordError::HashFailed(e.to_string()))
}

pub fn verify_password(plain: &str, hash: &str) -> Result<(), PasswordError> {
    let parsed_hash =
        PasswordHash::new(hash).map_err(|e| PasswordError::HashFailed(e.to_string()))?;
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed_hash)
        .map_err(|_| PasswordError::InvalidPassword)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_and_verify_roundtrip() {
        let hash = hash_password("rahasia123").unwrap();
        assert!(verify_password("rahasia123", &hash).is_ok());
        assert!(verify_password("salah", &hash).is_err());
    }
}

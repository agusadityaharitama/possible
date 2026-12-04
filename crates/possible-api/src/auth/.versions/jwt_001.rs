//! Generate & verifikasi JWT access/refresh token.
//!
//! Access token: masa hidup singkat (15 menit), dipakai untuk autentikasi tiap request.
//! Refresh token: masa hidup panjang (7 hari), dipakai HANYA untuk dapat access token baru.
//! Dipisah supaya jika access token "leak" (misal lewat log), dampaknya terbatas waktu.

use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const ACCESS_TOKEN_TTL_MINUTES: i64 = 15;
pub const REFRESH_TOKEN_TTL_DAYS: i64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,        // user_id
    pub company_id: Uuid,
    pub outlet_id: Option<Uuid>,
    pub role: String,
    pub token_type: String, // "access" | "refresh"
    pub exp: i64,
    pub iat: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum JwtError {
    #[error("gagal generate token: {0}")]
    EncodeFailed(String),
    #[error("token tidak valid atau sudah expired")]
    InvalidToken,
    #[error("token type salah — diharapkan {expected}, didapat {actual}")]
    WrongTokenType { expected: String, actual: String },
}

pub fn generate_token(
    secret: &str,
    user_id: Uuid,
    company_id: Uuid,
    outlet_id: Option<Uuid>,
    role: &str,
    token_type: &str,
    ttl: Duration,
) -> Result<String, JwtError> {
    let now = Utc::now();
    let claims = Claims {
        sub: user_id,
        company_id,
        outlet_id,
        role: role.to_string(),
        token_type: token_type.to_string(),
        iat: now.timestamp(),
        exp: (now + ttl).timestamp(),
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| JwtError::EncodeFailed(e.to_string()))
}

pub fn generate_access_token(
    secret: &str,
    user_id: Uuid,
    company_id: Uuid,
    outlet_id: Option<Uuid>,
    role: &str,
) -> Result<String, JwtError> {
    generate_token(
        secret,
        user_id,
        company_id,
        outlet_id,
        role,
        "access",
        Duration::minutes(ACCESS_TOKEN_TTL_MINUTES),
    )
}

pub fn generate_refresh_token(
    secret: &str,
    user_id: Uuid,
    company_id: Uuid,
    outlet_id: Option<Uuid>,
    role: &str,
) -> Result<String, JwtError> {
    generate_token(
        secret,
        user_id,
        company_id,
        outlet_id,
        role,
        "refresh",
        Duration::days(REFRESH_TOKEN_TTL_DAYS),
    )
}

pub fn verify_token(secret: &str, token: &str, expected_type: &str) -> Result<Claims, JwtError> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| JwtError::InvalidToken)?;

    if data.claims.token_type != expected_type {
        return Err(JwtError::WrongTokenType {
            expected: expected_type.to_string(),
            actual: data.claims.token_type,
        });
    }

    Ok(data.claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_and_verify_access_token() {
        let secret = "test-secret";
        let user_id = Uuid::new_v4();
        let company_id = Uuid::new_v4();

        let token =
            generate_access_token(secret, user_id, company_id, None, "owner").unwrap();
        let claims = verify_token(secret, &token, "access").unwrap();

        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.company_id, company_id);
        assert_eq!(claims.role, "owner");
    }

    #[test]
    fn test_wrong_token_type_rejected() {
        let secret = "test-secret";
        let token =
            generate_refresh_token(secret, Uuid::new_v4(), Uuid::new_v4(), None, "cashier")
                .unwrap();

        let result = verify_token(secret, &token, "access");
        assert!(matches!(result, Err(JwtError::WrongTokenType { .. })));
    }
}

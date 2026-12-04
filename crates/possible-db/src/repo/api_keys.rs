//! Repository untuk tabel api_keys — lookup saat autentikasi Public API.

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ApiKeyRow {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scopes: Vec<String>,
    pub is_active: bool,
}

/// Lookup API key by hash — HANYA key yang aktif DAN belum expired.
/// `key_hash` harus sudah dalam bentuk hash (SHA-256 hex), BUKAN raw key —
/// caller (middleware api_key_auth) yang melakukan hashing sebelum panggil ini.
pub async fn find_active_api_key_by_hash(
    pool: &PgPool,
    key_hash: &str,
) -> Result<Option<ApiKeyRow>, sqlx::Error> {
    sqlx::query_as::<_, ApiKeyRow>(
        r#"
        SELECT id, company_id, scopes, is_active
        FROM api_keys
        WHERE key_hash = $1
          AND is_active = true
          AND (expires_at IS NULL OR expires_at > now())
        "#,
    )
    .bind(key_hash)
    .fetch_optional(pool)
    .await
}

/// Update last_used_at — dipanggil fire-and-forget (tidak di-await secara
/// blocking di request path) setelah autentikasi berhasil, supaya admin bisa
/// lihat kapan terakhir API key ini dipakai (berguna untuk audit/cleanup
/// key yang sudah tidak terpakai).
pub async fn touch_last_used(pool: &PgPool, api_key_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(r#"UPDATE api_keys SET last_used_at = now() WHERE id = $1"#)
        .bind(api_key_id)
        .execute(pool)
        .await?;
    Ok(())
}

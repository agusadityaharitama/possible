//! Middleware autentikasi Public API — resolve company_id + scopes dari `X-API-Key` header.
//! Berbeda dari `tenant_resolver` (dipakai internal API dengan JWT) karena skema
//! autentikasinya beda sama sekali — API key dicocokkan via hash, bukan verifikasi signature JWT.

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct ApiKeyContext {
    pub company_id: Uuid,
    pub api_key_id: Uuid,
    pub scopes: Vec<String>,
}

impl ApiKeyContext {
    pub fn has_scope(&self, scope: &str) -> bool {
        self.scopes.iter().any(|s| s == scope)
    }
}

fn hash_api_key(raw_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_key.as_bytes());
    hex::encode(hasher.finalize())
}

/// Middleware yang dipasang di semua route `/api/public/v1/*`.
///
/// Alur: ambil X-API-Key header -> hash -> lookup di tabel api_keys (aktif
/// DAN belum expired) -> insert ApiKeyContext ke request extensions ->
/// update last_used_at secara fire-and-forget (tidak blocking response).
pub async fn api_key_auth(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let api_key = headers
        .get("X-API-Key")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let key_hash = hash_api_key(api_key);

    let key_row = possible_db::repo::api_keys::find_active_api_key_by_hash(&state.pool, &key_hash)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let context = ApiKeyContext {
        company_id: key_row.company_id,
        api_key_id: key_row.id,
        scopes: key_row.scopes,
    };

    // Fire-and-forget: update last_used_at tidak boleh memperlambat response
    // request Public API — kegagalan update ini juga tidak boleh menggagalkan
    // request (hanya informasi "kapan terakhir dipakai" untuk audit admin).
    let pool = state.pool.clone();
    let api_key_id = context.api_key_id;
    tokio::spawn(async move {
        if let Err(e) = possible_db::repo::api_keys::touch_last_used(&pool, api_key_id).await {
            tracing::warn!("Gagal update last_used_at untuk api_key {api_key_id}: {e}");
        }
    });

    req.extensions_mut().insert(context);

    Ok(next.run(req).await)
}

/// Helper untuk dipanggil di awal setiap handler Public API —
/// mengembalikan 403 jika ApiKeyContext tidak punya scope yang dibutuhkan.
/// TODO: ganti jadi extractor custom (impl FromRequestParts) agar lebih ergonomis
/// daripada manual check di tiap handler — belum kritis karena jumlah handler
/// Public API masih sedikit, tapi akan lebih rapi kalau bertambah banyak.
pub fn require_scope(ctx: &ApiKeyContext, scope: &str) -> Result<(), StatusCode> {
    if ctx.has_scope(scope) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

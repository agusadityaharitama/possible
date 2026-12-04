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
/// TODO Fase 4:
/// 1. Ambil header X-API-Key, 401 jika tidak ada
/// 2. Hash key, lookup di tabel api_keys WHERE key_hash = ? AND is_active = true
///    AND (expires_at IS NULL OR expires_at > now())
/// 3. 401 jika tidak ketemu/expired
/// 4. Insert ApiKeyContext ke request extensions
/// 5. Update last_used_at (bisa async/fire-and-forget, tidak perlu blocking request)
pub async fn api_key_auth(
    State(_state): State<AppState>,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let api_key = headers
        .get("X-API-Key")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let _key_hash = hash_api_key(api_key);

    // TODO: lookup nyata ke DB. Placeholder sementara agar skeleton compile.
    let placeholder_context = ApiKeyContext {
        company_id: Uuid::nil(),
        api_key_id: Uuid::nil(),
        scopes: vec![],
    };
    req.extensions_mut().insert(placeholder_context);

    Ok(next.run(req).await)
}

/// Helper untuk dipanggil di awal setiap handler Public API —
/// mengembalikan 403 jika ApiKeyContext tidak punya scope yang dibutuhkan.
/// TODO: ganti jadi extractor custom (impl FromRequestParts) agar lebih ergonomis
/// daripada manual check di tiap handler.
pub fn require_scope(ctx: &ApiKeyContext, scope: &str) -> Result<(), StatusCode> {
    if ctx.has_scope(scope) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

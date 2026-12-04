//! Middleware untuk resolve tenant (company_id) dari JWT atau API key,
//! lalu set `app.current_company_id` di session Postgres supaya RLS aktif.
//!
//! TODO Fase 0: implementasi penuh setelah modul auth (JWT) selesai.
//! Kerangka di bawah menunjukkan alur yang akan dipakai.

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

/// Extension yang disisipkan ke request setelah tenant berhasil di-resolve.
#[derive(Debug, Clone, Copy)]
pub struct TenantContext {
    pub company_id: Uuid,
    pub user_id: Uuid,
}

pub async fn resolve_tenant(mut req: Request, next: Next) -> Result<Response, StatusCode> {
    // TODO:
    // 1. Ambil Authorization header (Bearer JWT) ATAU X-API-Key header
    // 2. Verifikasi token/key, extract company_id (+ user_id jika JWT)
    // 3. Insert TenantContext ke request extensions
    // 4. Handler/repo layer akan panggil possible_db::set_tenant_context()
    //    dengan company_id ini sebelum query

    let placeholder_context = TenantContext {
        company_id: Uuid::nil(),
        user_id: Uuid::nil(),
    };
    req.extensions_mut().insert(placeholder_context);

    Ok(next.run(req).await)
}

//! Middleware untuk resolve tenant (company_id) dari JWT access token dan
//! menyisipkannya ke request sebagai `TenantContext`. Isolasi tenant di DB
//! dijaga oleh filter `company_id` eksplisit di setiap query repo (lihat
//! possible_db::repo::tenant), BUKAN oleh RLS.
//! Dipasang di semua route internal `/api/v1/*` KECUALI `/api/v1/auth/*` dan
//! `/api/v1/onboarding/*` (belum punya token saat itu).

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use crate::auth::verify_token;
use crate::state::AppState;

/// Extension yang disisipkan ke request setelah tenant berhasil di-resolve.
#[derive(Debug, Clone)]
pub struct TenantContext {
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub outlet_id: Option<Uuid>,
    pub role: String, // "owner" | "admin" | "supervisor" | "cashier"
}

impl TenantContext {
    /// Role yang boleh mengubah master data (produk, kategori, stock manual).
    /// Cashier hanya boleh baca & bertransaksi, tidak boleh ubah master data —
    /// mencegah kasir nakal menurunkan harga produk sendiri lewat API.
    pub fn can_manage_master_data(&self) -> bool {
        matches!(self.role.as_str(), "owner" | "admin" | "supervisor")
    }
}

pub async fn resolve_tenant(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let auth_header = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let token = auth_header
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let claims = verify_token(&state.jwt_secret, token, "access")
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let context = TenantContext {
        company_id: claims.company_id,
        user_id: claims.sub,
        outlet_id: claims.outlet_id,
        role: claims.role,
    };
    req.extensions_mut().insert(context);

    // Handler WAJIB meneruskan ctx.company_id ke setiap fungsi repo yang
    // menyentuh data tenant. Middleware ini hanya resolve identitas dari
    // token, tidak memegang koneksi DB sendiri.

    Ok(next.run(req).await)
}

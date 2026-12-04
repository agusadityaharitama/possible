mod auth;
mod error;
mod middleware;
mod routes;
mod state;
mod tenant_guard;
mod transaction_service;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::http::{HeaderValue, Method};
use possible_payment::xendit::XenditGateway;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

use state::AppState;

/// Bangun CorsLayer dari whitelist origin di env var `CORS_ALLOWED_ORIGINS`
/// (comma-separated, misal "https://kasir.possible.id,https://admin.possible.id").
///
/// FALLBACK ke permissive() HANYA kalau env var tidak diset SAMA SEKALI DAN
/// environment bukan 'production' — supaya dev lokal tetap mudah tanpa setup,
/// tapi production WAJIB eksplisit set origin (menolak start kalau lupa, lebih
/// aman daripada diam-diam permissive di production).
fn build_cors_layer() -> CorsLayer {
    let is_production = std::env::var("ENVIRONMENT").map(|v| v == "production").unwrap_or(false);
    let origins_raw = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default();

    let origins: Vec<HeaderValue> = origins_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| HeaderValue::from_str(s).ok())
        .collect();

    if origins.is_empty() {
        if is_production {
            panic!(
                "CORS_ALLOWED_ORIGINS wajib diset di production — tidak boleh permissive. \
                 Contoh: CORS_ALLOWED_ORIGINS=https://kasir.possible.id,https://admin.possible.id"
            );
        }
        tracing::warn!("CORS_ALLOWED_ORIGINS tidak diset — fallback ke permissive (HANYA untuk dev lokal)");
        return CorsLayer::permissive();
    }

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([
            axum::http::header::AUTHORIZATION,
            axum::http::header::CONTENT_TYPE,
            axum::http::HeaderName::from_static("x-api-key"),
        ])
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Muat env lokal (dibuat `neon init` / `neon env pull`). Variabel yang sudah
    // diset di environment TIDAK ditimpa, jadi deploy production tetap pakai
    // env dari platform. File tidak ada = diabaikan.
    let _ = dotenvy::from_filename(".env.local");
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // Utamakan koneksi DIRECT (non-pooler): set_tenant_context() memakai
    // set_config(..., false) = level SESSION, yang bocor antar klien kalau
    // lewat pooler mode transaksi (PgBouncer Neon). Kembali ke DATABASE_URL
    // kalau versi unpooled tidak diset.
    let database_url = std::env::var("DATABASE_URL_UNPOOLED")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .unwrap_or_else(|_| "postgres://localhost/possible_db".to_string());

    let pool = possible_db::create_pool(&database_url).await?;

    let xendit_api_key =
        std::env::var("XENDIT_API_KEY").unwrap_or_else(|_| "dev-xendit-key-change-me".to_string());
    let xendit_webhook_token = std::env::var("XENDIT_WEBHOOK_TOKEN")
        .unwrap_or_else(|_| "dev-webhook-token-change-me".to_string());
    // Bank default Virtual Account — HARUS salah satu bank yang sudah diaktifkan
    // untuk akun Xendit production (lihat catatan default_va_bank_code di
    // possible-payment/src/xendit.rs). Default BCA jika env var tidak diset.
    let xendit_va_bank_code = std::env::var("XENDIT_VA_BANK_CODE").unwrap_or_else(|_| "BCA".to_string());
    let payment_gateway = Arc::new(
        XenditGateway::new(xendit_api_key, xendit_webhook_token).with_va_bank_code(xendit_va_bank_code),
    );

    let state = AppState::new(pool, payment_gateway);

    let app = routes::router(state)
        .layer(build_cors_layer())
        .layer(TraceLayer::new_for_http());

    let addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:3000".to_string())
        .parse()?;

    tracing::info!("POSsible API listening on {addr}");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

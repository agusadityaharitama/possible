//! Rate limiting untuk Public API — per API key, bukan per IP (partner bisa
//! di belakang shared gateway/proxy yang membuat IP-based limiting salah sasaran).
//!
//! Implementasi: in-memory token bucket per api_key_id, pakai DashMap (concurrent
//! HashMap) — CUKUP untuk single-instance backend. KETERBATASAN YANG DISADARI:
//! kalau backend di-scale jadi multi-instance di belakang load balancer, setiap
//! instance punya counter sendiri-sendiri (tidak sinkron), sehingga limit efektif
//! jadi (limit x jumlah instance). Untuk multi-instance yang benar, perlu pindah
//! ke Redis (sliding window / token bucket terpusat) — TIDAK diimplementasikan
//! di sini karena menambah dependency infrastruktur (Redis) yang belum perlu
//! untuk skala awal POSsible.
//!
//! Limit yang disepakati:
//! - 100 request/menit per API key (default)
//! - Burst 20 request/detik
//! - Sync batch: maks 500 transaksi per request (dicek di handler, bukan di sini)
//!
//! Response saat limit tercapai: 429 Too Many Requests + header Retry-After.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use dashmap::DashMap;
use uuid::Uuid;

use crate::middleware::ApiKeyContext;
use crate::state::AppState;

pub const DEFAULT_RATE_LIMIT_PER_MINUTE: u32 = 100;
pub const BURST_LIMIT_PER_SECOND: u32 = 20;
pub const MAX_SYNC_BATCH_SIZE: usize = 500;

/// Satu "bucket" token per API key — dua window independen (menit & detik)
/// supaya burst sesaat tidak langsung menghabiskan kuota per-menit.
#[derive(Debug, Clone)]
struct BucketState {
    minute_window_start: Instant,
    minute_count: u32,
    second_window_start: Instant,
    second_count: u32,
}

impl BucketState {
    fn new(now: Instant) -> Self {
        Self {
            minute_window_start: now,
            minute_count: 0,
            second_window_start: now,
            second_count: 0,
        }
    }
}

/// State global rate limiter — dibungkus Arc supaya bisa di-clone ke seluruh
/// request handler tanpa duplikasi data (semua clone menunjuk ke map yang sama).
#[derive(Clone)]
pub struct RateLimiterState {
    buckets: Arc<DashMap<Uuid, BucketState>>,
}

impl RateLimiterState {
    pub fn new() -> Self {
        Self {
            buckets: Arc::new(DashMap::new()),
        }
    }

    /// Cek dan increment counter untuk satu api_key_id. Mengembalikan Err
    /// dengan detik tunggu (untuk header Retry-After) jika limit terlampaui.
    fn check_and_increment(&self, api_key_id: Uuid) -> Result<(), u64> {
        let now = Instant::now();
        let mut entry = self.buckets.entry(api_key_id).or_insert_with(|| BucketState::new(now));

        // Reset window menit jika sudah lewat 60 detik sejak window dimulai.
        if now.duration_since(entry.minute_window_start) >= Duration::from_secs(60) {
            entry.minute_window_start = now;
            entry.minute_count = 0;
        }
        // Reset window detik jika sudah lewat 1 detik.
        if now.duration_since(entry.second_window_start) >= Duration::from_secs(1) {
            entry.second_window_start = now;
            entry.second_count = 0;
        }

        if entry.second_count >= BURST_LIMIT_PER_SECOND {
            let wait = 1u64.saturating_sub(now.duration_since(entry.second_window_start).as_secs());
            return Err(wait.max(1));
        }
        if entry.minute_count >= DEFAULT_RATE_LIMIT_PER_MINUTE {
            let wait = 60u64.saturating_sub(now.duration_since(entry.minute_window_start).as_secs());
            return Err(wait.max(1));
        }

        entry.minute_count += 1;
        entry.second_count += 1;
        Ok(())
    }
}

impl Default for RateLimiterState {
    fn default() -> Self {
        Self::new()
    }
}

/// Middleware — WAJIB dipasang SETELAH api_key_auth (butuh ApiKeyContext sudah
/// ada di request extensions untuk tahu api_key_id mana yang di-rate-limit).
pub async fn rate_limit(
    State(state): State<AppState>,
    Extension(ctx): Extension<ApiKeyContext>,
    req: Request,
    next: Next,
) -> Result<Response, (StatusCode, HeaderMap)> {
    match state.rate_limiter.check_and_increment(ctx.api_key_id) {
        Ok(()) => Ok(next.run(req).await),
        Err(retry_after_secs) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                "Retry-After",
                HeaderValue::from_str(&retry_after_secs.to_string())
                    .unwrap_or(HeaderValue::from_static("60")),
            );
            Err((StatusCode::TOO_MANY_REQUESTS, headers))
        }
    }
}

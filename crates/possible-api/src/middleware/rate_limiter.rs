//! Rate limiting untuk Public API — per API key, bukan per IP (partner bisa
//! di belakang shared gateway/proxy yang membuat IP-based limiting salah sasaran).
//!
//! TODO Fase 4: implementasi nyata pakai `tower-governor` untuk single-instance,
//! atau Redis (sliding window / token bucket) jika backend sudah multi-instance
//! di belakang load balancer — in-memory limiter tidak akan konsisten antar instance.
//!
//! Limit yang disepakati:
//! - 100 request/menit per API key (default)
//! - Burst 20 request/detik
//! - Sync batch: maks 500 transaksi per request (dicek di handler, bukan di sini)
//!
//! Response saat limit tercapai: 429 Too Many Requests + header Retry-After.

pub const DEFAULT_RATE_LIMIT_PER_MINUTE: u32 = 100;
pub const BURST_LIMIT_PER_SECOND: u32 = 20;
pub const MAX_SYNC_BATCH_SIZE: usize = 500;

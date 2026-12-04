//! Antrian sync sisi client — menampung item yang dibuat offline dan menunggu
//! dikirim ke server saat koneksi kembali.
//!
//! TODO Fase 7: implementasi retry dengan exponential backoff, dan status
//! per item (pending / syncing / failed / synced) supaya UI kasir bisa
//! menampilkan indikator "X transaksi belum tersinkron".

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncQueueItem {
    pub client_generated_id: Uuid,
    pub entity_type: String, // "transaction" | "stock_adjustment"
    pub payload_json: String,
    pub created_at: DateTime<Utc>,
    pub attempts: u32,
}

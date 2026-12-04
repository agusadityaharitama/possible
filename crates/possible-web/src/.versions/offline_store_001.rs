//! Layer penyimpanan lokal untuk mode offline-first (IndexedDB via wasm-bindgen,
//! atau crate seperti `rexie`/`idb`).
//!
//! TODO Fase 2/7:
//! 1. Simpan transaksi yang dibuat saat offline ke IndexedDB dengan status "pending_sync"
//! 2. Saat koneksi kembali, baca semua transaksi "pending_sync" dan POST ke
//!    /api/v1/transactions satu per satu (atau batch), pakai client_generated_id
//!    yang sudah dibuat agar idempotent jika retry
//! 3. Simpan juga cache produk & stock terakhir yang di-fetch, supaya kasir
//!    tetap bisa cari produk saat offline

pub struct OfflineStore;

impl OfflineStore {
    // placeholder — implementasi nyata akan pakai wasm-bindgen + IndexedDB API
}

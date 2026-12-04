//! Strategi resolusi konflik saat sync data yang dibuat offline.
//!
//! Untuk TRANSAKSI: tidak ada konflik real karena setiap transaksi punya
//! `client_generated_id` unik (UUID v4 dibuat di client) — insert idempotent,
//! retry aman, tidak ada "merge" yang diperlukan.
//!
//! Untuk STOCK: potensi konflik lebih nyata (dua kasir di outlet berbeda
//! menjual produk yang sama saat koneksi outlet A putus). Strategi:
//! stock_movements adalah event log (append-only, tidak pernah di-edit),
//! stock_levels dihitung ulang dari SUM(stock_movements) — jadi "konflik"
//! otomatis terselesaikan selama semua movement akhirnya tersinkron,
//! TANPA butuh last-write-wins yang bisa kehilangan data.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncConflictStrategy {
    /// Insert idempotent berdasar client_generated_id — dipakai untuk transaksi.
    IdempotentInsert,
    /// Event log append-only, qty final dihitung dari SUM — dipakai untuk stock.
    EventSourcedSum,
}

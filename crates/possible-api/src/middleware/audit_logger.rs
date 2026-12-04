//! Audit logger — BUKAN middleware pasif (rencana awal), tapi helper function
//! `possible_db::repo::audit_logs::record_audit_log_tx()` yang dipanggil
//! EKSPLISIT di titik mutasi sensitif:
//! - `routes/products.rs::update_product` — "price_change" (gagal log = warning,
//!   TIDAK membatalkan perubahan harga yang sah)
//! - `routes/stock.rs::create_adjustment` — "stock_adjustment" (gagal log =
//!   GAGAL TOTAL, void/adjustment tanpa jejak tidak boleh terjadi)
//! - `routes/transactions.rs::void_transaction` — "void_transaction" (gagal
//!   log = GAGAL TOTAL, sama seperti stock_adjustment)
//!
//! Alasan BUKAN middleware generik: audit log butuh tahu "apa yang berubah
//! dari apa ke apa" (old_value/new_value) yang spesifik per operasi — sebuah
//! middleware yang hanya intercept request/response HTTP generik tidak punya
//! akses ke semantik bisnis itu tanpa parsing body request/response secara
//! rawan-error. Memanggil helper secara eksplisit di titik mutasi lebih jelas
//! dan lebih mudah di-maintain.

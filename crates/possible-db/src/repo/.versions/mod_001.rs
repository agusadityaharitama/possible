//! Query layer (repository pattern) — satu modul per domain entity.
//! Semua query WAJIB lewat sini (jangan raw sqlx query di layer API), supaya
//! mudah di-test dan konsisten.

pub mod products;
pub mod transactions;

pub use products::*;
pub use transactions::*;

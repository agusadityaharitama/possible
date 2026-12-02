//! Types yang dipakai bersama antara frontend (Leptos/WASM) dan backend (Axum).
//! Tidak boleh ada dependency ke sqlx/axum di sini — supaya bisa di-compile ke WASM.

pub mod dto;
pub mod enums;

pub use dto::*;
pub use enums::*;

//! Entry point library — dikompilasi untuk DUA target oleh cargo-leptos:
//! - target native dengan feature `ssr` (dipakai oleh src/main.rs sebagai binary server)
//! - target wasm32 dengan feature `hydrate` (fungsi `hydrate()` di bawah jadi
//!   entry point WASM yang di-load browser, menghidupkan interaktivitas
//!   client-side di atas HTML yang sudah di-render server)
//!
//! main.rs TIDAK mendeklarasikan modul sendiri — ia memakai crate ini sebagai
//! library (`use possible_admin::app::App`), supaya app/pages/session hanya
//! dikompilasi SEKALI per target, bukan dobel antara binary dan lib.

pub mod app;
pub mod pages;

#[cfg(feature = "ssr")]
pub mod session;

#[cfg(feature = "hydrate")]
use app::App;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount_to_body(App);
}

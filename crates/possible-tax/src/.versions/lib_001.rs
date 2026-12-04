//! Modul kalkulasi pajak Indonesia — terisolasi dari kode lain supaya mudah
//! diaudit dan diupdate saat regulasi berubah.
//!
//! Dua skema utama yang didukung:
//! - PPN (Pajak Pertambahan Nilai) untuk Pengusaha Kena Pajak (PKP)
//! - PPh Final UMKM 0.5% dari omzet (PP 23/2018) untuk non-PKP
//!
//! CATATAN PENTING: Tarif PPN berubah dari waktu ke waktu (11% per April 2022,
//! rencana naik ke 12% sesuai UU HPP). Selalu verifikasi tarif terkini dari
//! sumber resmi (DJP/peraturan terbaru) sebelum deploy ke production.

pub mod ppn;
pub mod pph;

pub use ppn::*;
pub use pph::*;

use rust_decimal::Decimal;

/// Tarif PPN berlaku saat ini. Diletakkan sebagai konstanta tunggal supaya
/// mudah diubah saat regulasi berubah (idealnya nanti dibuat configurable per company
/// dengan `effective_date`, bukan hardcoded).
pub const PPN_RATE_DEFAULT: &str = "0.11"; // 11%

/// PPh Final UMKM sesuai PP 23/2018.
pub const PPH_FINAL_UMKM_RATE: &str = "0.005"; // 0.5%

pub fn decimal_rate(s: &str) -> Decimal {
    s.parse().expect("rate konstanta harus valid")
}

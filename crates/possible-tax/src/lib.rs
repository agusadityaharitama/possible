//! Modul kalkulasi pajak Indonesia — terisolasi dari kode lain supaya mudah
//! diaudit dan diupdate saat regulasi berubah.
//!
//! Skema yang didukung:
//! - PPN (Pajak Pertambahan Nilai) untuk Pengusaha Kena Pajak (PKP) — tarif efektif 11%
//! - PPh Final UMKM 0.5% dari omzet (PP 23/2018, diubah PP 20/2026 per 22 April 2026)
//! - PPh Badan skema umum berbasis laba, termasuk fasilitas Pasal 31E UU PPh
//!
//! CATATAN PENTING — PPN:
//! Tarif PPN STATUTORI adalah 12% (sejak 2025, UU HPP), TAPI untuk hampir semua barang/jasa
//! non-mewah, Dasar Pengenaan Pajak (DPP) disesuaikan jadi 11/12 dari nilai transaksi,
//! sehingga BEBAN PPN EFEKTIF yang dibayar tetap 11%. Barang mewah tertentu dikenai 12%
//! penuh tanpa penyesuaian DPP. Modul ini memodelkan tarif EFEKTIF 11% sebagai default.
//!
//! CATATAN PENTING — PPh Final UMKM (PP 20/2026, efektif 22 April 2026):
//! - Tarif 0.5% & batas omzet Rp 4,8 M/tahun TIDAK berubah.
//! - Individu (OP) & Perseroan Perorangan: boleh pakai TANPA BATAS WAKTU (batas waktu dihapus).
//! - Koperasi: dibatasi 4 tahun pajak dari tahun registrasi.
//! - PT biasa / CV / firma / BUMDes yang TERDAFTAR SETELAH 22 April 2026: TIDAK BOLEH
//!   pakai skema final 0.5% — wajib skema umum berbasis laba.
//! - PT/CV/firma/BUMDes yang terdaftar SEBELUM 22 April 2026 masih dapat masa transisi
//!   (PT: 3 tahun, CV/firma/BUMDes: 4 tahun dari tahun registrasi, sesuai PP 55/2022).
//!
//! INI BUKAN NASIHAT PAJAK. Selalu verifikasi ke konsultan pajak/KPP untuk kasus
//! spesifik, dan pantau perubahan regulasi karena aturan ini terbukti berubah
//! signifikan di tahun yang sama (PP 23/2018 -> PP 55/2022 -> PP 20/2026).

pub mod eligibility;
pub mod ppn;
pub mod pph;
pub mod pph_general;

pub use eligibility::*;
pub use ppn::*;
pub use pph::*;
pub use pph_general::*;

use rust_decimal::Decimal;

/// Tarif PPN EFEKTIF berlaku saat ini (hasil penyesuaian DPP 11/12 dari tarif statutori 12%).
pub const PPN_RATE_DEFAULT: &str = "0.11";

/// PPh Final UMKM sesuai PP 23/2018 (tarif tidak berubah oleh PP 20/2026).
pub const PPH_FINAL_UMKM_RATE: &str = "0.005";

/// Batas omzet tahunan untuk skema PPh Final UMKM.
pub const UMKM_ANNUAL_REVENUE_THRESHOLD: &str = "4800000000"; // Rp 4.8 Miliar

/// Tanggal berlaku efektif PP 20/2026 — cutoff untuk menentukan apakah badan usaha
/// (PT/CV/firma/BUMDes) masih bisa pakai skema final 0.5% atau wajib skema umum.
pub const PP20_2026_EFFECTIVE_DATE: &str = "2026-04-22";

pub fn decimal_rate(s: &str) -> Decimal {
    s.parse().expect("rate konstanta harus valid")
}

//! Kalkulasi NOMINAL PPh Final untuk UMKM sesuai PP 23/2018 — tarif 0.5% dari omzet bruto.
//!
//! PENTING: Modul ini HANYA menghitung nominal pajak (0.5% x omzet). Modul ini TIDAK
//! menentukan apakah perusahaan BOLEH memakai skema ini — untuk itu panggil
//! `eligibility::check_pph_final_eligibility()` dulu (lihat PP 20/2026 yang mengubah
//! siapa yang eligible dan untuk berapa lama, efektif 22 April 2026).
//!
//! Batas omzet Rp 4.8 Miliar/tahun TIDAK berubah oleh PP 20/2026 — yang berubah adalah
//! bentuk badan usaha mana yang boleh pakai skema ini dan batas waktunya (lihat `eligibility`).

use rust_decimal::Decimal;

use crate::decimal_rate;

#[derive(Debug, Clone, Copy)]
pub struct PphFinalResult {
    pub gross_revenue: Decimal,
    pub pph_amount: Decimal,
}

/// Hitung PPh Final UMKM dari omzet bruto periode tertentu (harian/bulanan).
/// Panggil `check_pph_final_eligibility()` sebelum ini untuk memastikan company
/// memang boleh memakai skema final — fungsi ini tidak melakukan pengecekan itu.
pub fn calculate_pph_final_umkm(gross_revenue: Decimal) -> PphFinalResult {
    let rate = decimal_rate(crate::PPH_FINAL_UMKM_RATE);
    PphFinalResult {
        gross_revenue,
        pph_amount: gross_revenue * rate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_pph_final_umkm() {
        let result = calculate_pph_final_umkm(dec!(10000000)); // omzet 10jt
        assert_eq!(result.pph_amount, dec!(50000)); // 0.5% = 50rb
    }
}

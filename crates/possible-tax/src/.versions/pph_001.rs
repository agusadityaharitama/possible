//! Kalkulasi PPh Final untuk UMKM sesuai PP 23/2018 — tarif 0.5% dari omzet bruto.
//! Berlaku untuk wajib pajak dengan omzet <= Rp 4.8 Miliar/tahun dan sudah terdaftar
//! sesuai ketentuan PP 23/2018 (perlu dicek masa berlaku penggunaan tarif ini, karena
//! ada batas waktu penggunaan: 7 tahun untuk OP, 4 tahun untuk Koperasi/CV/Firma, 3 tahun untuk PT).

use rust_decimal::Decimal;

use crate::decimal_rate;

#[derive(Debug, Clone, Copy)]
pub struct PphFinalResult {
    pub gross_revenue: Decimal,
    pub pph_amount: Decimal,
}

/// Hitung PPh Final UMKM dari omzet bruto periode tertentu (harian/bulanan).
pub fn calculate_pph_final_umkm(gross_revenue: Decimal) -> PphFinalResult {
    let rate = decimal_rate(crate::PPH_FINAL_UMKM_RATE);
    PphFinalResult {
        gross_revenue,
        pph_amount: gross_revenue * rate,
    }
}

/// Batas omzet tahunan agar tetap bisa pakai skema PPh Final UMKM (PP 23/2018).
pub const UMKM_ANNUAL_REVENUE_THRESHOLD: &str = "4800000000"; // Rp 4.8 Miliar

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

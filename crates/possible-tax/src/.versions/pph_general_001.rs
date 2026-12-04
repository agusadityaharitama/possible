//! Kalkulasi PPh Badan skema umum berbasis laba (bukan PPh Final).
//! Dipakai untuk badan usaha yang TIDAK/TIDAK LAGI eligible PPh Final UMKM
//! (lihat `eligibility` module).

use rust_decimal::Decimal;

use crate::decimal_rate;

/// Tarif PPh Badan umum sesuai Pasal 17(1)(b) UU PPh.
pub const CORPORATE_TAX_RATE: &str = "0.22"; // 22%

/// Batas omzet tahunan untuk mendapat fasilitas Pasal 31E (pengurangan tarif 50%
/// untuk porsi penghasilan kena pajak dari omzet <= Rp 4.8 M).
pub const ARTICLE_31E_TURNOVER_CAP: &str = "50000000000"; // Rp 50 Miliar

/// Batas omzet yang mendapat potongan tarif 50% di dalam fasilitas Pasal 31E.
pub const ARTICLE_31E_DISCOUNTED_PORTION_CAP: &str = "4800000000"; // Rp 4.8 Miliar

#[derive(Debug, Clone, Copy)]
pub struct CorporateTaxResult {
    pub gross_revenue: Decimal,
    pub taxable_income: Decimal,
    /// Bagian taxable_income yang dikenai tarif diskon 11% (Pasal 31E), jika berlaku.
    pub discounted_portion: Decimal,
    /// Bagian taxable_income yang dikenai tarif penuh 22%.
    pub full_rate_portion: Decimal,
    pub tax_amount: Decimal,
    pub effective_rate_applied: bool, // true jika fasilitas Pasal 31E diterapkan
}

/// Hitung PPh Badan skema umum, otomatis menerapkan fasilitas Pasal 31E jika
/// omzet tahunan perusahaan <= Rp 50 Miliar.
///
/// `annual_gross_revenue` dipakai untuk cek eligibility fasilitas 31E (bukan basis pajak itu sendiri).
/// `taxable_income` adalah laba kena pajak (fiskal) untuk periode yang dihitung.
pub fn calculate_corporate_tax(
    annual_gross_revenue: Decimal,
    taxable_income: Decimal,
) -> CorporateTaxResult {
    let full_rate = decimal_rate(CORPORATE_TAX_RATE);
    let cap_31e = decimal_rate(ARTICLE_31E_TURNOVER_CAP);
    let discounted_cap = decimal_rate(ARTICLE_31E_DISCOUNTED_PORTION_CAP);

    if annual_gross_revenue > cap_31e {
        // Tidak eligible fasilitas 31E — seluruh taxable_income kena tarif penuh 22%.
        return CorporateTaxResult {
            gross_revenue: annual_gross_revenue,
            taxable_income,
            discounted_portion: Decimal::ZERO,
            full_rate_portion: taxable_income,
            tax_amount: taxable_income * full_rate,
            effective_rate_applied: false,
        };
    }

    // Proporsi taxable_income yang "berasal dari" omzet <= Rp 4.8 M mendapat diskon 50%
    // (tarif efektif 11%). Pendekatan proporsional sederhana:
    // discounted_portion = taxable_income * min(1, discounted_cap / annual_gross_revenue)
    let proportion = if annual_gross_revenue.is_zero() {
        Decimal::ZERO
    } else {
        (discounted_cap / annual_gross_revenue).min(Decimal::ONE)
    };

    let discounted_portion = taxable_income * proportion;
    let full_rate_portion = taxable_income - discounted_portion;

    let discounted_rate = full_rate * Decimal::new(50, 2); // 50% dari 22% = 11%
    let tax_amount = (discounted_portion * discounted_rate) + (full_rate_portion * full_rate);

    CorporateTaxResult {
        gross_revenue: annual_gross_revenue,
        taxable_income,
        discounted_portion,
        full_rate_portion,
        tax_amount,
        effective_rate_applied: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_small_company_full_discount() {
        // Omzet 2M, taxable income 300jt -> seluruhnya dapat diskon (proportion = 1)
        let result = calculate_corporate_tax(dec!(2_000_000_000), dec!(300_000_000));
        assert!(result.effective_rate_applied);
        assert_eq!(result.discounted_portion, dec!(300_000_000));
        assert_eq!(result.tax_amount, dec!(33_000_000)); // 11% * 300jt
    }

    #[test]
    fn test_large_company_no_facility() {
        let result = calculate_corporate_tax(dec!(60_000_000_000), dec!(5_000_000_000));
        assert!(!result.effective_rate_applied);
        assert_eq!(result.tax_amount, dec!(1_100_000_000)); // 22% * 5M
    }
}

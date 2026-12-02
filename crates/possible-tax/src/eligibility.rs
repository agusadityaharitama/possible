//! Logic eligibility skema PPh Final UMKM 0.5% sesuai PP 20/2026 (efektif 22 April 2026).
//!
//! Dipisahkan dari `pph.rs` (kalkulasi) supaya mudah diaudit saat regulasi berubah lagi —
//! modul ini HANYA menjawab pertanyaan "boleh pakai final 0.5% atau tidak", bukan hitung nominal.

use chrono::{Datelike, NaiveDate};
use possible_shared::LegalEntityType;

use crate::PP20_2026_EFFECTIVE_DATE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PphFinalEligibility {
    /// Boleh pakai PPh Final 0.5%, tanpa batas waktu.
    EligibleUnlimited,
    /// Boleh pakai PPh Final 0.5%, tapi terbatas sampai tahun pajak tertentu.
    EligibleUntilYear(i32),
    /// Tidak boleh pakai PPh Final 0.5% — wajib skema umum berbasis laba.
    NotEligible { reason: &'static str },
}

fn pp20_cutoff_date() -> NaiveDate {
    PP20_2026_EFFECTIVE_DATE
        .parse()
        .expect("PP20_2026_EFFECTIVE_DATE harus format tanggal valid")
}

/// Tentukan eligibility PPh Final UMKM berdasarkan bentuk badan usaha dan tanggal registrasi.
///
/// `annual_revenue_exceeds_cap`: true jika omzet tahunan perusahaan sudah > Rp 4.8 M —
/// jika true, selalu NotEligible terlepas dari bentuk badan usaha (cap ini berlaku untuk semua).
pub fn check_pph_final_eligibility(
    legal_entity_type: LegalEntityType,
    registered_at: Option<NaiveDate>,
    annual_revenue_exceeds_cap: bool,
) -> PphFinalEligibility {
    if annual_revenue_exceeds_cap {
        return PphFinalEligibility::NotEligible {
            reason: "Omzet tahunan melebihi batas Rp 4,8 Miliar",
        };
    }

    let cutoff = pp20_cutoff_date();

    match legal_entity_type {
        // Individu & perseroan perorangan: tanpa batas waktu sejak PP 20/2026.
        // (Belum memodelkan pengecualian Pasal 57(2) seperti freelance professional
        // income atau pemilihan skema umum secara sukarela — lihat TODO di bawah.)
        LegalEntityType::Individual | LegalEntityType::PerseroanPerorangan => {
            PphFinalEligibility::EligibleUnlimited
        }

        // Koperasi: selalu dibatasi 4 tahun pajak dari tahun registrasi, terlepas
        // dari tanggal cutoff PP 20/2026.
        LegalEntityType::Koperasi => match registered_at {
            Some(reg) => PphFinalEligibility::EligibleUntilYear(reg.year() + 3), // tahun 1-4
            None => PphFinalEligibility::NotEligible {
                reason: "Tanggal registrasi koperasi belum diset — tidak bisa hitung batas tahun",
            },
        },

        // PT: 3 tahun dari registrasi, HANYA jika terdaftar sebelum cutoff.
        LegalEntityType::Pt => match registered_at {
            Some(reg) if reg < cutoff => PphFinalEligibility::EligibleUntilYear(reg.year() + 2),
            Some(_) => PphFinalEligibility::NotEligible {
                reason: "PT terdaftar setelah 22 April 2026 — tidak eligible PPh Final 0.5%",
            },
            None => PphFinalEligibility::NotEligible {
                reason: "Tanggal registrasi PT belum diset",
            },
        },

        // CV, Firma, BUMDes: 4 tahun dari registrasi, HANYA jika terdaftar sebelum cutoff.
        LegalEntityType::Cv | LegalEntityType::Firma | LegalEntityType::Bumdes => {
            match registered_at {
                Some(reg) if reg < cutoff => {
                    PphFinalEligibility::EligibleUntilYear(reg.year() + 3)
                }
                Some(_) => PphFinalEligibility::NotEligible {
                    reason: "Badan usaha terdaftar setelah 22 April 2026 — tidak eligible PPh Final 0.5%",
                },
                None => PphFinalEligibility::NotEligible {
                    reason: "Tanggal registrasi belum diset",
                },
            }
        }
    }
}

// TODO: Pengecualian lain yang BELUM dimodelkan di sini (Pasal 57(2) PP 55/2022 jo. PP 20/2026):
// - Perseroan perorangan yang didirikan oleh individu berkeahlian khusus setara jasa
//   profesi bebas (dokter, pengacara, konsultan, dll) -> TIDAK eligible meski bentuknya
//   perseroan perorangan.
// - Omzet gabungan individu + semua perseroan perorangan yang didirikannya (dan pasangan
//   jika ada perjanjian pisah harta) melebihi Rp 4.8 M -> TIDAK eligible.
// - Wajib pajak yang secara sukarela memilih skema umum, atau sudah menerima fasilitas
//   pajak lain (misal fasilitas kawasan ekonomi khusus) -> TIDAK eligible.
// Implementasi lengkap butuh input tambahan (profesi, status perkawinan & pisah harta,
// omzet gabungan semua entitas terkait) yang di luar scope skeleton awal ini.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_individual_unlimited() {
        let result = check_pph_final_eligibility(LegalEntityType::Individual, None, false);
        assert_eq!(result, PphFinalEligibility::EligibleUnlimited);
    }

    #[test]
    fn test_pt_registered_before_cutoff() {
        let reg = NaiveDate::from_ymd_opt(2025, 6, 1).unwrap();
        let result = check_pph_final_eligibility(LegalEntityType::Pt, Some(reg), false);
        assert_eq!(result, PphFinalEligibility::EligibleUntilYear(2027));
    }

    #[test]
    fn test_pt_registered_after_cutoff() {
        let reg = NaiveDate::from_ymd_opt(2026, 5, 1).unwrap();
        let result = check_pph_final_eligibility(LegalEntityType::Pt, Some(reg), false);
        assert!(matches!(result, PphFinalEligibility::NotEligible { .. }));
    }

    #[test]
    fn test_revenue_cap_overrides_everything() {
        let result = check_pph_final_eligibility(LegalEntityType::Individual, None, true);
        assert!(matches!(result, PphFinalEligibility::NotEligible { .. }));
    }
}

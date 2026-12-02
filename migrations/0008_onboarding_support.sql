-- Migration 0008: Dukungan alur onboarding perusahaan
--
-- Menambahkan tracking status onboarding dan field pendukung yang dikumpulkan
-- secara bertahap (wizard), bukan satu form besar saat signup.

ALTER TABLE companies
    ADD COLUMN onboarding_status TEXT NOT NULL DEFAULT 'basic_info',
    -- 'basic_info' -> 'tax_profile' -> 'outlet_setup' -> 'completed'
    ADD COLUMN pph_final_eligibility TEXT,
    -- Snapshot hasil check_pph_final_eligibility() saat onboarding:
    -- 'eligible_unlimited' | 'eligible_until_year' | 'not_eligible'
    -- Disimpan sebagai snapshot (bukan dihitung ulang tiap kali) supaya konsisten
    -- dengan apa yang ditampilkan ke user saat mereka setuju di Step 3, dan sebagai
    -- audit trail jika regulasi berubah lagi di kemudian hari.
    ADD COLUMN tax_profile_confirmed_at TIMESTAMPTZ;
    -- Timestamp saat user mengonfirmasi skema pajak yang ditampilkan sistem
    -- (penting sebagai bukti "user sudah diberi tahu skema pajak yang berlaku").

COMMENT ON COLUMN companies.onboarding_status IS
    'Progres wizard onboarding perusahaan baru';
COMMENT ON COLUMN companies.pph_final_eligibility IS
    'Snapshot hasil pengecekan eligibility PPh Final UMKM saat onboarding — lihat possible-tax::eligibility';

-- Outlet pertama & user owner dibuat di alur yang sama (lihat possible-api::routes::onboarding),
-- tidak butuh kolom tambahan di tabel outlets/users untuk ini.

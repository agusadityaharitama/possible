-- Migration 0007: Update companies untuk PP 20/2026 (perubahan skema PPh Final UMKM)
--
-- Latar belakang (per 22 April 2026, PP 20/2026):
-- - Tarif 0.5% & batas omzet Rp 4,8 M/tahun TIDAK berubah.
-- - Batas waktu penggunaan DIHAPUS untuk: individu (OP) dan perseroan perorangan -> permanen.
-- - Koperasi: dibatasi 4 tahun pajak dari tahun registrasi.
-- - PT biasa / CV / firma / BUMDes yang TERDAFTAR SETELAH 22 April 2026: TIDAK BISA
--   pakai skema final 0.5% lagi -> wajib pakai skema umum berbasis laba (PPh Badan 22%,
--   atau 11% efektif untuk porsi omzet <= Rp 4,8 M lewat fasilitas Pasal 31E UU PPh).
-- - PT/CV/firma/BUMDes yang terdaftar SEBELUM 22 April 2026 masih dapat masa transisi
--   sampai sisa periode fasilitas mereka berakhir (PT: 3 tahun, CV/firma/BUMDes: 4 tahun
--   dari tahun pendaftaran, dihitung sesuai PP 55/2022).
--
-- CATATAN: Ini bukan nasihat pajak — selalu verifikasi ke konsultan pajak/KPP untuk
-- kasus spesifik, terutama cara hitung tahun akhir masa transisi.

ALTER TABLE companies
    ADD COLUMN legal_entity_type TEXT NOT NULL DEFAULT 'individual',
    -- 'individual' | 'perseroan_perorangan' | 'pt' | 'cv' | 'firma' | 'koperasi' | 'bumdes'
    ADD COLUMN registered_at DATE,
    -- Tanggal badan usaha terdaftar — dipakai untuk menentukan apakah terkena
    -- transisi PP 20/2026 (terdaftar sebelum/sesudah 22 April 2026) dan menghitung
    -- sisa masa fasilitas final (3 tahun utk PT, 4 tahun utk CV/firma/BUMDes/koperasi).
    ADD COLUMN pph_final_facility_ends_year INT;
    -- Tahun pajak terakhir company ini masih boleh pakai skema final 0.5%.
    -- NULL = tidak terbatas (individu & perseroan perorangan sejak PP 20/2026)
    -- atau belum dihitung. Dihitung manual/batch job saat onboarding perusahaan.

COMMENT ON COLUMN companies.legal_entity_type IS
    'Bentuk badan usaha — menentukan eligibility skema PPh Final UMKM 0.5% sesuai PP 20/2026';
COMMENT ON COLUMN companies.pph_final_facility_ends_year IS
    'Tahun pajak terakhir boleh pakai PPh Final 0.5%. NULL = tanpa batas waktu (individu/perseroan perorangan) atau belum dihitung';

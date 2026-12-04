-- Migration 0011: Dukungan laporan pajak skema umum (PPh Badan) untuk PT
-- yang tidak/tidak lagi eligible PPh Final UMKM (lihat PP 20/2026).

ALTER TABLE tax_periods
    ADD COLUMN gross_profit NUMERIC(14,2),
    -- Laba kotor akuntansi (revenue - cost_price tercatat) untuk periode ini.
    -- NULL untuk company dengan tax_type = 'umkm_final' (tidak relevan).
    ADD COLUMN corporate_tax_amount NUMERIC(14,2),
    -- Estimasi PPh Badan skema umum (22%, atau 11% efektif untuk porsi
    -- omzet <= Rp 4.8M via fasilitas Pasal 31E). NULL untuk company umkm_final.
    ADD COLUMN article_31e_applied BOOLEAN;
    -- Apakah fasilitas Pasal 31E diterapkan untuk periode ini (omzet TAHUNAN
    -- company <= Rp 50 Miliar). NULL jika tidak relevan (bukan skema umum).

COMMENT ON COLUMN tax_periods.gross_profit IS
    'Laba kotor akuntansi — SIMPLIFIKASI dari laba kena pajak fiskal (belum ada koreksi fiskal). Hanya untuk tax_type general_profit_based.';
COMMENT ON COLUMN tax_periods.corporate_tax_amount IS
    'Estimasi PPh Badan skema umum — BUKAN perhitungan SPT resmi, perlu verifikasi konsultan pajak sebelum dilaporkan.';

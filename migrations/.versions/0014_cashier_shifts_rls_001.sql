-- Migration 0014: Tambah company_id + RLS ke cashier_shifts (sebelumnya
-- terlewat dari migration RLS awal — tabel ini dibuat di 0004 tapi company_id
-- & policy-nya tidak pernah ditambahkan).

ALTER TABLE cashier_shifts
    ADD COLUMN company_id UUID REFERENCES companies(id) ON DELETE CASCADE;

-- Backfill company_id dari outlet_id untuk baris yang mungkin sudah ada
-- (seharusnya tidak ada di instalasi baru, tapi jaga-jaga untuk instalasi
-- yang sudah berjalan sebelum migration ini).
UPDATE cashier_shifts cs
SET company_id = o.company_id
FROM outlets o
WHERE cs.outlet_id = o.id AND cs.company_id IS NULL;

ALTER TABLE cashier_shifts ALTER COLUMN company_id SET NOT NULL;

CREATE INDEX idx_cashier_shifts_outlet ON cashier_shifts(outlet_id, status);

ALTER TABLE cashier_shifts ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_cashier_shifts ON cashier_shifts
    USING (company_id = current_setting('app.current_company_id', true)::UUID);

COMMENT ON COLUMN cashier_shifts.cash_difference IS
    'closing_cash - expected_cash. Positif = lebih (kelebihan uang tunai), negatif = kurang (potensi kehilangan/pencurian) — WAJIB ditinjau kalau selisih signifikan.';

-- Migration 0010: Sequence invoice number per outlet
--
-- Pakai tabel counter + UPDATE ... RETURNING (atomic increment) alih-alih
-- SEQUENCE Postgres biasa, karena counter ini per-outlet (SEQUENCE native
-- butuh satu objek per outlet, lebih ribet untuk outlet yang dibuat dinamis).

CREATE TABLE outlet_invoice_counters (
    outlet_id UUID PRIMARY KEY REFERENCES outlets(id) ON DELETE CASCADE,
    -- Reset tiap hari (format umum di retail Indonesia: INV-{outlet_code}-{yyyymmdd}-{counter})
    counter_date DATE NOT NULL,
    last_counter INT NOT NULL DEFAULT 0
);

COMMENT ON TABLE outlet_invoice_counters IS
    'Counter atomic untuk invoice_number per outlet, reset harian. Increment via UPDATE ... RETURNING di dalam transaction yang sama dengan insert transaksi.';

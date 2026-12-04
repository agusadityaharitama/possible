-- Migration 0013: QRIS statis per outlet (upload manual oleh admin)
--
-- Berbeda dari payment_charges (QRIS dinamis via Xendit) — ini gambar QRIS
-- yang sudah tercetak/didapat merchant dari bank/EDC fisik mereka sendiri,
-- diupload sekali dan ditampilkan apa adanya ke pelanggan, TANPA panggilan
-- API ke payment gateway. Konfirmasi pembayaran dilakukan MANUAL oleh kasir.

CREATE TABLE outlet_qris_assets (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    outlet_id UUID NOT NULL REFERENCES outlets(id) ON DELETE CASCADE,
    -- Path relatif di local disk (BUKAN path absolut — supaya tidak terikat
    -- lokasi filesystem server tertentu saat migrasi/restore).
    file_path TEXT NOT NULL,
    original_filename TEXT NOT NULL,
    content_type TEXT NOT NULL, -- 'image/png' | 'image/jpeg'
    uploaded_by UUID REFERENCES users(id),
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Hanya SATU gambar aktif per outlet pada satu waktu — riwayat upload
    -- lama disimpan (is_active = false) untuk audit, bukan dihapus.
    UNIQUE (outlet_id, is_active) DEFERRABLE INITIALLY IMMEDIATE
);

-- Catatan: UNIQUE (outlet_id, is_active) hanya efektif mencegah duplikat
-- kombinasi (outlet_id, true) — tetap bisa ada banyak row (outlet_id, false)
-- untuk riwayat, yang justru diinginkan.

CREATE INDEX idx_outlet_qris_assets_outlet ON outlet_qris_assets(outlet_id) WHERE is_active = true;

ALTER TABLE outlet_qris_assets ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_outlet_qris_assets ON outlet_qris_assets
    USING (company_id = current_setting('app.current_company_id', true)::UUID);

COMMENT ON TABLE outlet_qris_assets IS
    'QRIS statis yang diupload manual oleh admin per outlet — ditampilkan apa adanya, konfirmasi pembayaran manual oleh kasir (bukan via payment gateway webhook).';

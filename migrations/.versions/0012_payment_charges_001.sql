-- Migration 0012: Payment gateway charge tracking (fitur #9)
--
-- Tabel ini melacak REQUEST pembayaran ke gateway (misal QRIS yang di-generate),
-- berbeda dari transaction_payments yang mencatat HASIL FINAL pembayaran.
-- Satu payment_charges bisa TIDAK terhubung ke transaction_id jika belum
-- dikonfirmasi (pending), atau belum dibuat transaksinya (alur QRIS-dulu-
-- baru-transaksi, lihat TODO desain di routes/payments.rs).

CREATE TABLE payment_charges (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    outlet_id UUID NOT NULL REFERENCES outlets(id),
    transaction_id UUID REFERENCES transactions(id), -- nullable, diisi setelah transaksi dibuat
    gateway_provider TEXT NOT NULL DEFAULT 'xendit',
    gateway_charge_id TEXT NOT NULL, -- ID dari sisi gateway (bukan id kita)
    charge_method TEXT NOT NULL, -- 'qris' | 'virtual_account' | 'edc'
    amount NUMERIC(14,2) NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending', -- 'pending' | 'succeeded' | 'failed' | 'expired'
    payment_instruction TEXT, -- QR string atau nomor VA
    raw_webhook_payload JSONB, -- payload terakhir dari webhook, untuk audit/debug
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (gateway_provider, gateway_charge_id)
);

CREATE INDEX idx_payment_charges_company ON payment_charges(company_id);
CREATE INDEX idx_payment_charges_transaction ON payment_charges(transaction_id);
CREATE INDEX idx_payment_charges_status ON payment_charges(status) WHERE status = 'pending';

ALTER TABLE payment_charges ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation_payment_charges ON payment_charges
    USING (company_id = current_setting('app.current_company_id', true)::UUID);

COMMENT ON TABLE payment_charges IS
    'Tracking request pembayaran ke payment gateway eksternal (QRIS/VA/EDC) — berbeda dari transaction_payments yang mencatat hasil final.';

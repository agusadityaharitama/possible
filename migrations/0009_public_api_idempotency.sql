-- Migration 0009: Dukungan Public API lanjutan — idempotency, rate limit tracking

-- Idempotency-Key generik untuk semua POST/PATCH Public API (selain client_generated_id
-- transaksi yang sudah idempotent lewat UNIQUE constraint).
CREATE TABLE idempotency_records (
    idempotency_key UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    request_path TEXT NOT NULL,
    response_status INT NOT NULL,
    response_body JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Housekeeping: record lebih dari 24 jam bisa dihapus oleh job terjadwal.
CREATE INDEX idx_idempotency_created ON idempotency_records(created_at);

ALTER TABLE webhook_events
    ADD COLUMN next_retry_at TIMESTAMPTZ,
    ADD COLUMN last_error TEXT;

COMMENT ON COLUMN webhook_events.next_retry_at IS
    'Waktu retry berikutnya — exponential backoff: 1m, 5m, 30m, 2j, lalu failed';

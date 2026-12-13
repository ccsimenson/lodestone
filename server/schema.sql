-- Ostryx Lodestone Licensing Database Schema
-- Compatible with PostgreSQL 13+

CREATE TABLE IF NOT EXISTS ostryx_licenses (
    id SERIAL PRIMARY KEY,
    paddle_transaction_id VARCHAR(128) NOT NULL,
    paddle_customer_id VARCHAR(128),
    customer_email VARCHAR(255) NOT NULL,
    license_key VARCHAR(64) NOT NULL UNIQUE,
    status VARCHAR(32) NOT NULL DEFAULT 'issued', -- 'issued', 'active', 'revoked'
    hardware_fingerprint VARCHAR(128),            -- Node-locked machine ID (NULL until activation)
    tier VARCHAR(32) NOT NULL DEFAULT 'pro',       -- 'pro', 'studio', etc.
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    activated_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Idempotency and fast lookup indexes
CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_key ON ostryx_licenses(license_key);
CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_txn ON ostryx_licenses(paddle_transaction_id);
CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_hw ON ostryx_licenses(hardware_fingerprint);
CREATE INDEX IF NOT EXISTS idx_ostryx_licenses_email ON ostryx_licenses(customer_email);

-- Audit log table for webhook events and activations
CREATE TABLE IF NOT EXISTS ostryx_license_events (
    id SERIAL PRIMARY KEY,
    event_type VARCHAR(64) NOT NULL,              -- 'paddle_webhook', 'activation_success', 'activation_denied'
    reference_id VARCHAR(128),                    -- transaction_id or license_key
    payload JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);


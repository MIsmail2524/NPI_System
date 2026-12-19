-- Phase 2: sync change log and per-tenant monotonic sequence.

CREATE TABLE tenant_counters (
    tenant_id  uuid PRIMARY KEY REFERENCES tenants (id),
    change_seq bigint NOT NULL DEFAULT 0
);

-- Every accepted change, in order. Clients pull `seq > cursor`.
CREATE TABLE changes (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    seq        bigint NOT NULL CHECK (seq > 0),
    entity     text NOT NULL,
    entity_id  uuid NOT NULL,
    op         text NOT NULL CHECK (op IN ('upsert', 'insert')),
    payload    jsonb NOT NULL,
    device_id  uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, seq)
);

-- Results of pushed mutations, so a replayed push returns "duplicate"
-- instead of applying twice (covers non-ledger mutations too).
CREATE TABLE sync_receipts (
    tenant_id       uuid NOT NULL REFERENCES tenants (id),
    idempotency_key uuid NOT NULL,
    seq             bigint NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, idempotency_key)
);

CREATE TRIGGER changes_append_only
    BEFORE UPDATE OR DELETE ON changes
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER sync_receipts_append_only
    BEFORE UPDATE OR DELETE ON sync_receipts
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls(t) FROM unnest(ARRAY[
    'tenant_counters', 'changes', 'sync_receipts'
]::regclass[]) AS t;

GRANT SELECT, INSERT, UPDATE ON tenant_counters TO retailos_app;
GRANT SELECT, INSERT ON changes, sync_receipts TO retailos_app;

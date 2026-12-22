-- Phase 11: connected customers, the shop website, order dispatch and
-- wholesale prices.

-- Keys a shop's website uses to read products and send orders. Only the
-- SHA-256 of a key is stored; the key itself is shown once.
CREATE TABLE integration_keys (
    id           uuid PRIMARY KEY,
    tenant_id    uuid NOT NULL REFERENCES tenants (id),
    name         text NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    key_hash     bytea NOT NULL UNIQUE,
    hint         text NOT NULL CHECK (length(hint) <= 12),
    created_by   uuid NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at   timestamptz
);

-- Which RetailOS order a website order became (idempotency on the
-- website's own order code).
CREATE TABLE integration_orders (
    tenant_id    uuid NOT NULL,
    external_ref text NOT NULL CHECK (external_ref ~ '^[A-Za-z0-9_-]{1,40}$'),
    order_id     uuid NOT NULL,
    key_id       uuid NOT NULL REFERENCES integration_keys (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, external_ref),
    FOREIGN KEY (tenant_id, order_id) REFERENCES orders (tenant_id, id)
);

SELECT enable_tenant_rls(t) FROM unnest(ARRAY['integration_keys', 'integration_orders']::regclass[]) AS t;
-- integration_access (below) finds a key before the shop is known.
ALTER TABLE integration_keys NO FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE ON integration_keys TO retailos_app;
GRANT SELECT, INSERT ON integration_orders TO retailos_app;

-- Find a live key without knowing the shop first (like customer_access).
CREATE FUNCTION integration_access(p_hash bytea)
    RETURNS TABLE (key_id uuid, tenant_id uuid)
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
DECLARE
    k integration_keys%ROWTYPE;
BEGIN
    SELECT * INTO k FROM integration_keys i
     WHERE i.key_hash = p_hash AND i.revoked_at IS NULL
       AND NOT EXISTS (SELECT 1 FROM tenants t WHERE t.id = i.tenant_id AND t.suspended_at IS NOT NULL);
    IF NOT FOUND THEN
        RETURN;
    END IF;
    UPDATE integration_keys SET last_used_at = now()
     WHERE id = k.id AND (last_used_at IS NULL OR last_used_at < now() - interval '5 minutes');
    PERFORM set_config('app.tenant_id', k.tenant_id::text, true);
    RETURN QUERY SELECT k.id, k.tenant_id;
END
$$;
REVOKE ALL ON FUNCTION integration_access(bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION integration_access(bytea) TO retailos_app;

-- Orders: website channel, dispatch steps and delivery details.
ALTER TABLE orders DROP CONSTRAINT orders_channel_check;
ALTER TABLE orders ADD CONSTRAINT orders_channel_check
    CHECK (channel IN ('agent', 'staff', 'customer', 'website'));
ALTER TABLE orders DROP CONSTRAINT orders_status_check;
ALTER TABLE orders ADD CONSTRAINT orders_status_check
    CHECK (status IN ('open', 'confirmed', 'dispatched', 'delivered', 'fulfilled', 'cancelled'));
ALTER TABLE orders
    ADD COLUMN delivery_address text CHECK (length(delivery_address) <= 300),
    ADD COLUMN status_note      text CHECK (length(status_note) <= 300),
    ADD COLUMN reminded_at      timestamptz;

-- Trade (wholesale) customers see and are offered wholesale prices.
ALTER TABLE customers ADD COLUMN price_tier text NOT NULL DEFAULT 'retail'
    CHECK (price_tier IN ('retail', 'wholesale'));

-- Remind the shop about orders nobody has confirmed after this many hours
-- (0 = never).
ALTER TABLE tenant_settings ADD COLUMN order_reminder_hours integer NOT NULL DEFAULT 2
    CHECK (order_reminder_hours BETWEEN 0 AND 72);

ALTER TABLE notification_recipients DROP CONSTRAINT notification_recipients_event_check;
ALTER TABLE notification_recipients ADD CONSTRAINT notification_recipients_event_check
    CHECK (event IN ('order_placed', 'payment_received', 'day_closed', 'low_stock', 'order_pending'));

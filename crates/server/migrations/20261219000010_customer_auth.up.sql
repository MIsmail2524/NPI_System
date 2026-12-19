-- Phase 6: customer app sign-in with a one-time code sent on WhatsApp.

CREATE TABLE customer_codes (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    customer_id uuid NOT NULL,
    -- SHA-256 of id || code; the code itself is never stored here.
    code_hash   bytea NOT NULL,
    attempts    integer NOT NULL DEFAULT 0,
    expires_at  timestamptz NOT NULL,
    used_at     timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id)
);
CREATE INDEX customer_codes_customer ON customer_codes (customer_id, created_at);

CREATE TABLE customer_sessions (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    customer_id uuid NOT NULL,
    access_hash bytea NOT NULL UNIQUE,
    expires_at  timestamptz NOT NULL,
    revoked_at  timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id)
);

SELECT enable_tenant_rls(t) FROM unnest(ARRAY['customer_codes', 'customer_sessions']::regclass[]) AS t;
ALTER TABLE customer_sessions NO FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE ON customer_codes, customer_sessions TO retailos_app;

-- Resolve shop code + phone to a customer and set the tenant context.
-- Returns nothing when the shop or phone is unknown, or the phone is shared
-- by several customers (the shop must fix that first).
CREATE FUNCTION customer_find(p_code text, p_phone text)
    RETURNS TABLE (tenant_id uuid, customer_id uuid, name text, phone text)
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
DECLARE
    t uuid;
BEGIN
    SELECT id INTO t FROM tenants WHERE code = p_code;
    IF t IS NULL THEN
        RETURN;
    END IF;
    PERFORM set_config('app.tenant_id', t::text, true);
    IF length(regexp_replace(p_phone, '[^0-9]', '', 'g')) < 10 THEN
        RETURN;
    END IF;
    RETURN QUERY
        SELECT c.tenant_id, c.id, c.name, c.phone FROM customers c
         WHERE c.tenant_id = t
           AND right(regexp_replace(c.phone, '[^0-9]', '', 'g'), 10) = right(regexp_replace(p_phone, '[^0-9]', '', 'g'), 10)
           AND (SELECT count(*) FROM customers c2
                 WHERE c2.tenant_id = t
                   AND right(regexp_replace(c2.phone, '[^0-9]', '', 'g'), 10) = right(regexp_replace(p_phone, '[^0-9]', '', 'g'), 10)) = 1;
END
$$;

CREATE FUNCTION customer_access(p_hash bytea)
    RETURNS TABLE (session_id uuid, tenant_id uuid, customer_id uuid)
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
DECLARE
    s customer_sessions%ROWTYPE;
BEGIN
    SELECT * INTO s FROM customer_sessions
     WHERE access_hash = p_hash AND revoked_at IS NULL AND expires_at > now();
    IF NOT FOUND THEN
        RETURN;
    END IF;
    PERFORM set_config('app.tenant_id', s.tenant_id::text, true);
    RETURN QUERY SELECT s.id, s.tenant_id, s.customer_id;
END
$$;

REVOKE ALL ON FUNCTION customer_find(text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_access(bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION customer_find(text, text) TO retailos_app;
GRANT EXECUTE ON FUNCTION customer_access(bytea) TO retailos_app;

-- Phase 8: plans, limits and suspension for selling to other shops.

ALTER TABLE tenants
    ADD COLUMN plan         text NOT NULL DEFAULT 'standard' CHECK (plan IN ('starter', 'standard', 'pro')),
    ADD COLUMN max_devices  integer NOT NULL DEFAULT 5 CHECK (max_devices BETWEEN 1 AND 1000),
    ADD COLUMN max_users    integer NOT NULL DEFAULT 10 CHECK (max_users BETWEEN 1 AND 1000),
    ADD COLUMN suspended_at timestamptz;

-- Staff and customer sessions of a suspended shop stop working at once.
CREATE OR REPLACE FUNCTION auth_access(p_hash bytea)
    RETURNS TABLE (session_id uuid, tenant_id uuid, user_id uuid, role text, device_id uuid)
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
DECLARE
    s sessions%ROWTYPE;
BEGIN
    SELECT * INTO s FROM sessions
     WHERE access_hash = p_hash AND revoked_at IS NULL AND access_expires_at > now();
    IF NOT FOUND OR EXISTS (SELECT 1 FROM tenants t WHERE t.id = s.tenant_id AND t.suspended_at IS NOT NULL) THEN
        RETURN;
    END IF;
    PERFORM set_config('app.tenant_id', s.tenant_id::text, true);
    RETURN QUERY
        SELECT s.id, s.tenant_id, u.id, u.role, d.id
          FROM users u
          JOIN devices d ON d.tenant_id = s.tenant_id AND d.id = s.device_id
         WHERE u.tenant_id = s.tenant_id AND u.id = s.user_id
           AND u.active AND d.revoked_at IS NULL;
END
$$;

CREATE OR REPLACE FUNCTION customer_access(p_hash bytea)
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
    IF NOT FOUND OR EXISTS (SELECT 1 FROM tenants t WHERE t.id = s.tenant_id AND t.suspended_at IS NOT NULL) THEN
        RETURN;
    END IF;
    PERFORM set_config('app.tenant_id', s.tenant_id::text, true);
    RETURN QUERY SELECT s.id, s.tenant_id, s.customer_id;
END
$$;

-- Owners manage staff accounts and devices.
GRANT UPDATE (name, phone, role, password_hash, active) ON users TO retailos_app;

-- Phase 2: login, devices, sessions (opaque tokens, stored as SHA-256 hashes).

-- Short code each shop types at login (phones are unique per shop, not globally).
ALTER TABLE tenants ADD COLUMN code text UNIQUE CHECK (code ~ '^[a-z0-9-]{3,32}$');

ALTER TABLE users
    ADD COLUMN failed_logins integer NOT NULL DEFAULT 0,
    ADD COLUMN locked_until  timestamptz;
CREATE UNIQUE INDEX users_tenant_phone ON users (tenant_id, phone) WHERE phone IS NOT NULL;

CREATE TABLE devices (
    id           uuid PRIMARY KEY,
    tenant_id    uuid NOT NULL REFERENCES tenants (id),
    name         text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    -- Prefix for offline bill numbers, e.g. D01-000123.
    bill_prefix  text NOT NULL CHECK (bill_prefix ~ '^D[0-9]{2,4}$'),
    last_user_id uuid,
    last_seen_at timestamptz,
    revoked_at   timestamptz,
    created_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, bill_prefix),
    FOREIGN KEY (tenant_id, last_user_id) REFERENCES users (tenant_id, id)
);

-- One row per issued (access, refresh) pair. Refreshing rotates: the old row
-- is marked rotated + revoked and a new row joins the same family. Presenting
-- a rotated refresh token again revokes the whole family.
CREATE TABLE sessions (
    id                 uuid PRIMARY KEY,
    tenant_id          uuid NOT NULL REFERENCES tenants (id),
    user_id            uuid NOT NULL,
    device_id          uuid NOT NULL,
    family_id          uuid NOT NULL,
    access_hash        bytea NOT NULL UNIQUE,
    access_expires_at  timestamptz NOT NULL,
    refresh_hash       bytea NOT NULL UNIQUE,
    refresh_expires_at timestamptz NOT NULL,
    rotated_at         timestamptz,
    revoked_at         timestamptz,
    created_at         timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, device_id) REFERENCES devices (tenant_id, id)
);
CREATE INDEX sessions_family ON sessions (family_id);

-- The app role only ever sees its own tenant. These three tables are not
-- FORCE'd so the SECURITY DEFINER lookups below (owned by the migration
-- role) can find the tenant of a shop code or token before a tenant context
-- exists. Business tables stay FORCE'd.
ALTER TABLE tenants NO FORCE ROW LEVEL SECURITY;
SELECT enable_tenant_rls('devices');
SELECT enable_tenant_rls('sessions');
ALTER TABLE devices NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sessions NO FORCE ROW LEVEL SECURITY;

GRANT SELECT, INSERT, UPDATE ON devices, sessions TO retailos_app;
GRANT UPDATE (failed_logins, locked_until) ON users TO retailos_app;

-- Login lookup: resolves the shop, sets the tenant context for the rest of
-- the transaction, and returns the user (if any).
CREATE FUNCTION auth_find_user(p_code text, p_phone text)
    RETURNS TABLE (tenant_id uuid, user_id uuid, name text, role text,
                   password_hash text, active boolean, locked_until timestamptz,
                   failed_logins integer)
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
    RETURN QUERY
        SELECT u.tenant_id, u.id, u.name, u.role, u.password_hash, u.active,
               u.locked_until, u.failed_logins
          FROM users u
         WHERE u.tenant_id = t AND u.phone = p_phone;
END
$$;

-- Request authentication by access-token hash. Returns nothing unless the
-- session, device and user are all valid; sets the tenant context.
CREATE FUNCTION auth_access(p_hash bytea)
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
    IF NOT FOUND THEN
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

-- Refresh lookup: returns the session row for a refresh-token hash, valid or
-- not, so the caller can detect reuse. Sets the tenant context.
CREATE FUNCTION auth_refresh_lookup(p_hash bytea)
    RETURNS TABLE (session_id uuid, tenant_id uuid, user_id uuid, device_id uuid,
                   family_id uuid, rotated_at timestamptz, revoked_at timestamptz,
                   refresh_expires_at timestamptz)
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
DECLARE
    s sessions%ROWTYPE;
BEGIN
    SELECT * INTO s FROM sessions WHERE refresh_hash = p_hash;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    PERFORM set_config('app.tenant_id', s.tenant_id::text, true);
    RETURN QUERY SELECT s.id, s.tenant_id, s.user_id, s.device_id, s.family_id,
                        s.rotated_at, s.revoked_at, s.refresh_expires_at;
END
$$;

REVOKE ALL ON FUNCTION auth_find_user(text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION auth_access(bytea) FROM PUBLIC;
REVOKE ALL ON FUNCTION auth_refresh_lookup(bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION auth_find_user(text, text) TO retailos_app;
GRANT EXECUTE ON FUNCTION auth_access(bytea) TO retailos_app;
GRANT EXECUTE ON FUNCTION auth_refresh_lookup(bytea) TO retailos_app;

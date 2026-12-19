-- Foundations: application role, tenant context helper, tenants table.
--
-- The API connects as `retailos_app`, which is NOT the table owner, so row-level
-- security always applies to it. Each transaction sets the tenant with
--   SELECT set_config('app.tenant_id', '<uuid>', true);
-- When the setting is missing, app_current_tenant() is NULL and every
-- tenant-scoped policy matches no rows (fail closed).

-- Roles are cluster-wide and parallel test databases may race to create it.
DO $$
BEGIN
    CREATE ROLE retailos_app NOLOGIN NOSUPERUSER NOBYPASSRLS;
EXCEPTION
    WHEN duplicate_object OR unique_violation THEN NULL;
END
$$;

CREATE OR REPLACE FUNCTION app_current_tenant() RETURNS uuid
    LANGUAGE sql STABLE
AS $$
    SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid
$$;

CREATE TABLE tenants (
    id          uuid PRIMARY KEY,
    name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    timezone    text NOT NULL DEFAULT 'Asia/Karachi',
    created_at  timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE tenants ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenants FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON tenants
    USING (id = app_current_tenant())
    WITH CHECK (id = app_current_tenant());

GRANT USAGE ON SCHEMA public TO retailos_app;
GRANT SELECT, UPDATE ON tenants TO retailos_app;
GRANT EXECUTE ON FUNCTION app_current_tenant() TO retailos_app;

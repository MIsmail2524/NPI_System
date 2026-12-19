DROP TABLE IF EXISTS tenants;
DROP FUNCTION IF EXISTS app_current_tenant();
-- The npi_app role is cluster-wide and may be used by other databases; it is
-- intentionally not dropped here.

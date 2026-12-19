DROP FUNCTION IF EXISTS auth_refresh_lookup(bytea);
DROP FUNCTION IF EXISTS auth_access(bytea);
DROP FUNCTION IF EXISTS auth_find_user(text, text);
DROP TABLE IF EXISTS sessions;
DROP TABLE IF EXISTS devices;
DROP INDEX IF EXISTS users_tenant_phone;
ALTER TABLE users DROP COLUMN IF EXISTS locked_until, DROP COLUMN IF EXISTS failed_logins;
ALTER TABLE tenants FORCE ROW LEVEL SECURITY;
ALTER TABLE tenants DROP COLUMN IF EXISTS code;

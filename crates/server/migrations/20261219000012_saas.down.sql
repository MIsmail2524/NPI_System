ALTER TABLE tenants
    DROP COLUMN IF EXISTS suspended_at,
    DROP COLUMN IF EXISTS max_users,
    DROP COLUMN IF EXISTS max_devices,
    DROP COLUMN IF EXISTS plan;

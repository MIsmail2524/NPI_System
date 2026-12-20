ALTER TABLE tenant_settings DROP COLUMN IF EXISTS stock_locations;
ALTER TABLE stock_movements DROP COLUMN IF EXISTS location;

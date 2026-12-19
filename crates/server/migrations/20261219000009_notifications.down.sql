ALTER TABLE tenant_settings FORCE ROW LEVEL SECURITY;
ALTER TABLE tenant_settings DROP COLUMN IF EXISTS whatsapp_phone_number_id;
DROP TABLE IF EXISTS notifications;
DROP TABLE IF EXISTS notification_recipients;
DROP TABLE IF EXISTS order_lines;
DROP TABLE IF EXISTS orders;

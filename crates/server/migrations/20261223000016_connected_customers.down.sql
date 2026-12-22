ALTER TABLE notification_recipients DROP CONSTRAINT notification_recipients_event_check;
DELETE FROM notification_recipients WHERE event = 'order_pending';
ALTER TABLE notification_recipients ADD CONSTRAINT notification_recipients_event_check
    CHECK (event IN ('order_placed', 'payment_received', 'day_closed', 'low_stock'));
ALTER TABLE tenant_settings DROP COLUMN IF EXISTS order_reminder_hours;
ALTER TABLE customers DROP COLUMN IF EXISTS price_tier;
ALTER TABLE orders DROP COLUMN IF EXISTS reminded_at, DROP COLUMN IF EXISTS status_note,
    DROP COLUMN IF EXISTS delivery_address;
UPDATE orders SET status = 'fulfilled' WHERE status IN ('confirmed', 'dispatched', 'delivered');
ALTER TABLE orders DROP CONSTRAINT orders_status_check;
ALTER TABLE orders ADD CONSTRAINT orders_status_check CHECK (status IN ('open', 'fulfilled', 'cancelled'));
DROP TABLE IF EXISTS integration_orders;
UPDATE orders SET channel = 'customer' WHERE channel = 'website';
ALTER TABLE orders DROP CONSTRAINT orders_channel_check;
ALTER TABLE orders ADD CONSTRAINT orders_channel_check CHECK (channel IN ('agent', 'staff', 'customer'));
DROP FUNCTION IF EXISTS integration_access(bytea);
DROP TABLE IF EXISTS integration_keys;

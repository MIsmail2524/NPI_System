DROP TABLE IF EXISTS tasks;
DROP TABLE IF EXISTS campaigns;
ALTER TABLE tenant_settings DROP COLUMN IF EXISTS reminder_hour, DROP COLUMN IF EXISTS payment_reminders;
ALTER TABLE notification_recipients DROP CONSTRAINT notification_recipients_event_check;
ALTER TABLE notification_recipients ADD CONSTRAINT notification_recipients_event_check
    CHECK (event IN ('order_placed', 'payment_received', 'day_closed'));
ALTER TABLE customers DROP COLUMN IF EXISTS marketing_opt_in, DROP COLUMN IF EXISTS recovery_anchor,
    DROP COLUMN IF EXISTS recovery_amount, DROP COLUMN IF EXISTS recovery_frequency;
ALTER TABLE products DROP COLUMN IF EXISTS reorder_level;
ALTER TABLE stock_movements DROP COLUMN IF EXISTS reference, DROP COLUMN IF EXISTS party;
ALTER TABLE stock_movements DROP CONSTRAINT stock_movements_kind_check;
ALTER TABLE stock_movements ADD CONSTRAINT stock_movements_kind_check
    CHECK (kind IN ('sale', 'purchase', 'adjustment', 'opening'));

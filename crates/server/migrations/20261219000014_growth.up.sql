-- Stock in/out register, recovery schedules, reminders, marketing, tasks.

-- Stock received or issued without an invoice (gate pass, transfer, sample).
ALTER TABLE stock_movements DROP CONSTRAINT stock_movements_kind_check;
ALTER TABLE stock_movements ADD CONSTRAINT stock_movements_kind_check
    CHECK (kind IN ('sale', 'purchase', 'adjustment', 'opening', 'stock_in', 'stock_out'));
ALTER TABLE stock_movements
    ADD COLUMN party     text CHECK (length(party) <= 200),
    ADD COLUMN reference text CHECK (length(reference) <= 100);

-- Reorder level for low-stock alerts (base units).
ALTER TABLE products ADD COLUMN reorder_level bigint NOT NULL DEFAULT 0 CHECK (reorder_level >= 0);

-- Recovery schedule for credit customers and marketing consent.
ALTER TABLE customers
    ADD COLUMN recovery_frequency text CHECK (recovery_frequency IN ('daily', 'weekly', 'fortnightly', 'monthly')),
    ADD COLUMN recovery_amount    bigint CHECK (recovery_amount > 0),
    ADD COLUMN recovery_anchor    date,
    -- WhatsApp marketing needs the customer's agreement; payment reminders
    -- (utility messages about their own account) do not.
    ADD COLUMN marketing_opt_in   boolean NOT NULL DEFAULT false;

ALTER TABLE notification_recipients DROP CONSTRAINT notification_recipients_event_check;
ALTER TABLE notification_recipients ADD CONSTRAINT notification_recipients_event_check
    CHECK (event IN ('order_placed', 'payment_received', 'day_closed', 'low_stock'));

ALTER TABLE tenant_settings
    ADD COLUMN payment_reminders boolean NOT NULL DEFAULT false,
    -- Shop-local hour (0-23) after which the day's reminders go out.
    ADD COLUMN reminder_hour     integer NOT NULL DEFAULT 10 CHECK (reminder_hour BETWEEN 0 AND 23);

CREATE TABLE campaigns (
    id         uuid PRIMARY KEY,
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    template   text NOT NULL CHECK (template ~ '^[a-z0-9_]{1,64}$'),
    params     jsonb NOT NULL DEFAULT '[]'::jsonb,
    audience   jsonb NOT NULL,
    queued     integer NOT NULL DEFAULT 0,
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Staff follow-ups (call a customer, check a promise, reorder an item).
CREATE TABLE tasks (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    title       text NOT NULL CHECK (length(title) BETWEEN 1 AND 300),
    due_date    date NOT NULL,
    customer_id uuid,
    assigned_to uuid,
    done_at     timestamptz,
    done_by     uuid,
    created_by  uuid NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id),
    FOREIGN KEY (tenant_id, assigned_to) REFERENCES users (tenant_id, id)
);
CREATE INDEX tasks_due ON tasks (tenant_id, due_date) WHERE done_at IS NULL;

SELECT enable_tenant_rls(t) FROM unnest(ARRAY['campaigns', 'tasks']::regclass[]) AS t;
-- UPDATE: the queued count is written after the messages are queued.
GRANT SELECT, INSERT, UPDATE ON campaigns TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON tasks TO retailos_app;

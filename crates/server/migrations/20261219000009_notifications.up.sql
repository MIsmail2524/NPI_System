-- Phase 5: orders and WhatsApp notifications (official Cloud API only).

CREATE TABLE orders (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    number      bigint NOT NULL,
    customer_id uuid NOT NULL,
    placed_by   uuid,
    -- 'agent', 'staff' or 'customer'
    channel     text NOT NULL CHECK (channel IN ('agent', 'staff', 'customer')),
    note        text CHECK (length(note) <= 1000),
    status      text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'fulfilled', 'cancelled')),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, number),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id)
);
CREATE INDEX orders_status ON orders (tenant_id, status, created_at);

CREATE TABLE order_lines (
    tenant_id   uuid NOT NULL,
    order_id    uuid NOT NULL,
    line_no     integer NOT NULL CHECK (line_no >= 1),
    product_id  uuid,
    description text NOT NULL CHECK (length(description) BETWEEN 1 AND 200),
    quantity    bigint NOT NULL CHECK (quantity > 0),
    unit        text NOT NULL CHECK (length(unit) BETWEEN 1 AND 40),
    PRIMARY KEY (order_id, line_no),
    FOREIGN KEY (tenant_id, order_id) REFERENCES orders (tenant_id, id)
);
CREATE TRIGGER order_lines_append_only
    BEFORE UPDATE OR DELETE ON order_lines
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

-- Who receives which event (configurable per shop).
CREATE TABLE notification_recipients (
    id        uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    event     text NOT NULL CHECK (event IN ('order_placed', 'payment_received', 'day_closed')),
    phone     text NOT NULL CHECK (phone ~ '^\+?[0-9]{10,15}$'),
    label     text NOT NULL DEFAULT '' CHECK (length(label) <= 60),
    UNIQUE (tenant_id, event, phone)
);

-- Outbox of messages to send. One row per (source event, recipient), so a
-- retried order or payment never produces a second message.
CREATE TABLE notifications (
    id              uuid PRIMARY KEY,
    tenant_id       uuid NOT NULL REFERENCES tenants (id),
    source_id       uuid NOT NULL,
    event           text NOT NULL,
    recipient       text NOT NULL,
    template        text NOT NULL,
    language        text NOT NULL DEFAULT 'en',
    params          jsonb NOT NULL DEFAULT '[]'::jsonb,
    status          text NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'sent', 'delivered', 'read', 'failed')),
    attempts        integer NOT NULL DEFAULT 0,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    last_error      text,
    provider_id     text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    sent_at         timestamptz,
    UNIQUE (tenant_id, source_id, recipient, template)
);
CREATE INDEX notifications_due ON notifications (next_attempt_at) WHERE status = 'pending';
CREATE UNIQUE INDEX notifications_provider ON notifications (provider_id) WHERE provider_id IS NOT NULL;

-- Each shop's WhatsApp Business phone number id (from Meta). The access
-- token is a server secret, never stored here.
ALTER TABLE tenant_settings ADD COLUMN whatsapp_phone_number_id text
    CHECK (whatsapp_phone_number_id ~ '^[0-9]{5,30}$');

SELECT enable_tenant_rls(t) FROM unnest(ARRAY[
    'orders', 'order_lines', 'notification_recipients', 'notifications'
]::regclass[]) AS t;
-- The notification worker runs as the migration owner across shops; the
-- table is RLS-enabled for the app role but not FORCE'd for the owner.
ALTER TABLE notifications NO FORCE ROW LEVEL SECURITY;
ALTER TABLE tenant_settings NO FORCE ROW LEVEL SECURITY;

GRANT SELECT, INSERT, UPDATE ON orders TO retailos_app;
GRANT SELECT, INSERT ON order_lines TO retailos_app;
GRANT SELECT, INSERT, DELETE ON notification_recipients TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON notifications TO retailos_app;

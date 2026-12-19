-- Phase 3: counter bills and the customer each sync change concerns.

ALTER TABLE changes ADD COLUMN customer_id uuid;
CREATE INDEX changes_customer ON changes (tenant_id, customer_id, seq);

CREATE TABLE bills (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    number      text NOT NULL CHECK (number ~ '^D[0-9]{2,4}-[0-9]{6,}$'),
    customer_id uuid,
    gross       bigint NOT NULL CHECK (gross > 0),
    discount    bigint NOT NULL CHECK (discount >= 0 AND discount <= gross),
    net         bigint NOT NULL CHECK (net = gross - discount),
    paid_now    bigint NOT NULL CHECK (paid_now >= 0 AND paid_now <= net),
    device_id   uuid NOT NULL,
    created_by  uuid NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, number),
    CHECK (customer_id IS NOT NULL OR paid_now = net),
    FOREIGN KEY (tenant_id, id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id),
    FOREIGN KEY (tenant_id, device_id) REFERENCES devices (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id)
);
CREATE INDEX bills_customer ON bills (tenant_id, customer_id);

CREATE TABLE bill_lines (
    tenant_id   uuid NOT NULL,
    bill_id     uuid NOT NULL,
    line_no     integer NOT NULL CHECK (line_no >= 1),
    product_id  uuid,
    description text NOT NULL CHECK (length(description) BETWEEN 1 AND 200),
    quantity    bigint NOT NULL CHECK (quantity > 0),
    unit        text NOT NULL CHECK (length(unit) BETWEEN 1 AND 40),
    unit_factor integer NOT NULL CHECK (unit_factor >= 1),
    unit_price  bigint NOT NULL CHECK (unit_price >= 0),
    amount      bigint NOT NULL CHECK (amount = quantity * unit_price),
    PRIMARY KEY (bill_id, line_no),
    FOREIGN KEY (tenant_id, bill_id) REFERENCES bills (tenant_id, id),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);

CREATE TRIGGER bills_append_only
    BEFORE UPDATE OR DELETE ON bills
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER bill_lines_append_only
    BEFORE UPDATE OR DELETE ON bill_lines
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls(t) FROM unnest(ARRAY['bills', 'bill_lines']::regclass[]) AS t;
GRANT SELECT, INSERT ON bills, bill_lines TO retailos_app;

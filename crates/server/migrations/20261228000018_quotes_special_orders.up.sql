-- Quotations (estimates for contractors and builders) and special orders
-- (items not in stock, ordered from a supplier for one customer).
-- Neither touches the money ledger or stock: a quotation becomes money only
-- when the counter bills it through the normal sale, and special-order goods
-- come in through Purchases like any other stock.

CREATE TABLE quotations (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    number      bigint NOT NULL CHECK (number > 0),
    customer_id uuid,
    party_name  text NOT NULL CHECK (length(party_name) BETWEEN 1 AND 200),
    party_phone text CHECK (party_phone ~ '^\+?[0-9]{7,15}$'),
    valid_until date NOT NULL,
    note        text CHECK (length(note) <= 500),
    total       bigint NOT NULL CHECK (total >= 0),
    status      text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'declined', 'billed')),
    -- Human bill number once billed; not a foreign key because the bill may
    -- still be in the counter's outbox when the quotation is marked billed.
    bill_number text CHECK (length(bill_number) <= 40),
    created_by  uuid NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, number),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id)
);
CREATE INDEX quotations_status ON quotations (tenant_id, status, created_at DESC);

CREATE TABLE quotation_lines (
    tenant_id    uuid NOT NULL,
    quotation_id uuid NOT NULL,
    line_no      int NOT NULL CHECK (line_no BETWEEN 1 AND 200),
    product_id   uuid,
    description  text NOT NULL CHECK (length(description) BETWEEN 1 AND 200),
    quantity     bigint NOT NULL CHECK (quantity > 0),
    unit         text NOT NULL CHECK (length(unit) BETWEEN 1 AND 20),
    unit_price   bigint NOT NULL CHECK (unit_price >= 0),
    discount     bigint NOT NULL DEFAULT 0 CHECK (discount >= 0),
    amount       bigint NOT NULL CHECK (amount >= 0),
    PRIMARY KEY (quotation_id, line_no),
    FOREIGN KEY (tenant_id, quotation_id) REFERENCES quotations (tenant_id, id),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id),
    CHECK (amount = quantity * unit_price - discount)
);

CREATE TABLE special_orders (
    id           uuid PRIMARY KEY,
    tenant_id    uuid NOT NULL REFERENCES tenants (id),
    number       bigint NOT NULL CHECK (number > 0),
    customer_id  uuid,
    party_name   text NOT NULL CHECK (length(party_name) BETWEEN 1 AND 200),
    party_phone  text CHECK (party_phone ~ '^\+?[0-9]{7,15}$'),
    item         text NOT NULL CHECK (length(item) BETWEEN 1 AND 200),
    quantity     bigint NOT NULL CHECK (quantity > 0),
    unit         text NOT NULL CHECK (length(unit) BETWEEN 1 AND 20),
    -- Price per unit told to the customer; information only, billed later.
    quoted_price bigint CHECK (quoted_price >= 0),
    supplier_id  uuid,
    expected_on  date,
    note         text CHECK (length(note) <= 500),
    status       text NOT NULL DEFAULT 'requested'
                 CHECK (status IN ('requested', 'ordered', 'arrived', 'collected', 'cancelled')),
    created_by   uuid NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, number),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id),
    FOREIGN KEY (tenant_id, supplier_id) REFERENCES suppliers (tenant_id, id)
);
CREATE INDEX special_orders_status ON special_orders (tenant_id, status, created_at DESC);

SELECT enable_tenant_rls(t)
  FROM unnest(ARRAY['quotations', 'quotation_lines', 'special_orders']::regclass[]) AS t;
-- Lines are written once with their quotation; a changed quote is a new one.
GRANT SELECT, INSERT ON quotation_lines TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON quotations TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON special_orders TO retailos_app;

-- Old Candela bills, kept for viewing only. Customers' balances come from
-- the opening balances, so these rows are never posted to the ledger.
CREATE TABLE legacy_sales (
    id            uuid PRIMARY KEY,
    tenant_id     uuid NOT NULL REFERENCES tenants (id),
    legacy_id     text NOT NULL,
    invoice_no    text CHECK (length(invoice_no) <= 40),
    sold_at       timestamptz NOT NULL,
    customer_id   uuid,
    walk_in_name  text CHECK (length(walk_in_name) <= 200),
    walk_in_phone text,
    gross         bigint NOT NULL,
    discount      bigint NOT NULL,
    net           bigint NOT NULL,
    cash          bigint NOT NULL,
    card          bigint NOT NULL,
    credit        bigint NOT NULL,
    voided        boolean NOT NULL DEFAULT false,
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, legacy_id),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id)
);
CREATE INDEX legacy_sales_customer ON legacy_sales (tenant_id, customer_id, sold_at DESC);
CREATE INDEX legacy_sales_date ON legacy_sales (tenant_id, sold_at DESC);

CREATE TABLE legacy_sale_lines (
    tenant_id      uuid NOT NULL,
    sale_id        uuid NOT NULL,
    line_no        integer NOT NULL CHECK (line_no >= 1),
    product_id     uuid,
    code           text CHECK (length(code) <= 64),
    description    text NOT NULL CHECK (length(description) BETWEEN 1 AND 200),
    -- Thousandths of the base unit (Candela quantities can be fractional).
    quantity_milli bigint NOT NULL CHECK (quantity_milli >= 0),
    unit_price     bigint NOT NULL,
    discount       bigint NOT NULL,
    amount         bigint NOT NULL,
    is_return      boolean NOT NULL DEFAULT false,
    PRIMARY KEY (sale_id, line_no),
    FOREIGN KEY (tenant_id, sale_id) REFERENCES legacy_sales (tenant_id, id),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);

CREATE TRIGGER legacy_sales_append_only
    BEFORE UPDATE OR DELETE ON legacy_sales
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER legacy_sale_lines_append_only
    BEFORE UPDATE OR DELETE ON legacy_sale_lines
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls(t) FROM unnest(ARRAY['legacy_sales', 'legacy_sale_lines']::regclass[]) AS t;
GRANT SELECT, INSERT ON legacy_sales, legacy_sale_lines TO retailos_app;

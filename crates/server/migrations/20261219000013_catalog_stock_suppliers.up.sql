-- Real-data adjustments (docs/research/03-real-data-candela.md): customer
-- numbers and credit flag, catalog sync, stock ledger, suppliers and
-- purchases, bank payments, walk-in buyers, legacy (Candela) ids.

ALTER TABLE postings DROP CONSTRAINT postings_account_kind_check;
ALTER TABLE postings ADD CONSTRAINT postings_account_kind_check CHECK (account_kind IN (
    'cash', 'agent_cash', 'customer_receivable', 'supplier_payable', 'sales',
    'installment_markup', 'discount_allowed', 'sales_returns', 'expense',
    'cash_shortage', 'bad_debt', 'tax_payable', 'opening_equity', 'bank', 'purchases'));

-- Customers: the shop's own number, second phone, city, credit flag, source id.
ALTER TABLE customers
    ADD COLUMN code         text CHECK (length(code) <= 40),
    ADD COLUMN phone2       text,
    ADD COLUMN city         text,
    ADD COLUMN allow_credit boolean NOT NULL DEFAULT true,
    ADD COLUMN legacy_id    text;
CREATE UNIQUE INDEX customers_code ON customers (tenant_id, code) WHERE code IS NOT NULL;
CREATE UNIQUE INDEX customers_legacy ON customers (tenant_id, legacy_id) WHERE legacy_id IS NOT NULL;

-- Catalog.
ALTER TABLE products
    ADD COLUMN category   text CHECK (length(category) <= 100),
    ADD COLUMN legacy_id  text,
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();
CREATE UNIQUE INDEX products_legacy ON products (tenant_id, legacy_id) WHERE legacy_id IS NOT NULL;

CREATE TABLE product_barcodes (
    tenant_id  uuid NOT NULL,
    barcode    text NOT NULL CHECK (length(barcode) BETWEEN 1 AND 64),
    product_id uuid NOT NULL,
    PRIMARY KEY (tenant_id, barcode),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);

-- Stock: append-only movements in base units; balances are a cache kept by
-- trigger (same pattern as the money ledger).
CREATE TABLE stock_movements (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    tenant_id   uuid NOT NULL,
    product_id  uuid NOT NULL,
    quantity    bigint NOT NULL CHECK (quantity <> 0),
    kind        text NOT NULL CHECK (kind IN ('sale', 'purchase', 'adjustment', 'opening')),
    source_id   uuid NOT NULL,
    reason      text,
    occurred_at timestamptz NOT NULL,
    created_by  uuid,
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);
CREATE INDEX stock_movements_product ON stock_movements (tenant_id, product_id, occurred_at);
CREATE INDEX stock_movements_source ON stock_movements (source_id);

CREATE TABLE stock_balances (
    tenant_id  uuid NOT NULL,
    product_id uuid NOT NULL,
    quantity   bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (tenant_id, product_id)
);

CREATE FUNCTION apply_stock_movement() RETURNS trigger
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
BEGIN
    INSERT INTO stock_balances AS b (tenant_id, product_id, quantity)
    VALUES (NEW.tenant_id, NEW.product_id, NEW.quantity)
    ON CONFLICT (tenant_id, product_id) DO UPDATE SET quantity = b.quantity + EXCLUDED.quantity;
    RETURN NEW;
END
$$;
CREATE TRIGGER stock_movements_update_balance
    AFTER INSERT ON stock_movements
    FOR EACH ROW EXECUTE FUNCTION apply_stock_movement();
CREATE TRIGGER stock_movements_append_only
    BEFORE UPDATE OR DELETE ON stock_movements
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER stock_movements_no_truncate
    BEFORE TRUNCATE ON stock_movements
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_change();

-- Suppliers and purchases.
CREATE TABLE suppliers (
    id         uuid PRIMARY KEY,
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    phone      text CHECK (phone ~ '^\+?[0-9]{7,15}$'),
    address    text,
    code       text,
    legacy_id  text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX suppliers_legacy ON suppliers (tenant_id, legacy_id) WHERE legacy_id IS NOT NULL;

CREATE TABLE purchases (
    id          uuid PRIMARY KEY,
    tenant_id   uuid NOT NULL,
    supplier_id uuid NOT NULL,
    invoice_no  text CHECK (length(invoice_no) <= 60),
    total       bigint NOT NULL CHECK (total > 0),
    paid_cash   bigint NOT NULL CHECK (paid_cash >= 0),
    paid_bank   bigint NOT NULL CHECK (paid_bank >= 0),
    created_by  uuid NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CHECK (paid_cash + paid_bank <= total),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, supplier_id) REFERENCES suppliers (tenant_id, id)
);
CREATE TABLE purchase_lines (
    tenant_id   uuid NOT NULL,
    purchase_id uuid NOT NULL,
    line_no     integer NOT NULL CHECK (line_no >= 1),
    product_id  uuid NOT NULL,
    quantity    bigint NOT NULL CHECK (quantity > 0),
    unit_factor integer NOT NULL CHECK (unit_factor >= 1),
    unit_cost   bigint NOT NULL CHECK (unit_cost >= 0),
    PRIMARY KEY (purchase_id, line_no),
    FOREIGN KEY (tenant_id, purchase_id) REFERENCES purchases (tenant_id, id),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);

-- Bills: bank part of the payment and walk-in buyers.
ALTER TABLE bills
    ADD COLUMN paid_bank     bigint NOT NULL DEFAULT 0 CHECK (paid_bank >= 0),
    ADD COLUMN walk_in_name  text CHECK (length(walk_in_name) <= 200),
    ADD COLUMN walk_in_phone text;
-- The two payment checks of migration 6 have generated names (bills_check2,
-- bills_check3, ...), so they are found by definition. Exactly two must go;
-- the discount and net checks stay.
DO $$
DECLARE
    c record;
    dropped integer := 0;
BEGIN
    FOR c IN
        SELECT conname FROM pg_constraint
         WHERE conrelid = 'bills'::regclass AND contype = 'c'
           AND pg_get_constraintdef(oid) IN (
               'CHECK (((paid_now >= 0) AND (paid_now <= net)))',
               'CHECK (((customer_id IS NOT NULL) OR (paid_now = net)))')
    LOOP
        EXECUTE format('ALTER TABLE bills DROP CONSTRAINT %I', c.conname);
        dropped := dropped + 1;
    END LOOP;
    IF dropped <> 2 THEN
        RAISE EXCEPTION 'expected 2 bill payment checks, found %', dropped;
    END IF;
END
$$;
ALTER TABLE bills ADD CONSTRAINT bills_paid_check CHECK (paid_now >= 0 AND paid_now + paid_bank <= net);
ALTER TABLE bills ADD CONSTRAINT bills_walk_in_paid CHECK (customer_id IS NOT NULL OR paid_now + paid_bank = net);

CREATE TRIGGER purchases_append_only BEFORE UPDATE OR DELETE ON purchases
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER purchase_lines_append_only BEFORE UPDATE OR DELETE ON purchase_lines
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls(t) FROM unnest(ARRAY[
    'product_barcodes', 'stock_movements', 'stock_balances', 'suppliers', 'purchases', 'purchase_lines'
]::regclass[]) AS t;

GRANT SELECT, INSERT, DELETE ON product_barcodes TO retailos_app;
GRANT DELETE ON product_units TO retailos_app;
GRANT SELECT, INSERT ON stock_movements, purchases, purchase_lines TO retailos_app;
GRANT SELECT ON stock_balances TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON suppliers TO retailos_app;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO retailos_app;

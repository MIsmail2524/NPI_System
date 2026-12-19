-- Phase 3: returns, write-offs, expenses, agent handovers, day-end closing,
-- per-shop settings; opening-equity account for imported balances.

ALTER TABLE postings DROP CONSTRAINT postings_account_kind_check;
ALTER TABLE postings ADD CONSTRAINT postings_account_kind_check CHECK (account_kind IN (
    'cash', 'agent_cash', 'customer_receivable', 'supplier_payable', 'sales',
    'installment_markup', 'discount_allowed', 'sales_returns', 'expense',
    'cash_shortage', 'bad_debt', 'tax_payable', 'opening_equity'));

-- Expense categories are free text; each gets a stable id per shop so the
-- ledger account `expense(<id>)` groups them.
CREATE TABLE expense_categories (
    id        uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    name      text NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, name)
);

CREATE TABLE handovers (
    id         uuid PRIMARY KEY,
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    agent_id   uuid NOT NULL,
    expected   bigint NOT NULL CHECK (expected > 0),
    counted    bigint NOT NULL CHECK (counted >= 0 AND counted <= expected),
    shortage   bigint NOT NULL CHECK (shortage = expected - counted),
    received_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, agent_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, received_by) REFERENCES users (tenant_id, id)
);

CREATE TABLE day_closings (
    id            uuid PRIMARY KEY,
    tenant_id     uuid NOT NULL REFERENCES tenants (id),
    business_date date NOT NULL,
    expected_cash bigint NOT NULL,
    counted_cash  bigint NOT NULL CHECK (counted_cash >= 0),
    variance      bigint NOT NULL CHECK (variance = counted_cash - expected_cash),
    note          text,
    closed_by     uuid NOT NULL,
    device_id     uuid NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, closed_by) REFERENCES users (tenant_id, id)
);
CREATE INDEX day_closings_date ON day_closings (tenant_id, business_date);

CREATE TABLE tenant_settings (
    tenant_id            uuid PRIMARY KEY REFERENCES tenants (id),
    -- Highest discount a cashier may give without a manager (basis points).
    cashier_discount_bps integer NOT NULL DEFAULT 200 CHECK (cashier_discount_bps BETWEEN 0 AND 10000),
    receipt_header       text NOT NULL DEFAULT '' CHECK (length(receipt_header) <= 500),
    receipt_footer       text NOT NULL DEFAULT 'Thank you!' CHECK (length(receipt_footer) <= 500),
    receipt_width        integer NOT NULL DEFAULT 48 CHECK (receipt_width IN (32, 42, 48)),
    updated_at           timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER handovers_append_only
    BEFORE UPDATE OR DELETE ON handovers
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER day_closings_append_only
    BEFORE UPDATE OR DELETE ON day_closings
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls(t) FROM unnest(ARRAY[
    'expense_categories', 'handovers', 'day_closings', 'tenant_settings'
]::regclass[]) AS t;

GRANT SELECT, INSERT ON expense_categories, handovers, day_closings TO retailos_app;
GRANT SELECT, INSERT, UPDATE ON tenant_settings TO retailos_app;

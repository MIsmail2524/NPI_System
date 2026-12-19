-- Phase 1: users, customers, products, append-only double-entry ledger,
-- installment plans, audit log. Every table is tenant-scoped with FORCE RLS.
-- Money columns are bigint paisa. Rules mirror crates/core (docs/MONEY.md).

-- ---------------------------------------------------------------- helpers

-- Reject UPDATE/DELETE on append-only tables. Applies to every role,
-- including table owners and superusers.
CREATE FUNCTION forbid_change() RETURNS trigger
    LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION '% is append-only; post a reversal instead', TG_TABLE_NAME
        USING ERRCODE = 'insufficient_privilege';
END
$$;

-- Standard tenant policy, applied to each table below.
CREATE FUNCTION enable_tenant_rls(tbl regclass) RETURNS void
    LANGUAGE plpgsql
AS $$
BEGIN
    EXECUTE format('ALTER TABLE %s ENABLE ROW LEVEL SECURITY', tbl);
    EXECUTE format('ALTER TABLE %s FORCE ROW LEVEL SECURITY', tbl);
    EXECUTE format(
        'CREATE POLICY tenant_isolation ON %s
             USING (tenant_id = app_current_tenant())
             WITH CHECK (tenant_id = app_current_tenant())', tbl);
END
$$;

-- ---------------------------------------------------------------- people

CREATE TABLE users (
    id            uuid PRIMARY KEY,
    tenant_id     uuid NOT NULL REFERENCES tenants (id),
    name          text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    phone         text CHECK (phone ~ '^\+?[0-9]{7,15}$'),
    role          text NOT NULL CHECK (role IN ('owner', 'manager', 'cashier', 'agent')),
    password_hash text,
    active        boolean NOT NULL DEFAULT true,
    created_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);

CREATE TABLE customers (
    id                uuid PRIMARY KEY,
    tenant_id         uuid NOT NULL REFERENCES tenants (id),
    name              text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    phone             text CHECK (phone ~ '^\+?[0-9]{7,15}$'),
    cnic              text CHECK (cnic ~ '^[0-9]{5}-?[0-9]{7}-?[0-9]$'),
    address           text,
    area              text,
    price_level       text NOT NULL DEFAULT 'retail' CHECK (price_level IN ('retail', 'wholesale')),
    credit_limit      bigint NOT NULL DEFAULT 0 CHECK (credit_limit >= 0),
    assigned_agent_id uuid,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, assigned_agent_id) REFERENCES users (tenant_id, id)
);
CREATE INDEX customers_tenant_name ON customers (tenant_id, lower(name));
CREATE INDEX customers_tenant_phone ON customers (tenant_id, phone);
CREATE INDEX customers_tenant_area ON customers (tenant_id, area);

-- ---------------------------------------------------------------- products

CREATE TABLE products (
    id              uuid PRIMARY KEY,
    tenant_id       uuid NOT NULL REFERENCES tenants (id),
    name            text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    sku             text,
    barcode         text,
    base_unit       text NOT NULL DEFAULT 'pc',
    retail_price    bigint NOT NULL CHECK (retail_price >= 0),
    wholesale_price bigint CHECK (wholesale_price >= 0),
    cost_price      bigint CHECK (cost_price >= 0),
    active          boolean NOT NULL DEFAULT true,
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, barcode),
    UNIQUE (tenant_id, sku)
);
CREATE INDEX products_tenant_name ON products (tenant_id, lower(name));

CREATE TABLE product_units (
    id         uuid PRIMARY KEY,
    tenant_id  uuid NOT NULL,
    product_id uuid NOT NULL,
    name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    factor     integer NOT NULL CHECK (factor >= 1),
    price      bigint CHECK (price >= 0),
    UNIQUE (product_id, name),
    FOREIGN KEY (tenant_id, product_id) REFERENCES products (tenant_id, id)
);

-- ---------------------------------------------------------------- ledger

CREATE TABLE journal_entries (
    id              uuid PRIMARY KEY,
    tenant_id       uuid NOT NULL REFERENCES tenants (id),
    kind            text NOT NULL CHECK (kind IN (
                        'sale', 'payment', 'agent_handover', 'sales_return', 'write_off',
                        'expense', 'purchase', 'supplier_payment', 'opening_balance', 'reversal')),
    reverses_id     uuid UNIQUE,
    -- Client-generated; a retried request with the same key is a no-op.
    idempotency_key uuid NOT NULL,
    occurred_at     timestamptz NOT NULL,
    recorded_at     timestamptz NOT NULL DEFAULT now(),
    created_by      uuid,
    device_id       uuid,
    memo            text,
    -- Top-level transaction that created the entry (same inside savepoints).
    created_xact    xid8 NOT NULL DEFAULT pg_current_xact_id(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, idempotency_key),
    FOREIGN KEY (tenant_id, reverses_id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    CHECK ((kind = 'reversal') = (reverses_id IS NOT NULL))
);
CREATE INDEX journal_entries_tenant_time ON journal_entries (tenant_id, occurred_at);

-- Nil UUID marks accounts that are not tied to an entity (cash, sales, ...).
CREATE TABLE postings (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    tenant_id    uuid NOT NULL,
    entry_id     uuid NOT NULL,
    account_kind text NOT NULL CHECK (account_kind IN (
                     'cash', 'agent_cash', 'customer_receivable', 'supplier_payable', 'sales',
                     'installment_markup', 'discount_allowed', 'sales_returns', 'expense',
                     'cash_shortage', 'bad_debt', 'tax_payable')),
    account_ref  uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    side         text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount       bigint NOT NULL CHECK (amount > 0),
    FOREIGN KEY (tenant_id, entry_id) REFERENCES journal_entries (tenant_id, id)
);
CREATE INDEX postings_entry ON postings (entry_id);
CREATE INDEX postings_account ON postings (tenant_id, account_kind, account_ref);

-- Balance cache, maintained in the same transaction as each posting and
-- verifiable against `postings` at any time (debit +, credit -).
CREATE TABLE account_balances (
    tenant_id    uuid NOT NULL REFERENCES tenants (id),
    account_kind text NOT NULL,
    account_ref  uuid NOT NULL,
    balance      bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (tenant_id, account_kind, account_ref)
);

-- SECURITY DEFINER: the app role can read balances but never write them.
CREATE FUNCTION apply_posting_to_balance() RETURNS trigger
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = public, pg_temp
AS $$
BEGIN
    INSERT INTO account_balances AS b (tenant_id, account_kind, account_ref, balance)
    VALUES (NEW.tenant_id, NEW.account_kind, NEW.account_ref,
            CASE NEW.side WHEN 'debit' THEN NEW.amount ELSE -NEW.amount END)
    ON CONFLICT (tenant_id, account_kind, account_ref)
    DO UPDATE SET balance = b.balance + EXCLUDED.balance;
    RETURN NEW;
END
$$;

CREATE TRIGGER postings_update_balance
    AFTER INSERT ON postings
    FOR EACH ROW EXECUTE FUNCTION apply_posting_to_balance();

-- Every entry must have >= 2 postings and balance, checked at COMMIT so the
-- entry and its postings can be inserted in any order inside a transaction.
CREATE FUNCTION check_entry_balanced() RETURNS trigger
    LANGUAGE plpgsql
AS $$
DECLARE
    n       integer;
    debits  numeric;
    credits numeric;
BEGIN
    SELECT count(*),
           coalesce(sum(amount) FILTER (WHERE side = 'debit'), 0),
           coalesce(sum(amount) FILTER (WHERE side = 'credit'), 0)
      INTO n, debits, credits
      FROM postings
     WHERE entry_id = NEW.id;
    IF n < 2 OR debits <> credits THEN
        RAISE EXCEPTION 'journal entry % is unbalanced (% postings, debits %, credits %)',
            NEW.id, n, debits, credits
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER journal_entries_balanced
    AFTER INSERT ON journal_entries
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_entry_balanced();

-- Postings may only be added to entries created in the same transaction.
CREATE FUNCTION check_posting_entry_is_new() RETURNS trigger
    LANGUAGE plpgsql
AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM journal_entries
         WHERE id = NEW.entry_id AND created_xact = pg_current_xact_id()
    ) THEN
        RAISE EXCEPTION 'postings can only be added with their journal entry'
            USING ERRCODE = 'insufficient_privilege';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER postings_only_with_new_entry
    BEFORE INSERT ON postings
    FOR EACH ROW EXECUTE FUNCTION check_posting_entry_is_new();

CREATE TRIGGER journal_entries_append_only
    BEFORE UPDATE OR DELETE ON journal_entries
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER postings_append_only
    BEFORE UPDATE OR DELETE ON postings
    FOR EACH ROW EXECUTE FUNCTION forbid_change();
CREATE TRIGGER journal_entries_no_truncate
    BEFORE TRUNCATE ON journal_entries
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_change();
CREATE TRIGGER postings_no_truncate
    BEFORE TRUNCATE ON postings
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_change();

-- ---------------------------------------------------------------- installments

CREATE TABLE installment_plans (
    id            uuid PRIMARY KEY,
    tenant_id     uuid NOT NULL REFERENCES tenants (id),
    customer_id   uuid NOT NULL,
    sale_entry_id uuid NOT NULL,
    cash_price    bigint NOT NULL CHECK (cash_price > 0),
    markup        bigint NOT NULL CHECK (markup >= 0),
    advance       bigint NOT NULL CHECK (advance >= 0),
    financed      bigint NOT NULL CHECK (financed > 0),
    frequency     text NOT NULL CHECK (frequency IN ('daily', 'weekly', 'fortnightly', 'monthly')),
    installments  integer NOT NULL CHECK (installments BETWEEN 1 AND 1000),
    first_due     date NOT NULL,
    -- Rescheduling closes a plan and creates a new one that points back here.
    replaces_id   uuid,
    closed_at     timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    CHECK (financed = cash_price + markup - advance),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id),
    FOREIGN KEY (tenant_id, sale_entry_id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, replaces_id) REFERENCES installment_plans (tenant_id, id)
);
CREATE INDEX installment_plans_customer ON installment_plans (tenant_id, customer_id);

CREATE TABLE installment_dues (
    tenant_id uuid NOT NULL,
    plan_id   uuid NOT NULL,
    seq       integer NOT NULL CHECK (seq >= 1),
    due_date  date NOT NULL,
    amount    bigint NOT NULL CHECK (amount > 0),
    PRIMARY KEY (plan_id, seq),
    FOREIGN KEY (tenant_id, plan_id) REFERENCES installment_plans (tenant_id, id)
);
CREATE INDEX installment_dues_date ON installment_dues (tenant_id, due_date);

-- Dues must add up to the financed amount, checked at COMMIT.
CREATE FUNCTION check_plan_dues() RETURNS trigger
    LANGUAGE plpgsql
AS $$
DECLARE
    n     integer;
    total numeric;
BEGIN
    SELECT count(*), coalesce(sum(amount), 0) INTO n, total
      FROM installment_dues WHERE plan_id = NEW.id;
    IF n <> NEW.installments OR total <> NEW.financed THEN
        RAISE EXCEPTION 'installment plan % dues (% rows, total %) do not match plan (% rows, total %)',
            NEW.id, n, total, NEW.installments, NEW.financed
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER installment_plans_dues_match
    AFTER INSERT ON installment_plans
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_plan_dues();

CREATE TRIGGER installment_dues_append_only
    BEFORE UPDATE OR DELETE ON installment_dues
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

-- ---------------------------------------------------------------- audit

CREATE TABLE audit_log (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    actor_id   uuid,
    device_id  uuid,
    action     text NOT NULL,
    entity     text NOT NULL,
    entity_id  uuid,
    data       jsonb NOT NULL DEFAULT '{}'::jsonb,
    at         timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_log_tenant_time ON audit_log (tenant_id, at);

CREATE TRIGGER audit_log_append_only
    BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

-- ---------------------------------------------------------------- RLS + grants

SELECT enable_tenant_rls(t) FROM unnest(ARRAY[
    'users', 'customers', 'products', 'product_units', 'journal_entries', 'postings',
    'account_balances', 'installment_plans', 'installment_dues', 'audit_log'
]::regclass[]) AS t;

GRANT SELECT, INSERT, UPDATE ON users, customers, products, product_units, installment_plans
    TO retailos_app;
-- Append-only tables: no UPDATE/DELETE grants at all.
GRANT SELECT, INSERT ON journal_entries, postings, installment_dues, audit_log TO retailos_app;
-- Balance cache is written only by the SECURITY DEFINER posting trigger.
GRANT SELECT ON account_balances TO retailos_app;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO retailos_app;

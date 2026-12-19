-- Links customer payments to the installment plan they pay. The money itself
-- is in the ledger (payment entry); this table only says which plan it is for.
CREATE TABLE plan_payments (
    tenant_id uuid NOT NULL,
    entry_id  uuid NOT NULL,
    plan_id   uuid NOT NULL,
    amount    bigint NOT NULL CHECK (amount > 0),
    PRIMARY KEY (entry_id),
    FOREIGN KEY (tenant_id, entry_id) REFERENCES journal_entries (tenant_id, id),
    FOREIGN KEY (tenant_id, plan_id) REFERENCES installment_plans (tenant_id, id)
);
CREATE INDEX plan_payments_plan ON plan_payments (plan_id);

CREATE TRIGGER plan_payments_append_only
    BEFORE UPDATE OR DELETE ON plan_payments
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls('plan_payments');
GRANT SELECT, INSERT ON plan_payments TO retailos_app;

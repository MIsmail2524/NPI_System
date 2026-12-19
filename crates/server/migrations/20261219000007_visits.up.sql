-- Phase 4: recovery visits and the balance effect of each sync change.

-- What the change does to the customer's balance (paisa), computed by the
-- server with retailos-core, so mobile clients need no money rules of their own.
ALTER TABLE changes ADD COLUMN delta bigint;

CREATE TABLE visits (
    id             uuid PRIMARY KEY,
    tenant_id      uuid NOT NULL REFERENCES tenants (id),
    customer_id    uuid NOT NULL,
    agent_id       uuid NOT NULL,
    outcome        text NOT NULL CHECK (outcome IN ('paid', 'partial', 'promise', 'not_home', 'refused', 'shifted')),
    promise_date   date,
    promise_amount bigint CHECK (promise_amount > 0),
    note           text CHECK (length(note) <= 2000),
    latitude_e6    integer CHECK (latitude_e6 BETWEEN -90000000 AND 90000000),
    longitude_e6   integer CHECK (longitude_e6 BETWEEN -180000000 AND 180000000),
    accuracy_m     integer CHECK (accuracy_m >= 0),
    occurred_at    timestamptz NOT NULL,
    device_id      uuid NOT NULL,
    recorded_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (outcome <> 'promise' OR promise_date IS NOT NULL),
    CHECK ((latitude_e6 IS NULL) = (longitude_e6 IS NULL)),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers (tenant_id, id),
    FOREIGN KEY (tenant_id, agent_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, device_id) REFERENCES devices (tenant_id, id)
);
CREATE INDEX visits_customer ON visits (tenant_id, customer_id, occurred_at);
CREATE INDEX visits_promises ON visits (tenant_id, promise_date) WHERE outcome = 'promise';

CREATE TRIGGER visits_append_only
    BEFORE UPDATE OR DELETE ON visits
    FOR EACH ROW EXECUTE FUNCTION forbid_change();

SELECT enable_tenant_rls('visits');
GRANT SELECT, INSERT ON visits TO retailos_app;

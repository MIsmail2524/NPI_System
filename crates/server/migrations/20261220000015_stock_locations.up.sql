-- Where stock goes to or comes from (shop, godowns). Names are the shop's own,
-- kept in settings; each movement records the name it was made with.
ALTER TABLE stock_movements ADD COLUMN location text CHECK (length(location) BETWEEN 1 AND 60);
ALTER TABLE tenant_settings ADD COLUMN stock_locations text[] NOT NULL DEFAULT '{}'
    CHECK (cardinality(stock_locations) <= 20);

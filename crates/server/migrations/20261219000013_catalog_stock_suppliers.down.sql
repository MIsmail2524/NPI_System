DROP TABLE IF EXISTS purchase_lines;
DROP TABLE IF EXISTS purchases;
DROP TABLE IF EXISTS suppliers;
DROP TABLE IF EXISTS stock_balances;
DROP TABLE IF EXISTS stock_movements;
DROP FUNCTION IF EXISTS apply_stock_movement();
DROP TABLE IF EXISTS product_barcodes;
ALTER TABLE bills DROP CONSTRAINT IF EXISTS bills_walk_in_paid;
ALTER TABLE bills DROP CONSTRAINT IF EXISTS bills_paid_check;
ALTER TABLE bills ADD CONSTRAINT bills_paid_now_check CHECK (paid_now >= 0 AND paid_now <= net);
ALTER TABLE bills ADD CONSTRAINT bills_check CHECK (customer_id IS NOT NULL OR paid_now = net);
ALTER TABLE bills DROP COLUMN IF EXISTS walk_in_phone, DROP COLUMN IF EXISTS walk_in_name, DROP COLUMN IF EXISTS paid_bank;
DROP INDEX IF EXISTS products_legacy;
ALTER TABLE products DROP COLUMN IF EXISTS updated_at, DROP COLUMN IF EXISTS legacy_id, DROP COLUMN IF EXISTS category;
DROP INDEX IF EXISTS customers_legacy;
DROP INDEX IF EXISTS customers_code;
ALTER TABLE customers DROP COLUMN IF EXISTS legacy_id, DROP COLUMN IF EXISTS allow_credit,
    DROP COLUMN IF EXISTS city, DROP COLUMN IF EXISTS phone2, DROP COLUMN IF EXISTS code;
ALTER TABLE postings DROP CONSTRAINT postings_account_kind_check;
ALTER TABLE postings ADD CONSTRAINT postings_account_kind_check CHECK (account_kind IN (
    'cash', 'agent_cash', 'customer_receivable', 'supplier_payable', 'sales',
    'installment_markup', 'discount_allowed', 'sales_returns', 'expense',
    'cash_shortage', 'bad_debt', 'tax_payable', 'opening_equity'));

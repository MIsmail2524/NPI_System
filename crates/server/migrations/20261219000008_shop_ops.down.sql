DROP TABLE IF EXISTS tenant_settings;
DROP TABLE IF EXISTS day_closings;
DROP TABLE IF EXISTS handovers;
DROP TABLE IF EXISTS expense_categories;
ALTER TABLE postings DROP CONSTRAINT postings_account_kind_check;
ALTER TABLE postings ADD CONSTRAINT postings_account_kind_check CHECK (account_kind IN (
    'cash', 'agent_cash', 'customer_receivable', 'supplier_payable', 'sales',
    'installment_markup', 'discount_allowed', 'sales_returns', 'expense',
    'cash_shortage', 'bad_debt', 'tax_payable'));

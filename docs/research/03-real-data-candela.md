# Research 03 — What the real Candela data looks like, and design changes

Date: 2026-12-19 · Source: the owner's earlier RetailOS project (`RetailOS-*/`, kept out of git), whose context file and migration plan record a **verified** export of the live Candela database. No real records are copied here; only table names, column names and row counts.

## 1. Facts about the real data
| Item | Value | Meaning for us |
|---|---|---|
| Source | Candela on SQL Server Express, ~8.1 GB, 490 tables, collation `Arabic_CI_AS` | Names and addresses can be in Urdu; text must stay Unicode end to end |
| Exports on the shop PC | `D:\CandelaExport\csv\` (490 UTF-8 CSVs with headers), `00_all_columns.csv`, verified `.bak` | The importer reads these CSVs; never the live database |
| Customers (`tblMemberInfo`) | 824 | `member_no` (customer number), up to 3 phones (`phone_Mobile`, `phone_Res`, `phone_Off`), `nic_no`, address split in parts, `credit_limit`, `allow_credit`, `GST_Reg_No` |
| Walk-in buyers | 5,890 distinct `Cust_name` (+ `MobileNumber`) on sales without a member | Bills need an optional walk-in name and phone (receipt + WhatsApp), without creating a customer |
| Customer receipts (`tblMemberReceipts`) | 79,180 | Payments carry a **method** (`payment_type_id`, `bank_name`, `cheque_no`, card) — not only cash |
| Opening balances | `tblMemberClosing` 797, `tblCustomerReceiveable` 408 | Balances come from Candela's receivable figures at cutover, reconciled to the paisa |
| Products | `tblDefProducts` 6,269 + `tblProductItem` 6,269 (sales/stock reference `Product_Item_ID`) | Real catalog: code/barcode (`Product_code`), name, category (17), `number_of_pieces` (pack size), `Average_cost`, status, tax fields, `HSCode` |
| Prices | `tblDefProductPrice` 42,264 | Price history / several price levels per product |
| Sales | 90,724 (+56,089 archived) with 740k (+1.05M) lines, 2012 → today | ~20 bills/day; history must stay viewable but is not re-posted to the new ledger |
| Sale payments | `Cash_amt`, `Card_amt`, `CreditAmount` on each sale | A bill can be split cash + card + on account |
| Suppliers | 149, invoices 10,165, payments 2,619, purchase orders 26 | Supplier ledger and purchases are part of daily work |
| Stock | movements 45,467, shop snapshot 5,738 | Stock is tracked per item; opening stock comes from the snapshot |
| Data quality | sale dates up to year 2120; empty strings vs NULL; phones with spaces/dashes | Quarantine impossible dates; normalise empties; clean phones instead of rejecting |
| Money | SQL Server `money` (4 decimals) | Customer/supplier balances and prices are whole paisa; sub-paisa source values (average costs) are rounded half away from zero and listed in the import report |

## 2. Gaps this exposed in the current design
1. **No product catalog in the apps.** Bills used free-text lines. A shop with 6,269 items needs barcode and name lookup at the counter.
2. **No stock.** Nothing records goods in or out.
3. **No suppliers or purchases**, although they are daily work.
4. **Cash only.** Real payments are cash, card, bank transfer or cheque.
5. **Walk-in buyers** had no place for a name and phone.
6. **Customer fields** were too thin (no customer number, single phone, no "credit allowed" flag), and the credit limit was not enforced.
7. **Import keys** were derived from file contents, so a corrected file would import duplicates. They must come from Candela's own ids.
8. **Phones with spaces or dashes were rejected** (fixed: they are cleaned).

## 3. Design changes (implemented in `feature/real-data`)
- Customers: `code` (Candela `member_no`), `phone2`, `city`, `allow_credit`, `legacy_id`. Credit bills over the limit, or for customers without credit, are refused for cashiers and allowed for managers/owners (BUSINESS-RULES: "warn, manager overrides").
- Payment method on payments and bills: `cash` → shop cash; `bank` (card, transfer, cheque, JazzCash/Easypaisa) → new `bank` ledger account. Bills can be paid partly cash, partly bank, rest on account.
- Bills: optional `walk_in_name` / `walk_in_phone`.
- Catalog: `product_upsert` (code, barcodes, name, category, base unit, pack units with factor and optional price, retail/wholesale/cost price, active, legacy id). Products sync to every device; the desktop bill screen looks up by barcode or name.
- Stock: append-only `stock_movements` (sale −, return +, purchase +, adjustment ±, opening). Bill lines that name a product move stock automatically; balances are derived and cached like the money ledger.
- Suppliers and purchases: `supplier_upsert`, `purchase` (supplier invoice: lines into stock, amount owed to the supplier, optional payment now), `supplier_payment`. New ledger accounts: `purchases` and `bank`.
- Candela importer reads the native export CSVs for tables whose columns are verified (`tblMemberInfo`, `tblDefCategory`, `tblDefProducts`, `tblDefSuppliers`) with keys from Candela ids, so re-running is safe even with corrected files. Opening customer/supplier balances come from a two-column CSV taken from Candela's receivable/payable report (sign conventions of the raw tables are not verified yet).

## 4. Still needs the owner (not blocking)
- Copy `D:\CandelaExport\00_all_columns.csv` (column names only, no customer data) into the repository folder so the remaining mappings (`tblProductItem`, `tblDefProductPrice`, receivables, stock snapshot) can be written against real column names instead of guesses.
- Decide treatment of walk-in history and future-dated sales.
- Urdu receipts need bitmap printing (customer names are often in Urdu); currently non-ASCII prints as `?`.

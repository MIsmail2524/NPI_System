# Runbook

Day-to-day operation of a production RetailOS server. Architecture: `docs/ARCHITECTURE.md`. Security baseline: `docs/SECURITY.md`.

## 1. First deployment (one Linux server)
Requirements: a VPS with 2 vCPU / 4 GB RAM / 40 GB SSD (Ubuntu 24.04+), Docker with Compose, a domain whose `A` record points at the server, ports 80 and 443 open.

```bash
git clone https://github.com/MIsmail2524/NPI_System.git && cd NPI_System
cp deploy/prod.env.example deploy/prod.env      # fill in every value
touch deploy/rclone.conf                         # or configure an off-site remote
docker compose -f deploy/compose.prod.yml --env-file deploy/prod.env up -d --build
curl https://<your-domain>/v1/health             # {"status":"ok",...}
```
- The database runs migrations automatically when the API starts, as the non-superuser `retailos_owner` role (created by `deploy/initdb/01-roles.sh` on first start).
- Caddy obtains TLS certificates automatically.
- Put Cloudflare (or similar) in front for DDoS protection and rate limiting of `/v1/auth/*` and `/v1/customer/*`.

## 2. Add a shop
```bash
docker compose -f deploy/compose.prod.yml --env-file deploy/prod.env exec \
  -e RETAILOS_OWNER_PASSWORD='first-password-to-change' api \
  retailos-server create-shop <code> "<Shop name>" "<Owner name>" <owner phone>
```
The owner then signs in on the desktop app with the shop code, phone and password. Then, in Settings:
- Set the receipt printer, receipt text and the cashier discount limit.
- Add staff and agents (Phase 8 admin screens; until then, add them with SQL, see section 8).

## 3. Import from Candela
Source: the CSV export on the shop PC (`D:\CandelaExport\csv\`, 490 files with headers). Never read the live Candela database.

1. Copy these files from the export into one folder on the server: `tblMemberInfo.csv`, `tblDefCityAreas.csv`, `tblDefSuppliers.csv`, `tblDefCategory.csv`, `tblDefProducts.csv`, `tblProductItem.csv`, `tblDefProductPrice.csv`, `tblDefProductPriceShopBased.csv`, `tblDefProductPriceCustomerBased.csv`, `tblShopProductInventory.csv`, `tblCustomerReceiveable.csv`, `tblSupplierClosingBalance.csv`, `tblSales.csv`, `tblSalesLineItems.csv`.
2. Only if a native figure turns out wrong, add a hand-made file; it wins over the native table (two columns each, header row):
   - `prices.csv`: `code,retail_price,wholesale_price` (price list, also the only way to bring wholesale prices)
   - `customer_balances.csv`: `member_no,balance` (receivables; negative = advance)
   - `supplier_balances.csv`: `supplier_id,balance` (payables)
   - `stock.csv`: `code,quantity` (stock report)
3. Dry run, read the report (warnings, samples, totals):
   ```bash
   docker compose ... cp candela/ api:/tmp/candela
   docker compose ... exec api retailos-server import-candela <shop code> /tmp/candela
   ```
4. Compare `customers_owed`, `customer_advances` and `suppliers_owed` with Candela's reports **to the paisa**. Fix the CSVs and repeat until they match and nothing is skipped.
5. Commit with `--commit`. Re-running is safe. Corrected customer, supplier or product details update the records. Opening balances and opening stock are posted only once; fix them afterwards with an adjustment in the app.

What is mapped and why: `crates/server/src/candela.rs`, `docs/research/03-real-data-candela.md`. Old bills go into a read-only archive (Sales list → Old bills, customer screen, customer app); they never change balances. Not imported: price history, purchase history, customer-specific prices.

## 4. Backups and restore drill
- The `backup` service writes an encrypted dump daily to the `backups` volume. If `BACKUP_REMOTE` is set, it also copies it off-site.
- The private key (`backup-key.txt`, from `age-keygen`) must **not** be on the server. Keep two copies (owner's computer + USB in a safe place).
- **Monthly restore drill** (never over the live database):
  ```bash
  docker compose ... exec backup restore.sh /backups/<file>.dump.age /tmp/backup-key.txt retailos_restore_test
  docker compose ... exec postgres psql -U postgres -d retailos_restore_test -c 'select count(*) from journal_entries'
  docker compose ... exec postgres dropdb -U postgres retailos_restore_test
  ```
  Copy the key into the container only for the drill and delete it afterwards.

## 5. Upgrades
```bash
git pull && docker compose -f deploy/compose.prod.yml --env-file deploy/prod.env up -d --build
```
Migrations are forward-only in production; take a manual backup first (`docker compose ... exec backup backup.sh`).

## 6. Release builds (desktop installer, Android APKs, server image)
Push a tag: `git tag v0.1.0 && git push origin v0.1.0`. The *Release* workflow builds everything and attaches it to a GitHub release. It also runs the performance tests in release mode.

Optional signing (repository *Settings → Secrets and variables → Actions*):
| Secret / variable | Purpose |
|---|---|
| `vars.RETAILOS_API_URL` | API address compiled into the Android apps, e.g. `https://api.example.com` |
| `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | Release signing for the Play Store (`keytool -genkey -v -keystore release.jks -keyalg RSA -keysize 4096 -validity 10000 -alias retailos`; then `base64 -w0 release.jks`). Without them, APKs are signed with a debug key: installable for testing, not for the Play Store. |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Desktop update signing (`pnpm tauri signer generate`). Needed before turning on automatic desktop updates. |

A Windows code-signing certificate (to remove the SmartScreen warning) has to be bought separately.

## 7. Security operations
| Situation | Action |
|---|---|
| Lost / stolen phone or laptop | Revoke the device: `update devices set revoked_at = now() where id = '<device id>'` (all its sessions stop immediately) |
| Staff member leaves | `update users set active = false where id = ...` |
| Suspected stolen refresh token | Already handled: reuse revokes the whole login; check `audit_log` for `refresh_reuse` |
| Rotate database password | Change in `prod.env`, `alter role retailos_owner password '...'`, restart `api` and `worker` |
| Rotate WhatsApp token | Generate a new system-user token in Meta, update `prod.env`, restart `worker` |
| Suspicious activity | `select * from audit_log order by at desc limit 200` |

## 8. Manual SQL (until the admin screens exist)
Always run shop-scoped SQL inside the shop's context:
```sql
begin;
select set_config('app.tenant_id', '<tenant uuid>', true);
insert into users (id, tenant_id, name, phone, role)
  values (gen_random_uuid(), '<tenant uuid>', 'Agent name', '0300…', 'agent');
commit;
```
Then set the password with `retailos-server` (Phase 8) or let the owner reset it.

## 9. Monitoring
- Uptime: an external check on `https://<domain>/v1/health` every minute (e.g. UptimeRobot); alert on non-200.
- Logs: `docker compose ... logs -f api worker`. Slow queries (> 500 ms) appear in the `postgres` logs.
- Daily: check `GET /v1/notifications` for failed messages and the backup log line `backup written`.

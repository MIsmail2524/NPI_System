# Going live — checklist

Everything the shop needs, in order. Details for each server step are in `docs/RUNBOOK.md`.

## 1. Things to buy or create (owner)
| Item | Why | Rough cost |
|---|---|---|
| A small Linux server (VPS: 2 vCPU, 4 GB RAM, 40 GB SSD, Ubuntu 24.04) | Runs the API, database and backups | about USD 5–12 / month (Hetzner, DigitalOcean, Contabo…) |
| A domain name, e.g. `api.yourshop.pk` | Apps connect to it; free TLS certificate | about USD 10 / year |
| Cloudflare free account (optional) | Protection against attacks in front of the server | free |
| Off-site backup storage (Cloudflare R2 or Backblaze B2) | Encrypted copies of the database outside the server | free tier is enough at first |
| Meta Business + WhatsApp number (when ready) | WhatsApp receipts and reminders (`docs/WHATSAPP.md`) | per-message fees |

Prices change; check them when buying.

## 2. Server (about 30 minutes)
1. Point the domain's `A` record at the server's IP address.
2. On the server: install Docker (docs.docker.com/engine/install/ubuntu), then:
   ```bash
   git clone https://github.com/MIsmail2524/NPI_System.git && cd NPI_System
   deploy/setup.sh api.yourshop.pk
   ```
   This writes `deploy/prod.env` with strong random passwords and starts everything with HTTPS.
3. Create the shop and owner login: `docs/RUNBOOK.md` section 2.
4. Optional now, needed before real use: backups (section 4) and WhatsApp (`docs/WHATSAPP.md`).

## 3. Build the apps (GitHub, about 20 minutes of waiting)
1. GitHub → repository → Settings → Secrets and variables → Actions → **Variables** → add `RETAILOS_API_URL` = `https://api.yourshop.pk`.
2. Optional but recommended → **Secrets**: Android signing keystore (`docs/RUNBOOK.md` section 6). Without it the APKs work but cannot go on the Play Store.
3. Create a release tag:
   ```bash
   git tag v1.0.0 && git push origin v1.0.0
   ```
4. When the "Release" workflow finishes, the GitHub release page has:
   - `RetailOS_…_x64-setup.exe` — desktop installer for the shop computers
   - `retailos-mobile.apk` — recovery app for agents
   - `retailos-customer.apk` — customer app
   - `retailos-customer-web.zip` — customer app for the browser

## 4. Install
- **Shop computers (Windows 10/11)**: run the `.exe`. It connects to the address set in step 3.1. To point an installed computer at another server later, put the address in `%APPDATA%\com.retailos.desktop\server-url.txt`.
- **Agent phones (Android 8+)**: send `retailos-mobile.apk` (WhatsApp or USB), open it, allow "install unknown apps" once.
- **Customer app on the web**: on the server, `unzip retailos-customer-web.zip -d deploy/customer-web`; it opens at `https://api.yourshop.pk/app/`.
- **Thermal printer**: Settings → printer name on each counter computer.

## 5. First day
1. Owner signs in on the desktop; Settings: shop names (Sargodha Dukan, Godam 1, Godam 2), receipt text, discount limit.
2. Staff & devices: add cashiers and agents.
3. Import from Candela (`docs/RUNBOOK.md` section 3) or add products and customers.
4. Make one test sale, one recovery and one day end; check the Day report.

## 6. Updates
- Server: `git pull && docker compose -f deploy/compose.prod.yml --env-file deploy/prod.env up -d --build`.
- Apps: push a new tag (`v1.0.1`) and install the new files. Automatic desktop updates need the updater signing key (`docs/RUNBOOK.md` section 6).

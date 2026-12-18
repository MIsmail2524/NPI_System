# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19)
- **Phase:** Planning (before Phase 0). No code yet.
- **Repo:** github.com/MIsmail2524/NPI_System (private), branch `main`.
- **Done:** rules (`AGENTS.md`), research note, ADR-0001 (Rust backend, proposed), ADR-0002 (custom sync, proposed), feature catalogue, roadmap, architecture/security/performance drafts.
- **Machine:** Linux; Node 24, Docker and `gh` are installed. **Rust, Flutter and Android SDK are not installed yet** (Phase 0 task).

## Waiting on the owner
1. Approve or change ADR-0001 (Rust) and ADR-0002 (custom sync).
2. Answer the open questions below.
3. Approve Phase 0 to start.

## Open questions
1. **Business type:** cash/credit retail, installment (qist) sales, or both? Which products (electronics, furniture, bikes, grocery…)?
2. **Candela data:** export format available (Excel/CSV, or a SQL Server backup)? Rough counts of customers, products, open accounts?
3. **Recovery rules:** fixed installment amounts, or do agents collect any amount? Are late fees used (yes/no)? Is there a guarantor/CNIC requirement?
4. **Users:** how many staff, agents, branches at your shop? Do agents carry printers?
5. **WhatsApp:** do you have a Meta Business account and a dedicated number for the shop? Who should receive order messages (shop number, owner, both)?
6. **Hosting budget:** OK with ~USD 15–30/month to start (VPS + storage + domain)? Do you own a domain?
7. **Attendance:** simple PIN/check-in on desktop, or fingerprint device (which model)?
8. **Printers:** thermal printer model(s) and width (58/80 mm)? A4 needed?
9. **Customer app:** needed for launch at your own shop, or only before selling to others?
10. **Product name/branding:** keep "NPI System" or another name?

## Owner answers (2026-12-19)
- Sells on **both** credit (udhaar) and installments (qist). Shop sells hardware, but the system must stay product-agnostic.
- Candela data available as **both CSV and SQL**.
- Q3 answered "no" — needs clarification (fixed installments / late fees / guarantors).
- Shop will have a separate WhatsApp number; **notification recipients must be configurable per tenant** (shop, owner, others, per event type).
- Hosting: decide later.
- Attendance: **fingerprint device** (model to confirm).
- Still open: Q4 (staff/agents/branches, agent printers), Q8 (printers), Q9 (customer app at launch), Q10 (name), ADR approvals.

## Decisions log (short)
| Date | Decision | Where |
|---|---|---|
| 2026-12-19 | Rules moved to `AGENTS.md` (neutral for any assistant); `CLAUDE.md` imports it | AGENTS.md |
| 2026-12-19 | Commits only under owner's name, no tool attribution, small incremental pushes | AGENTS.md |

## Next step
After approval: write `docs/plan/phase-00-foundations.md` (detailed tasks + acceptance criteria), install toolchains, scaffold the monorepo on `feature/foundations`.

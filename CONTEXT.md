# CONTEXT — handoff file

> Keep this file current. Anyone (human or LLM) picking up the project should be able to continue from here alone.
> Read order: `AGENTS.md` → this file → `docs/plan/ROADMAP.md` → latest `docs/plan/phase-*.md`.

## Current state (2026-12-19)
- **Phase:** Planning complete. Phase 0 plan written (`docs/plan/phase-00-foundations.md`), awaiting go-ahead. No code yet.
- **Repo:** github.com/MIsmail2524/NPI_System (private), branch `main`.
- **Done:** rules (`AGENTS.md`), research note, ADR-0001 (Rust backend, accepted), ADR-0002 (custom sync, accepted), business rules, Phase 0 plan, feature catalogue, roadmap, architecture/security/performance drafts.
- **Machine:** Linux, i5-10310U, 14 GB RAM; Node 24, Docker and `gh` installed. **Rust, Flutter, Android SDK not installed yet.** **Disk is 97% full (~7 GB free) — must free ~25–30 GB before Phase 0.**

## Waiting on the owner
1. Free disk space (~25–30 GB).
2. Go-ahead for Phase 0.

## Deferred
- Fingerprint device model (attendance uses manual/PIN until then).
- Hosting provider and budget.

## Owner answers (2026-12-19)
- Sells on **both** credit (udhaar) and installments (qist). Shop sells hardware, but the system must stay product-agnostic.
- Candela data available as **both CSV and SQL**.
- Installment details (fixed amounts, late fees, guarantors): standard defaults — fixed schedule, any-amount collection, no late fees, guarantor/CNIC optional.
- Shop will have a separate WhatsApp number; **notification recipients must be configurable per tenant** (shop, owner, others, per event type).
- Hosting: decide later.
- Attendance: **fingerprint device** (model to confirm).
- Units: whole-number quantities, with pack units such as dozen/box (conversion factor). Everything else: **use standard Pakistani retail defaults** → recorded in `docs/plan/BUSINESS-RULES.md` (each is a per-tenant setting).

## Decisions log (short)
| Date | Decision | Where |
|---|---|---|
| 2026-12-19 | Rules moved to `AGENTS.md` (neutral for any assistant); `CLAUDE.md` imports it | AGENTS.md |
| 2026-12-19 | Commits only under owner's name, no tool attribution, small incremental pushes | AGENTS.md |
| 2026-12-19 | ADR-0001 (Rust) and ADR-0002 (custom sync) accepted | docs/decisions |
| 2026-12-19 | Business defaults set (Pakistani retail standard) | docs/plan/BUSINESS-RULES.md |
| 2026-12-19 | Quantities: integer base units + pack units (dozen etc.) | BUSINESS-RULES.md |

## Next step
After go-ahead and disk cleanup: execute `docs/plan/phase-00-foundations.md` on branch `feature/foundations`.

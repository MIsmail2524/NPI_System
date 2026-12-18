# Security baseline and per-phase checklist

## Threats we design against
1. Staff fraud: fake discounts, deleting bills, agents pocketing collections. Mitigated by the append-only ledger, approvals, audit log, GPS-stamped collections, handover reconciliation, and WhatsApp receipts sent straight to the customer (the customer becomes the auditor).
2. Lost or stolen phone or laptop: local DB encrypted (SQLCipher, key in the OS keystore), remote device revoke, short token lifetimes.
3. Cross-tenant leak: PostgreSQL RLS plus tenant tests in CI.
4. Account takeover: Argon2id, rate-limited login, lockout, optional TOTP for owners, refresh-token rotation with reuse detection.
5. Data loss: WAL archiving + nightly encrypted backups off-site, monthly restore drill.
6. Supply chain: `cargo audit`/`cargo deny`, `npm audit`, `flutter pub outdated`, Dependabot, pinned versions, signed releases.

## Checklist (copy into each phase plan)
- [ ] Inputs validated at API edge; amounts are positive integers within sane limits
- [ ] Every new table has `tenant_id` + RLS policy + isolation test
- [ ] Every endpoint has an explicit role check + test for a forbidden role
- [ ] Money writes are idempotent (test: same request twice → one record)
- [ ] Sensitive actions write to the audit log
- [ ] No secrets in code/logs; logs scrub phone/CNIC
- [ ] Dependency scan clean (no high/critical)
- [ ] Rate limits on auth + public endpoints

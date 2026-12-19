## Summary
<!-- What changed and why -->

## Tests
<!-- Commands run and results; new tests added -->

## Risks
<!-- Money, sync, security or migration risks; rollback plan -->

## Security checklist (docs/SECURITY.md)
- [ ] Inputs validated at the API edge
- [ ] New tables have `tenant_id` + RLS policy + isolation test
- [ ] Endpoints have role checks + a forbidden-role test
- [ ] Money writes are idempotent
- [ ] Sensitive actions audit-logged
- [ ] No secrets in code or logs

# Research 02 — Authentication, devices and sync

Date: 2026-12-19

## Passwords
- Argon2id (RustCrypto `argon2` crate), OWASP baseline parameters: m = 19 MiB, t = 2, p = 1. Parameters are stored inside the PHC hash string, so they can be raised later and old hashes re-hashed on next login.
- Login lockout in the database (not in memory), so it holds across API instances: 5 failures → 15 minutes locked.

## Tokens: opaque, server-side sessions instead of JWT
- Access token: 32 random bytes (base64url), 15-minute lifetime. Refresh token: 32 random bytes, 30-day lifetime, **rotated on every use**.
- Only SHA-256 hashes of tokens are stored. A database leak does not leak usable tokens.
- Refresh tokens belong to a *family* (one per device login). Reusing an already-rotated refresh token revokes the whole family. A stolen token that gets used after the real client refreshed locks the thief out and forces a new login.
- Why not JWT: instant revocation (lost phone, fired agent) matters more than avoiding one indexed lookup per request, and opaque tokens remove algorithm-confusion and key-rotation pitfalls.

## Devices
- Each login registers or confirms a device (client-generated UUID). Each device gets a short bill-number prefix (`D01`, `D02`, …) so offline bill numbers never collide.
- Revoking a device ends all its sessions.

## Sync
- Every accepted mutation writes a row to `changes` with a per-tenant monotonic `seq`, in the same transaction. A per-tenant counter row serialises writers within one tenant only.
- Push: batch of mutations. Each is applied in its own savepoint and gets its own result: `applied`, `duplicate` (idempotency key seen) or `rejected` (with reason). One bad mutation never blocks the rest.
- Pull: `seq > since`, ordered, limited. Clients store the last seq.
- Real-time: WebSocket sends `{latest_seq}` hints from an in-process broadcast. Switch to Postgres LISTEN/NOTIFY or Redis when running more than one API instance.

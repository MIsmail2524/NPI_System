# ADR-0001: Backend language — Rust (Axum + SQLx)

- Status: **Accepted** (2026-12-19, owner approved standard defaults)
- Date: 2026-12-19

## Context
`AGENTS.md` allows Rust (Axum + SQLx) or Go. The desktop app is Tauri 2, whose native side is Rust. The highest priority is financial correctness.

## Decision
Use Rust for the backend. Organise the workspace as:
- `crates/core`: money type, ledger posting rules, installment schedule generator, validation, sync protocol types. Pure Rust, no I/O, close to 100% test coverage.
- `crates/server`: Axum API, SQLx (compile-time checked queries), PostgreSQL.
- `apps/desktop/src-tauri`: depends on `crates/core` and uses the same rules offline.

## Consequences
- + One implementation of money/ledger logic on server and desktop, so offline and online totals cannot drift.
- + Strong type system catches whole classes of bugs (e.g. a `Paisa` newtype makes mixing rupees and paisa a compile error).
- − Slower compile times and a smaller hiring pool than Go.
- − The Flutter apps still need a Dart port of read-side rules. Mitigation: the mobile app only *records* intents (payments, orders), and the server's response is authoritative. Optionally share `core` through `flutter_rust_bridge` later.

## Alternatives considered
Go + sqlc: faster to write, but the ledger logic would be duplicated in a second language for the desktop. Rejected for correctness reasons.

# Common developer commands. Run `make help` for the list.
SHELL := /bin/bash
FLUTTER ?= flutter
APPS_FLUTTER := apps/mobile apps/customer

.PHONY: help setup dev-up dev-down db-reset server desktop fmt lint test check audit

help: ## Show this help
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-10s %s\n", $$1, $$2}'

setup: ## Install project dependencies (toolchains must already be installed)
	test -f .env || cp .env.example .env
	cd apps/desktop && pnpm install
	for app in $(APPS_FLUTTER); do (cd $$app && $(FLUTTER) pub get); done

dev-up: ## Start Postgres + S3 storage
	docker compose up -d --wait

dev-down: ## Stop the dev stack (data volumes are kept)
	docker compose down

db-reset: ## Drop, recreate and migrate the dev database
	cd crates/server && sqlx database reset -y

server: ## Run the API server
	cargo run -p retailos-server

desktop: ## Run the desktop app in dev mode
	cd apps/desktop && pnpm tauri dev

fmt: ## Format all code
	cargo fmt --all
	for app in $(APPS_FLUTTER); do (cd $$app && dart format lib test); done

lint: ## Lint and type-check everything
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cd apps/desktop && pnpm exec tsc --noEmit
	for app in $(APPS_FLUTTER); do (cd $$app && $(FLUTTER) analyze); done

test: ## Run all tests (needs `make dev-up` for database tests)
	cargo test --workspace
	for app in $(APPS_FLUTTER); do (cd $$app && $(FLUTTER) test); done

audit: ## Dependency licence + vulnerability scan
	cargo deny check
	cargo audit
	cd apps/desktop && pnpm audit --audit-level high --prod

check: lint test audit ## Everything CI runs

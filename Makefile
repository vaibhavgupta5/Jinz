.PHONY: dev test lint fmt

dev:
	docker compose -f infra/docker-compose.yml up -d valkey
	cargo run -p jinz-api

test:
	cargo test --workspace
	cd apps/web && npm test --if-present

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cd apps/web && npm run typecheck && npm run lint --if-present

fmt:
	cargo fmt --all

.PHONY: db-test
db-test:
	docker start jinz-pg >/dev/null 2>&1 || docker run -d --name jinz-pg -e POSTGRES_PASSWORD=pg -p 127.0.0.1:54398:5432 postgres:17-alpine
	sleep 3
	./supabase/run_tests.sh

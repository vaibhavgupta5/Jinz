.PHONY: up down logs dev test lint fmt

# Everything in Docker: valkey, api, web. Needs .env (see .env.example).
up:
	docker compose up --build -d
	@echo "Web: http://localhost:5173   API: http://localhost:8080/health"

down:
	docker compose down

logs:
	docker compose logs -f

dev:
	docker compose up -d valkey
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

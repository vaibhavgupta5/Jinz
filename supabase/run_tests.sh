#!/usr/bin/env bash
# Applies migrations to a throwaway database and runs the RLS tests.
# Needs a Postgres reachable via PGHOST/PGPORT/PGUSER/PGPASSWORD (default: the jinz-pg container).
set -euo pipefail
cd "$(dirname "$0")"
export PGHOST=${PGHOST:-127.0.0.1} PGPORT=${PGPORT:-54398} PGUSER=${PGUSER:-postgres} PGPASSWORD=${PGPASSWORD:-pg}
db=jinz_test_$$
psql -qAt -d postgres -c "create database $db" >/dev/null
trap 'psql -qAt -d postgres -c "drop database if exists $db" >/dev/null' EXIT
psql -q -v ON_ERROR_STOP=1 -d "$db" -f tests/prelude.sql
for f in migrations/*.sql; do psql -q -v ON_ERROR_STOP=1 -d "$db" -f "$f"; done
psql -q -v ON_ERROR_STOP=1 -d "$db" -f tests/rls_test.sql

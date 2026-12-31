#!/usr/bin/env bash
# P0-03: exercise only a new disposable Compose project on the local Docker engine.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
unset POSTGRES_USER POSTGRES_PASSWORD POSTGRES_DB ATRIUM_DB_PORT DATABASE_URL TEST_DATABASE_URL
unset DOCKER_CONTEXT DOCKER_HOST COMPOSE_FILE COMPOSE_PROJECT_NAME
export DOCKER_CONTEXT=default
[[ "$(docker context inspect default --format '{{.Endpoints.docker.Host}}')" == unix://* ]] ||
  { echo 'A local Docker socket is required.' >&2; exit 1; }
project="atrium-p003-$$-$RANDOM-$RANDOM"
compose=(docker compose --project-name "$project" --file compose.yaml --env-file .env.example)
[[ "$("${compose[@]}" config --services)" == postgres ]]
[[ -z "$("${compose[@]}" ps -aq)" ]]
[[ -z "$(docker volume ls -q --filter "name=^${project}_")" ]]
[[ -z "$(docker network ls -q --filter "name=^${project}_")" ]]

# Let the engine allocate an unused host port, even on a developer machine with PostgreSQL.
export ATRIUM_DB_PORT=0
trap '"${compose[@]}" down --volumes' EXIT
up() {
  "${compose[@]}" up -d --wait --wait-timeout 90 postgres
  local endpoint
  endpoint="$("${compose[@]}" port postgres 5432)"
  [[ "$endpoint" =~ ^127\.0\.0\.1:[1-9][0-9]+$ ]]
  echo "Healthy at $endpoint"
}
sql() {
  "${compose[@]}" exec -T postgres psql -XAtq -v ON_ERROR_STOP=1 -U atrium -d atrium_dev -c "$1"
}
up
[[ "$(sql "SELECT current_setting('server_version_num')::int/10000, current_setting('TimeZone')")" == '17|UTC' ]]
sql "CREATE DATABASE atrium_fixture"
sql "DROP DATABASE atrium_fixture"
sql "CREATE TABLE restart_proof (id int PRIMARY KEY); INSERT INTO restart_proof VALUES (17)"
"${compose[@]}" down
up
[[ "$(sql 'SELECT id FROM restart_proof')" == 17 ]]
echo 'PostgreSQL 17: health, loopback, fixture lifecycle and persistent volume verified.'

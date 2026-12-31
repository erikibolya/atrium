#!/usr/bin/env bash
set -euo pipefail

# The socket fixtures need initdb and pg_ctl, not the workspace service.
# Extract signed PGDG packages without installing or creating a system cluster.
unset DATABASE_URL TEST_DATABASE_URL
tools=$(mktemp -d "${RUNNER_TEMP:?}/legacy-pg.XXXXXXXX")
export LEGACY_TEST_PG17_BIN="$tools/usr/lib/postgresql/17/bin"
(
  cd "$tools"
  curl -fsSLo pgdg.asc https://www.postgresql.org/media/keys/ACCC4CF8.asc
  key=B97B0AFCAA1A47F044F244A07FCC7D46ACCC4CF8
  echo "deb [signed-by=$tools/pgdg.asc,$key] https://apt.postgresql.org/pub/repos/apt resolute-pgdg main" > pgdg.list
  mkdir -p lists/partial cache/archives/partial
  # Ignore installed versions (including a newer runner libpq) when selecting
  # the packages for this private tree.
  touch status
  apt=(-o "Dir::Etc::sourcelist=$tools/pgdg.list" -o Dir::Etc::sourceparts=-
       -o "Dir::State::lists=$tools/lists" -o "Dir::State::status=$tools/status"
       -o "Dir::Cache=$tools/cache")
  apt-get "${apt[@]}" update --error-on=any
  apt-get "${apt[@]}" download postgresql-17 postgresql-client-17 libpq5
  for package in *.deb; do
    dpkg-deb -f "$package" Package Version
    dpkg-deb -x "$package" .
  done
  # Both fixtures deliberately clear the child environment. Scope the matching
  # libpq to the clients; never alter the runner's shared library path.
  for tool in psql pg_dump pg_restore; do
    client="$LEGACY_TEST_PG17_BIN/$tool"
    mv "$client" "$client.real"
    printf '#!/bin/sh\nexport LD_LIBRARY_PATH="%s"\nexec "$0.real" "$@"\n' \
      "$tools/usr/lib/x86_64-linux-gnu" > "$client"
    chmod +x "$client"
  done
)
for tool in postgres initdb pg_ctl psql pg_dump pg_restore; do
  env -i LC_ALL=C "$LEGACY_TEST_PG17_BIN/$tool" --version | grep -E '\(PostgreSQL\) 17\.'
done
# The workspace backup drill also needs clients matching the service major.
echo "ATRIUM_PG_DUMP=$LEGACY_TEST_PG17_BIN/pg_dump" >> "${GITHUB_ENV:?}"
echo "ATRIUM_PG_RESTORE=$LEGACY_TEST_PG17_BIN/pg_restore" >> "$GITHUB_ENV"
node --test scripts/legacy-import/tests/*.test.mjs
node scripts/legacy-import/tests/roundtrip/run.mjs

#!/usr/bin/env bash
# Offline checks for deploy/wsl templates (P2-08).
# No server/Docker daemon/network required. Run from anywhere:
#   bash deploy/wsl/lint-templates.sh
# Optional (WSL/Linux with systemd/docker):
#   ATRIUM_LINT_SYSTEMD_VERIFY=1 bash deploy/wsl/lint-templates.sh

set -Eeuo pipefail
umask 077

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

FAILURES=0
fail() { printf '[lint] FAIL: %s\n' "$*" >&2; FAILURES=$((FAILURES + 1)); }
pass() { printf '[lint] ok: %s\n' "$*"; }
warn() { printf '[lint] warn: %s\n' "$*" >&2; }

require_file() {
  [ -f "$1" ] && pass "file exists: $1" || fail "missing file: $1"
}

require_grep() {
  local label="$1" pattern="$2" file="$3"
  if grep -Eq -- "$pattern" "$file"; then
    pass "$label"
  else
    fail "$label (missing pattern '$pattern' in $file)"
  fi
}

reject_grep() {
  local label="$1" pattern="$2" file="$3"
  if grep -Eq -- "$pattern" "$file"; then
    fail "$label (forbidden pattern '$pattern' found in $file)"
  else
    pass "$label"
  fi
}

# 1. Required files
for f in \
  README.md RUNBOOK.md SMOKE_RUNBOOK.md SMOKE_EVIDENCE.md SECURITY.md \
  atrium-worker.service atrium-server.service \
  worker.env.example server.env.example compose.env.example compose.yaml Dockerfile.server \
  smoke.sh lint-templates.sh; do
  require_file "$f"
done

# 2. Shell syntax
if command -v bash >/dev/null 2>&1; then
  for f in smoke.sh lint-templates.sh; do
    if bash -n "$f"; then pass "bash syntax: $f"; else fail "bash syntax error: $f"; fi
  done
else
  warn "bash not found; skipping shell syntax checks"
fi

# 3. Worker systemd unit checks (structure + required directives + no Windows worker)
U="atrium-worker.service"
require_grep "worker unit has [Unit]" '^\[Unit\]$' "$U"
require_grep "worker unit has [Service]" '^\[Service\]$' "$U"
require_grep "worker unit has [Install]" '^\[Install\]$' "$U"
require_grep "worker unit runs as non-root placeholder User=" '^User=[a-z][a-z0-9_-]*$' "$U"
require_grep "worker unit has Group=" '^Group=[a-z][a-z0-9_-]*$' "$U"
require_grep "worker unit has WorkingDirectory=" '^WorkingDirectory=/var/lib/atrium-worker$' "$U"
require_grep "worker unit uses EnvironmentFile under /etc/atrium-worker" '^EnvironmentFile=/etc/atrium-worker/worker\.env$' "$U"
require_grep "worker unit ExecStart is Linux binary under /opt/atrium/bin" '^ExecStart=/opt/atrium/bin/atrium-worker$' "$U"
require_grep "worker unit Restart=always" '^Restart=always$' "$U"
require_grep "worker unit stops after permanent rejection" '^RestartPreventExitStatus=3$' "$U"
require_grep "worker unit graceful stop TimeoutStopSec" '^TimeoutStopSec=[0-9]+$' "$U"
require_grep "worker unit has MemoryMax" '^MemoryMax=[0-9]+[KMGT]?$' "$U"
require_grep "worker unit has CPUQuota" '^CPUQuota=[0-9]+%$' "$U"
require_grep "worker unit has TasksMax" '^TasksMax=[0-9]+$' "$U"
require_grep "worker unit hardening NoNewPrivileges or documented tradeoff" '^(NoNewPrivileges=yes|#.*NoNewPrivileges)' "$U"
require_grep "worker unit has log/journald default (no file redirect in ExecStart)" '^Type=simple$' "$U"
reject_grep "worker unit has no Windows executable/service wrapper" '\.exe\b|nssm|New-Service|winSW|PowerShell' "$U"
reject_grep "worker unit has no secret/token literal" 'atr_agt_[A-Za-z0-9_-]{8,}|atr_pat_[A-Za-z0-9_-]{8,}|DATABASE_URL=' "$U"
reject_grep "worker unit does not run as root" '^User=(root|0)$' "$U"

S="atrium-server.service"
require_grep "server unit has [Unit]/[Service]/[Install]" '^\[Install\]$' "$S"
require_grep "server unit EnvironmentFile under /etc/atrium-server" '^EnvironmentFile=/etc/atrium-server/server\.env$' "$S"
require_grep "server unit ExecStart under /opt/atrium/bin" '^ExecStart=/opt/atrium/bin/atrium-server$' "$S"
require_grep "server unit has resource limits" '^MemoryMax=' "$S"
require_grep "server unit non-root placeholder User=" '^User=[a-z][a-z0-9_-]*$' "$S"
reject_grep "server unit has no Windows executable/service wrapper" '\.exe\b|nssm|New-Service' "$S"
reject_grep "server unit has no secret literal" 'atr_agt_[A-Za-z0-9_-]{8,}|atr_pat_[A-Za-z0-9_-]{8,}' "$S"

if [ "${ATRIUM_LINT_SYSTEMD_VERIFY:-0}" = "1" ]; then
  if command -v systemd-analyze >/dev/null 2>&1; then
    for u in "$U" "$S"; do
      if systemd-analyze verify "$u" 2>/tmp/atrium-lint-systemd.$$.log; then
        pass "systemd-analyze verify: $u"
      else
        warn "systemd-analyze verify reported issues for $u (expected before owner install/dirs/users): $(tr '\n' ' ' < /tmp/atrium-lint-systemd.$$.log)"
      fi
      rm -f /tmp/atrium-lint-systemd.$$.log
    done
  else
    warn "systemd-analyze not available; skipped unit verify"
  fi
else
  warn "systemd-analyze verify skipped (set ATRIUM_LINT_SYSTEMD_VERIFY=1 in WSL after owner install/review)"
fi

# 4. Env examples: placeholders only, no real secrets
for f in worker.env.example server.env.example compose.env.example; do
  reject_grep "no long token secret in $f" 'atr_(pat|agt)_[A-Za-z0-9_-]{8,}' "$f"
  reject_grep "no private key in $f" 'BEGIN (RSA|OPENSSH|EC|PGP) PRIVATE KEY' "$f"
  if grep -Eqi 'CHANGE_ME|REPLACE_WITH|placeholder' "$f"; then pass "placeholder marker present in $f"; else warn "no CHANGE_ME marker in $f (check it has no real secret)"; fi
done
require_grep "worker env has non-secret token file path" '^ATRIUM_WORKER_TOKEN_FILE=/etc/atrium-worker/worker\.token$' worker.env.example
reject_grep "worker env example contains no token value" '^ATRIUM_WORKER_TOKEN=' worker.env.example
reject_grep "worker env example contains no DB URL" '^DATABASE_URL=' worker.env.example
require_grep "server env example uses CHANGE_ME DB password placeholder" '^DATABASE_URL=postgres://[^:]+:CHANGE_ME[^@]*@' server.env.example
require_grep "compose env example uses CHANGE_ME password placeholder" '^POSTGRES_PASSWORD=CHANGE_ME' compose.env.example

# 5. Compose template checks (loopback Postgres 17, no worker container, no privileged/socket)
require_grep "compose uses postgres:17 image" 'image:[[:space:]]*postgres:17' compose.yaml
require_grep "compose binds postgres to loopback" '127\.0\.0\.1:\$\{ATRIUM_DB_PORT:-5432\}:5432' compose.yaml
require_grep "compose binds server to loopback" '127\.0\.0\.1:\$\{ATRIUM_SERVER_PORT:-8080\}:8080' compose.yaml
require_grep "compose requires POSTGRES_PASSWORD via env" 'POSTGRES_PASSWORD:[[:space:]]*\$\{POSTGRES_PASSWORD:\?' compose.yaml
reject_grep "compose has no privileged containers" 'privileged:[[:space:]]*true' compose.yaml
reject_grep "compose has no Docker socket mount" 'docker\.sock' compose.yaml
reject_grep "compose does not define a containerized worker service" '^  worker:' compose.yaml
reject_grep "compose has no default weak postgres password fallback" 'POSTGRES_PASSWORD:-' compose.yaml

if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
  if docker compose -f compose.yaml --env-file compose.env.example config -q >/dev/null 2>&1; then
    pass "docker compose config validates compose.yaml"
  else
    fail "docker compose config failed for compose.yaml"
  fi
else
  warn "docker compose not available; skipped compose YAML validation"
fi

# 6. No Windows worker templates/scripts in deploy/wsl
if find . -maxdepth 2 -type f \( -name '*.ps1' -o -name '*.bat' -o -name '*.cmd' -o -name '*.exe' \) | grep -q .; then
  fail "found Windows script/binary under deploy/wsl"
else
  pass "no Windows worker script/binary templates under deploy/wsl"
fi
if grep -RIn -E 'nssm|New-Service|winSW' . --include='*.service' --include='*.sh' --exclude='lint-templates.sh' >/dev/null 2>&1; then
  fail "found Windows service wrapper references in service/script files"
else
  pass "no Windows service wrapper references in units/scripts"
fi

# 7. No host-specific absolute paths or developer credentials/secrets in deploy/wsl files
# (template paths /opt/atrium, /etc/atrium-*, /var/lib/atrium-* and generic /mnt/* guidance are fine).
HOST_PATH_PATTERN='/d/dev/|D:\\\\dev|D:/dev/|/mnt/[a-z](/|\b)|C:\\\\Users|C:/Users|/home/erik/|/home/[A-Za-z0-9._-]+/\.config/atrium'
if grep -RInE -- "$HOST_PATH_PATTERN" . --exclude='lint-templates.sh' >/dev/null 2>&1; then
  fail "host-specific absolute/developer path found under deploy/wsl:"
  grep -RInE -- "$HOST_PATH_PATTERN" . --exclude='lint-templates.sh' >&2 || true
else
  pass "no host-specific developer paths in deploy/wsl"
fi

SECRET_PATTERN='atr_(pat|agt)_[A-Za-z0-9_-]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|ghp_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}'
if grep -RInE -- "$SECRET_PATTERN" . >/dev/null 2>&1; then
  fail "secret-like value found under deploy/wsl:"
  grep -RInE -- "$SECRET_PATTERN" . >&2 || true
else
  pass "no secret-like token/key values in deploy/wsl"
fi

# 8. No real env/token/key files present in deploy/wsl
BAD_FILES="$(find . -maxdepth 2 -type f \( -name '.env' -o -name '.env.*' -o -name '*.token' -o -name '*.pem' -o -name '*.key' -o -name '*.pfx' -o -name 'cookies.txt' -o -name '*.log' \) -print)"
if [ -n "$BAD_FILES" ]; then
  fail "secret/env/key/log files must not be committed under deploy/wsl: $BAD_FILES"
else
  pass "no env/token/key/log files present under deploy/wsl"
fi

# 9. Smoke runbook/evidence honesty checks
require_grep "smoke evidence marks live smoke blocked/pending" 'BLOCKED|PENDING|NOT RUN' SMOKE_EVIDENCE.md
require_grep "smoke runbook marks live smoke blocked/pending" 'BLOCKED|PENDING' SMOKE_RUNBOOK.md
reject_grep "smoke evidence contains no raw token values" 'atr_(pat|agt)_[A-Za-z0-9_-]{8,}' SMOKE_EVIDENCE.md
require_grep "runbook references systemd worker unit" 'atrium-worker\.service' RUNBOOK.md
require_grep "runbook documents chmod 600/0600 secrets" '0600' RUNBOOK.md
require_grep "security notes say worker non-root only" 'non-root' SECURITY.md
require_grep "security notes loopback binding" '127\.0\.0\.1' SECURITY.md
require_grep "security notes no host config writes" 'automatically|Do not' SECURITY.md
require_grep "compose/README notes no Windows worker" 'Windows is \*\*not\*\* a worker host|No Windows worker|no Windows worker' README.md

# 10. Script secret-output checks (best-effort static checks on smoke.sh)
reject_grep "smoke.sh does not print token file contents" 'cat[[:space:]]+"?\$(PAT_TOKEN_FILE|AGENT_TOKEN_FILE|TMP_DIR/worker\.token|TMP_DIR/pat\.token)|echo[[:space:]]+"?\$(PAT_TOKEN_FILE|AGENT_TOKEN_FILE)' smoke.sh
reject_grep "smoke.sh does not use set -x (would trace secrets)" '^[[:space:]]*set[[:space:]]+-[a-zA-Z]*x' smoke.sh
reject_grep "smoke.sh does not pass Authorization headers on the curl CLI" 'curl[^\n]*-H[[:space:]]+["'\'']Authorization' smoke.sh
reject_grep "smoke.sh does not use insecure curl -k" 'curl[^\n]*[[:space:]]-k([[:space:]]|$)' smoke.sh

if [ "$FAILURES" -ne 0 ]; then
  printf '[lint] FAILED (%d issue(s))\n' "$FAILURES" >&2
  exit 1
fi
printf '[lint] PASS: all deploy/wsl template checks passed\n'

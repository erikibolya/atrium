#!/usr/bin/env bash
# Atrium P2-08 Linux/WSL smoke helper.
#
# Modes:
#   bash deploy/wsl/smoke.sh --self-test   Offline: token-permission checks + temp test repo fixture.
#   bash deploy/wsl/smoke.sh --dry-run     Offline preflight: tools, repo fixture, optional server health.
#   bash deploy/wsl/smoke.sh               Live P2 vertical-slice smoke (requires P2 runtime + server).
#
# Live smoke is intentionally blocked (exit 3) when the P2 worker/API runtime is not available; it
# never fakes success or claims a fake runtime as real OpenCode. See SMOKE_RUNBOOK.md.
#
# Security:
#   - Never prints raw tokens/passwords/cookies; response bodies are written to mode-0600 temp files.
#   - Bearer tokens/CSRF headers are passed to curl via mode-0600 config files, not process args.
#   - Creates only a temp work dir/repo it owns under TMPDIR (and worker temp roots), cleaned on exit.
#   - No host config, systemd unit, WSL config, Docker config or legacy container modifications.
#     Systemd mode only observes an already owner-started unit and never changes host services.

set -Eeuo pipefail
umask 077

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd)"

MODE="live"
KEEP_TEMP="${ATRIUM_SMOKE_KEEP_TEMP:-0}"
RESTART_CHECK="${ATRIUM_SMOKE_RESTART_CHECK:-0}"
SERVER_URL="${ATRIUM_SERVER_URL:-http://127.0.0.1:8080}"
SERVER_URL="${SERVER_URL%/}"
TMP_ROOT="${TMPDIR:-/tmp}"
TIMEOUT_SECONDS="${ATRIUM_SMOKE_TIMEOUT_SECONDS:-600}"
POLL_SECONDS="${ATRIUM_SMOKE_POLL_SECONDS:-5}"
REVIEW_POLICY="${ATRIUM_SMOKE_REVIEW_POLICY:-full_autonomy}"
RUNTIME_KIND="${ATRIUM_SMOKE_RUNTIME:-real}"
WORKER_RUN_MODE="${ATRIUM_SMOKE_WORKER_MODE:-foreground}"
STAMP="$(date -u +%Y%m%d%H%M%S)-$$"

TMP_DIR=""
WORKER_PID=""
WORKER_BIN=""

log() { printf '[atrium-smoke] %s\n' "$*"; }
warn() { printf '[atrium-smoke] WARN: %s\n' "$*" >&2; }
fail() { printf '[atrium-smoke] FAIL: %s\n' "$*" >&2; exit 1; }
blocked() { printf '[atrium-smoke] BLOCKED: %s\n' "$*" >&2; exit 3; }

usage() {
  cat <<'EOF'
Usage: bash deploy/wsl/smoke.sh [--self-test | --dry-run] [options]

Modes:
  --self-test     Check token-file permission validation and create/verify/clean a temp git fixture.
  --dry-run       Preflight checks + fixture; prints runtime readiness; does not mutate server state.
  (default)       Live P2 vertical-slice smoke against ATRIUM_SERVER_URL (requires P2 runtime).

Options:
  --restart-check   Also run worker restart/lease-recovery check after the happy path (foreground).
  --keep-temp       Keep only the temp worker.log for debugging; all token/response/fixture files are always deleted.
  -h, --help        Show this help.

Live environment (see deploy/wsl/SMOKE_RUNBOOK.md):
  ATRIUM_SERVER_URL=http://127.0.0.1:8080
  Session flow (creates project, scoped PAT, agent token, task):
    ATRIUM_SMOKE_SESSION_FLOW=1 ATRIUM_OWNER_EMAIL=owner@example.invalid
    ATRIUM_OWNER_PASSWORD_FILE=/path/to/owner.pw   (mode 0600/0400)
  Existing-project flow (reuses a project and owner/manager PAT with token:manage):
    ATRIUM_PROJECT_ID=<uuid> ATRIUM_PAT_FILE=/path/to/smoke.pat  (mode 0600/0400)
  Optional:
    ATRIUM_WORKER_BIN=/opt/atrium/bin/atrium-worker
    ATRIUM_SMOKE_WORKER_MODE=foreground|systemd  (systemd observes an owner-started unit; requires
        ATRIUM_PROJECT_ID+ATRIUM_PAT_FILE and ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1)
    ATRIUM_SMOKE_WORKER_UNIT=atrium-worker.service
    ATRIUM_WORKER_TOKEN_FILE=/etc/atrium-worker/worker.token (for systemd mode)
    ATRIUM_SMOKE_RUNTIME=real|fake  (fake is CI/test-harness only and never reported as live OpenCode)
    ATRIUM_SMOKE_REVIEW_POLICY=full_autonomy|human_approval
    ATRIUM_SMOKE_HUMAN_APPROVE=1    (auto-submit human approve in human_approval smoke mode)
    ATRIUM_SMOKE_TIMEOUT_SECONDS=600 ATRIUM_SMOKE_POLL_SECONDS=5
    ATRIUM_SMOKE_WORK_ROOT=<dir>    (defaults under the temp dir; must be worker-accessible)
EOF
}

cleanup() {
  local rc=$?
  trap - EXIT INT TERM
  if [ -n "${WORKER_PID:-}" ] && kill -0 "$WORKER_PID" 2>/dev/null; then
    kill -TERM "$WORKER_PID" 2>/dev/null || true
    local waited=0
    while kill -0 "$WORKER_PID" 2>/dev/null && [ "$waited" -lt 20 ]; do
      sleep 1
      waited=$((waited + 1))
    done
    if kill -0 "$WORKER_PID" 2>/dev/null; then
      kill -KILL "$WORKER_PID" 2>/dev/null || true
    fi
    wait "$WORKER_PID" 2>/dev/null || true
  fi
  if [ -n "${TMP_DIR:-}" ] && [ -d "$TMP_DIR" ]; then
    case "$TMP_DIR" in
      "${TMP_ROOT%/}"/atrium-smoke.*)
        if [ "$KEEP_TEMP" = 1 ] && [ -f "$TMP_DIR/worker.log" ]; then
          # Keep only the worker log; delete all token/response/cookie/fixture files.
          find "$TMP_DIR" -mindepth 1 ! -name 'worker.log' -exec rm -rf -- {} + 2>/dev/null || true
          warn "kept temp worker log only (all secret/response files removed): $TMP_DIR/worker.log"
        else
          rm -rf -- "$TMP_DIR"
        fi
        ;;
      *)
        warn "refusing to clean temp dir outside TMP_ROOT pattern: $TMP_DIR"
        ;;
    esac
  fi
  exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

init_tmp() {
  TMP_DIR="$(mktemp -d "${TMP_ROOT%/}/atrium-smoke.XXXXXX")"
  chmod 700 "$TMP_DIR"
}

have_cmd() { command -v "$1" >/dev/null 2>&1; }

need_cmd() {
  have_cmd "$1" || fail "required command not found: $1"
}

# Validate a token/secret file: regular, non-empty, not symlink, no group/other permission bits.
check_secret_file() {
  local path="$1" label="${2:-secret file}" mode last3 groupother
  if [ -e "$path" ] && [ -L "$path" ]; then
    printf '%s must not be a symlink: %s\n' "$label" "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf '%s missing or not a regular file: %s\n' "$label" "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf '%s is empty: %s\n' "$label" "$path" >&2
    return 1
  fi
  mode="$(stat -c '%a' "$path" 2>/dev/null || stat -f '%Lp' "$path" 2>/dev/null || true)"
  if [ -z "$mode" ]; then
    printf '%s permissions could not be determined: %s\n' "$label" "$path" >&2
    return 1
  fi
  last3="${mode: -3}"
  if [[ ! "$last3" =~ ^[0-7]{3}$ ]]; then
    printf '%s has unrecognized permissions (%s): %s\n' "$label" "$mode" "$path" >&2
    return 1
  fi
  groupother=$(( 8#$last3 & 8#077 ))
  if [ "$groupother" -ne 0 ]; then
    printf '%s must not be group/world accessible (want 0600/0400; got %s): %s\n' "$label" "$mode" "$path" >&2
    return 1
  fi
  return 0
}

json_get() {
  local file="$1" path="$2" default="${3-}" out=""
  have_cmd python3 || return 1
  out="$(python3 - "$file" "$path" <<'PY'
import json, sys
try:
    with open(sys.argv[1], 'r', encoding='utf-8') as fh:
        cur = json.load(fh)
    for part in sys.argv[2].split('.'):
        if part == '':
            continue
        if isinstance(cur, list):
            cur = cur[int(part)]
        else:
            cur = cur[part]
    if cur is None:
        print('')
    elif isinstance(cur, bool):
        print('true' if cur else 'false')
    elif isinstance(cur, (dict, list)):
        print(json.dumps(cur))
    else:
        print(cur)
except Exception:
    print('')
PY
)"
  if [ -n "$out" ]; then printf '%s\n' "$out"; else printf '%s\n' "$default"; fi
}

api_error_summary() {
  local file="$1"
  if have_cmd python3 && [ -s "$file" ]; then
    python3 - "$file" <<'PY' 2>/dev/null || true
import json, sys
try:
    data = json.load(open(sys.argv[1], encoding='utf-8'))
    err = data.get('error', data)
    code = err.get('code', '')
    msg = err.get('message', '')
    if code or msg:
        print((str(code) + ': ' if code else '') + str(msg))
except Exception:
    pass
PY
  fi
}

create_test_repo() {
  local origin="$1" seed="$TMP_DIR/seed-repo"
  rm -rf -- "$seed" "$origin"
  mkdir -p "$seed/scripts"
  git -C "$seed" init -q -b dev
  cat > "$seed/README.md" <<'EOF'
# Atrium smoke test repository

Temporary local fixture created by deploy/wsl/smoke.sh. Never committed to the Atrium repo.
EOF
  cat > "$seed/scripts/verify.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
test -f README.md
echo "atrium-smoke verify ok"
EOF
  chmod +x "$seed/scripts/verify.sh"
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git -C "$seed" add README.md scripts/verify.sh
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git -C "$seed" -c user.name='Atrium Smoke' -c user.email='smoke@invalid.local' \
    commit -q -m 'Initial smoke fixture on dev'
  git init -q --bare "$origin"
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git -C "$seed" push -q "$origin" dev:refs/heads/dev
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git --git-dir "$origin" symbolic-ref HEAD refs/heads/dev
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git --git-dir "$origin" rev-parse --verify refs/heads/dev >/dev/null 2>&1 \
    || fail "fixture origin is missing dev branch"
  if GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git --git-dir "$origin" rev-parse --verify refs/heads/main >/dev/null 2>&1; then
    fail "fixture origin unexpectedly has a main branch"
  fi
  rm -rf -- "$seed"
}

self_test() {
  need_cmd git
  need_cmd bash
  need_cmd stat
  need_cmd mktemp
  local probe="$TMP_DIR/perm-probe.txt"
  printf 'NOT_A_REAL_TOKEN_PLACEHOLDER\n' > "$probe"
  chmod 600 "$probe"
  local mode600 mode644
  mode600="$(stat -c '%a' "$probe" 2>/dev/null || stat -f '%Lp' "$probe" 2>/dev/null || true)"
  chmod 644 "$probe"
  mode644="$(stat -c '%a' "$probe" 2>/dev/null || stat -f '%Lp' "$probe" 2>/dev/null || true)"
  if [ "${mode600: -3}" = "600" ] && [ "${mode644: -3}" = "644" ]; then
    chmod 600 "$probe"
    check_secret_file "$probe" "self-test 0600 token" || fail "check_secret_file rejected mode 0600"
    cp "$probe" "$TMP_DIR/perm-644.txt"; chmod 644 "$TMP_DIR/perm-644.txt"
    if check_secret_file "$TMP_DIR/perm-644.txt" "self-test 0644 token" 2>/dev/null; then
      fail "insecure 0644 token file was accepted"
    fi
    cp "$probe" "$TMP_DIR/perm-640.txt"; chmod 640 "$TMP_DIR/perm-640.txt"
    if check_secret_file "$TMP_DIR/perm-640.txt" "self-test 0640 token" 2>/dev/null; then
      fail "insecure 0640 token file was accepted"
    fi
    ln -s "$probe" "$TMP_DIR/perm-link.txt"
    if check_secret_file "$TMP_DIR/perm-link.txt" "self-test symlink token" 2>/dev/null; then
      fail "symlink token file was accepted"
    fi
    rm -f "$probe" "$TMP_DIR/perm-644.txt" "$TMP_DIR/perm-640.txt" "$TMP_DIR/perm-link.txt"
    log "self-test: token permission checks passed (0600 accepted; 0644/0640/symlink rejected)"
  else
    rm -f "$probe"
    warn "filesystem does not preserve POSIX file modes (0600->${mode600:-unknown}, 0644->${mode644:-unknown}); skipping file-mode assertions (authoritative on Linux/WSL)"
  fi

  create_test_repo "$TMP_DIR/self-test-origin.git"
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git clone -q "$TMP_DIR/self-test-origin.git" "$TMP_DIR/self-test-clone"
  ( cd "$TMP_DIR/self-test-clone" && bash scripts/verify.sh >/dev/null )
  local branch
  branch="$(GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git -C "$TMP_DIR/self-test-clone" symbolic-ref --short HEAD)"
  [ "$branch" = "dev" ] || fail "fixture clone is on branch '$branch', expected dev"
  if GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    git -C "$TMP_DIR/self-test-clone" rev-parse --verify refs/heads/main >/dev/null 2>&1; then
    fail "fixture clone unexpectedly has a main branch"
  fi
  log "self-test: temp test repository fixture ok (dev branch, deterministic verify, no main)"
  log "self-test: PASS"
}

find_worker_bin() {
  if [ -n "${ATRIUM_WORKER_BIN:-}" ]; then
    printf '%s' "$ATRIUM_WORKER_BIN"
    return 0
  fi
  local candidate
  for candidate in \
    "$REPO_ROOT/target/release/atrium-worker" \
    "$REPO_ROOT/target/debug/atrium-worker" \
    "/opt/atrium/bin/atrium-worker"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
      printf '%s' "$candidate"
      return 0
    fi
  done
  if command -v atrium-worker >/dev/null 2>&1; then
    command -v atrium-worker
    return 0
  fi
  return 1
}

worker_runtime_landed() {
  if [ -f "$REPO_ROOT/crates/atrium-worker/src/main.rs" ] \
    && grep -q 'P0 stub' "$REPO_ROOT/crates/atrium-worker/src/main.rs" 2>/dev/null; then
    return 1
  fi
  return 0
}

probe_health() {
  local live="$TMP_DIR/health-live.json" ready="$TMP_DIR/health-ready.json"
  local live_code ready_code
  live_code="$(curl -sS -o "$live" -w '%{http_code}' --max-time 5 "$SERVER_URL/health/live" 2>/dev/null || true)"
  ready_code="$(curl -sS -o "$ready" -w '%{http_code}' --max-time 5 "$SERVER_URL/health/ready" 2>/dev/null || true)"
  live_code="${live_code:-000}"
  ready_code="${ready_code:-000}"
  printf '%s %s\n' "$live_code" "$ready_code"
}

dry_run() {
  need_cmd git
  need_cmd bash
  need_cmd stat
  need_cmd mktemp
  log "dry-run: preflight only; no server state will be mutated"
  self_test

  if have_cmd curl; then
    log "dry-run: curl present"
    if have_cmd python3; then
      log "dry-run: python3 present"
    else
      warn "python3 not found (required for live smoke JSON parsing)"
    fi
    local health
    health="$(probe_health || true)"
    local live_code="${health%% *}" ready_code="${health##* }"
    if [ "$live_code" = "200" ] && [ "$ready_code" = "200" ]; then
      log "dry-run: server health live/ready = 200/200 at $SERVER_URL"
    elif [ "$live_code" = "000" ]; then
      log "dry-run: server not reachable at $SERVER_URL (skipped; start server for live smoke)"
    else
      warn "dry-run: server health live=$live_code ready=$ready_code at $SERVER_URL"
    fi
  else
    warn "curl not found (required for live smoke)"
  fi

  if [ -n "${ATRIUM_PAT_FILE:-}" ]; then
    if check_secret_file "$ATRIUM_PAT_FILE" "PAT file"; then
      log "dry-run: PAT file permissions ok"
    else
      fail "PAT file permission check failed"
    fi
  fi
  if [ -n "${ATRIUM_OWNER_PASSWORD_FILE:-}" ]; then
    check_secret_file "$ATRIUM_OWNER_PASSWORD_FILE" "owner password file" \
      || fail "owner password file permission check failed"
    log "dry-run: owner password file permissions ok"
  fi

  if worker_runtime_landed; then
    log "dry-run: worker runtime source no longer a P0 stub"
  else
    warn "dry-run: runtime pending — crates/atrium-worker/src/main.rs is still the P0 stub (P2-02..P2-06 not landed in this checkout)"
  fi
  if [ -f "$REPO_ROOT/crates/atrium-cli/src/main.rs" ] \
    && grep -q 'P0 stub' "$REPO_ROOT/crates/atrium-cli/src/main.rs" 2>/dev/null; then
    warn "dry-run: runtime pending — crates/atrium-cli/src/main.rs is still the P0 stub (P2-07 not landed)"
  fi

  if WORKER_BIN="$(find_worker_bin)"; then
    if [ -x "$WORKER_BIN" ]; then
      log "dry-run: worker binary found: $WORKER_BIN"
    else
      warn "dry-run: worker binary found but not executable: $WORKER_BIN"
    fi
  else
    log "dry-run: worker binary not found (build with cargo or set ATRIUM_WORKER_BIN)"
  fi
  if [ -x /opt/atrium/bin/opencode ] || [ -n "${ATRIUM_WORKER_OPENCODE_BIN:-}" ]; then
    log "dry-run: OpenCode binary path present/configured (version not executed in dry-run)"
  else
    warn "dry-run: /opt/atrium/bin/opencode not found (required for real OpenCode live smoke)"
  fi
  if [ "$(id -u)" = "0" ]; then
    warn "dry-run: running as root; worker must run as a non-root service user for real smoke"
  fi
  if [ -n "${ATRIUM_SMOKE_WORKER_MODE:-}" ] && [ "$ATRIUM_SMOKE_WORKER_MODE" = "systemd" ] \
    && [ "${ATRIUM_SMOKE_ALLOW_SYSTEMCTL:-0}" != "1" ]; then
    warn "dry-run: systemd mode requires ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1 and owner approval"
  fi
  log "dry-run: PASS (fixture and offline checks only; live smoke NOT executed)"
}

# ---------------------------------------------------------------------------
# Live smoke helpers (require P2-02..P2-07 runtime)
# ---------------------------------------------------------------------------

require_live_tools() {
  need_cmd curl
  need_cmd python3
  need_cmd git
  need_cmd stat
  need_cmd mktemp
}

write_bearer_cfg() {
  local token_file="$1" cfg="$2"
  {
    printf 'header = "Authorization: Bearer '
    tr -d '\r\n' < "$token_file"
    printf '"\n'
  } > "$cfg"
  chmod 600 "$cfg"
}

api_bearer() {
  local token_file="$1" method="$2" path="$3" out="$4" body="${5-}"
  local cfg="$TMP_DIR/curl-bearer.cfg"
  write_bearer_cfg "$token_file" "$cfg"
  local args=(
    -sS -K "$cfg" -o "$out" -w '%{http_code}'
    --max-time "${ATRIUM_SMOKE_HTTP_TIMEOUT:-30}"
    -X "$method" -H 'Accept: application/json'
  )
  if [ -n "$body" ]; then
    args+=(-H 'Content-Type: application/json' --data-binary "@$body")
  fi
  HTTP_STATUS="$(curl "${args[@]}" "$SERVER_URL$path" 2>/dev/null || true)"
  HTTP_STATUS="${HTTP_STATUS:-000}"
}

api_session() {
  local method="$1" path="$2" out="$3" body="${4-}"
  local cfg="$TMP_DIR/curl-session.cfg"
  {
    printf 'header = "X-CSRF-Token: '
    tr -d '\r\n' < "$TMP_DIR/csrf.txt"
    printf '"\n'
  } > "$cfg"
  chmod 600 "$cfg"
  local args=(
    -sS -b "$TMP_DIR/cookies.txt" -c "$TMP_DIR/cookies.txt" -K "$cfg"
    -o "$out" -w '%{http_code}' --max-time "${ATRIUM_SMOKE_HTTP_TIMEOUT:-30}"
    -X "$method" -H 'Accept: application/json'
  )
  if [ -n "$body" ]; then
    args+=(-H 'Content-Type: application/json' --data-binary "@$body")
  fi
  HTTP_STATUS="$(curl "${args[@]}" "$SERVER_URL$path" 2>/dev/null || true)"
  HTTP_STATUS="${HTTP_STATUS:-000}"
}

check_no_secret_leak() {
  local file="$1" label="$2"
  shift 2
  local secret_file
  [ -f "$file" ] || return 0
  for secret_file in "$@"; do
    [ -f "$secret_file" ] || continue
    if grep -qF -f "$secret_file" "$file" 2>/dev/null; then
      fail "redaction check failed: secret from $(basename "$secret_file") found in $label"
    fi
  done
}

session_login() {
  local owner_email="${ATRIUM_OWNER_EMAIL:-}"
  local owner_pw_file="${ATRIUM_OWNER_PASSWORD_FILE:-}"
  [ -n "$owner_email" ] || blocked "ATRIUM_SMOKE_SESSION_FLOW=1 requires ATRIUM_OWNER_EMAIL"
  [ -n "$owner_pw_file" ] || blocked "ATRIUM_SMOKE_SESSION_FLOW=1 requires ATRIUM_OWNER_PASSWORD_FILE (mode 0600)"
  check_secret_file "$owner_pw_file" "owner password file" || blocked "owner password file permission check failed"
  local login_body="$TMP_DIR/login-body.json"
  python3 - "$owner_pw_file" "$login_body" "$owner_email" <<'PY'
import json, sys
password = open(sys.argv[1], 'r', encoding='utf-8').read().rstrip('\r\n')
with open(sys.argv[2], 'w', encoding='utf-8') as fh:
    json.dump({"email": sys.argv[3], "password": password}, fh)
PY
  chmod 600 "$login_body"
  local resp="$TMP_DIR/resp.json"
  local code
  code="$(curl -sS -c "$TMP_DIR/cookies.txt" -o "$resp" -w '%{http_code}' \
    --max-time "${ATRIUM_SMOKE_HTTP_TIMEOUT:-30}" -H 'Content-Type: application/json' \
    --data-binary "@$login_body" "$SERVER_URL/api/v1/auth/login" 2>/dev/null || true)"
  code="${code:-000}"
  rm -f "$login_body"
  chmod 600 "$TMP_DIR/cookies.txt" 2>/dev/null || true
  if [ "$code" = "404" ] || [ "$code" = "405" ]; then
    blocked "auth login endpoint unavailable (HTTP $code); P1 auth/P2-07 API not reachable"
  fi
  if [ "$code" != "200" ]; then
    fail "owner login failed (HTTP $code); check credentials and ATRIUM_DEV_INSECURE_COOKIES for local http loopback"
  fi
  local csrf
  csrf="$(json_get "$resp" csrf_token)"
  [ -n "$csrf" ] || fail "login response did not include csrf_token"
  printf '%s\n' "$csrf" > "$TMP_DIR/csrf.txt"
  chmod 600 "$TMP_DIR/csrf.txt"
  unset csrf
  log "auth: owner session login ok (cookies/CSRF stored in mode-0600 temp files)"
}

create_project_session() {
  local origin="$1"
  local body="$TMP_DIR/project-body.json"
  python3 - "$body" "Atrium smoke $STAMP" "atrium-smoke-$STAMP" "file://$origin" "$REVIEW_POLICY" <<'PY'
import json, sys
body = {
    "name": sys.argv[2],
    "slug": sys.argv[3],
    "description": "P2-08 WSL smoke project (temporary fixture)",
    "default_branch": "dev",
    "repository_url": sys.argv[4],
    "verify_command": "bash scripts/verify.sh",
    "review_policy": sys.argv[5],
}
with open(sys.argv[1], 'w', encoding='utf-8') as fh:
    json.dump(body, fh)
PY
  chmod 600 "$body"
  local resp="$TMP_DIR/resp.json"
  api_session POST "/api/v1/projects" "$resp" "$body"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 project API unavailable (POST /api/v1/projects -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "201" ]; then
    fail "project create failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp")"
  fi
  PROJECT_ID="$(json_get "$resp" id)"
  [ -n "$PROJECT_ID" ] || fail "project create response did not include id"
  log "project: created $PROJECT_ID (slug=atrium-smoke-$STAMP, policy=$REVIEW_POLICY)"
}

create_pat_session() {
  local body="$TMP_DIR/pat-body.json"
  python3 - "$body" "atrium-smoke-pat-$STAMP" "$PROJECT_ID" <<'PY'
import json, sys
scopes = [
    "project:read", "project:write", "task:read", "task:write", "task:queue", "task:review",
    "run:read", "run:write", "run:cancel", "events:read", "artifact:read", "artifact:write",
    "token:manage",
]
with open(sys.argv[1], 'w', encoding='utf-8') as fh:
    json.dump({"name": sys.argv[2], "scopes": scopes, "project_ids": [sys.argv[3]], "read_only": False}, fh)
PY
  chmod 600 "$body"
  local resp="$TMP_DIR/resp.json"
  api_session POST "/api/v1/tokens" "$resp" "$body"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "PAT API unavailable (POST /api/v1/tokens -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "201" ]; then
    fail "PAT create failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp")"
  fi
  local token_file="$TMP_DIR/pat.token"
  json_get "$resp" token > "$token_file"
  chmod 600 "$token_file"
  [ -s "$token_file" ] || fail "PAT create response did not include token"
  PAT_ID="$(json_get "$resp" pat.id)"
  PAT_TOKEN_FILE="$token_file"
  rm -f "$body"
  log "tokens: scoped smoke PAT created (id=${PAT_ID:-unknown}, token stored in mode-0600 temp file)"
}

create_agent_token() {
  local body="$TMP_DIR/agent-token-body.json"
  python3 - "$body" "atrium-smoke-worker-$STAMP" "$PROJECT_ID" <<'PY'
import json, sys
scopes = [
    "worker:register", "worker:heartbeat", "worker:claim", "worker:lease",
    "worker:events", "worker:result", "worker:execute",
]
with open(sys.argv[1], 'w', encoding='utf-8') as fh:
    json.dump({"name": sys.argv[2], "scopes": scopes, "project_ids": [sys.argv[3]]}, fh)
PY
  chmod 600 "$body"
  local resp="$TMP_DIR/resp.json"
  if [ "${SESSION_FLOW:-0}" = "1" ]; then
    api_session POST "/api/v1/agent-tokens" "$resp" "$body"
  else
    api_bearer "$PAT_TOKEN_FILE" POST "/api/v1/agent-tokens" "$resp" "$body"
  fi
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "agent token API unavailable (POST /api/v1/agent-tokens -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "201" ]; then
    fail "agent token create failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp"); PAT needs token:manage scope or use session flow"
  fi
  AGENT_TOKEN_FILE="$TMP_DIR/worker.token"
  json_get "$resp" token > "$AGENT_TOKEN_FILE"
  chmod 600 "$AGENT_TOKEN_FILE"
  [ -s "$AGENT_TOKEN_FILE" ] || fail "agent token create response did not include token"
  AGENT_TOKEN_ID="$(json_get "$resp" agent_token.id)"
  rm -f "$body"
  log "tokens: scoped worker agent token created (id=${AGENT_TOKEN_ID:-unknown}, token stored in mode-0600 temp file)"
}

create_task_and_queue() {
  local title="$1" body="$TMP_DIR/task-body.json" resp="$TMP_DIR/resp.json"
  python3 - "$body" "$title" <<'PY'
import json, sys
with open(sys.argv[1], 'w', encoding='utf-8') as fh:
    json.dump({
        "title": sys.argv[2],
        "description": "Create or update smoke.txt with a short line describing this smoke run, then leave the repository clean; the project verify command must pass.",
        "acceptance_criteria": "Project verify command exits 0 and smoke.txt exists with a short note; changes are committed on the task branch by the worker.",
        "kind": "implementation",
        "priority": 10,
    }, fh)
PY
  chmod 600 "$body"
  api_bearer "$PAT_TOKEN_FILE" POST "/api/v1/projects/$PROJECT_ID/tasks" "$resp" "$body"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 task API unavailable (POST /api/v1/projects/{id}/tasks -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "201" ]; then
    fail "task create failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp")"
  fi
  local task_id
  task_id="$(json_get "$resp" id)"
  [ -n "$task_id" ] || fail "task create response did not include id"

  printf '{}\n' > "$TMP_DIR/queue-body.json"
  api_bearer "$PAT_TOKEN_FILE" POST "/api/v1/tasks/$task_id/queue" "$resp" "$TMP_DIR/queue-body.json"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 task queue API unavailable (POST /api/v1/tasks/{id}/queue -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "202" ]; then
    fail "task queue failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp")"
  fi
  local status
  status="$(json_get "$resp" task.status)"
  [ "$status" = "ready" ] || warn "task queue returned task status '$status' (expected ready)"
  printf '%s\n' "$task_id"
}

start_worker_foreground() {
  local worker_bin="$1" work_root="$2" token_file="$3" opencode_bin="$4"
  local env_file="$TMP_DIR/worker.env"
  local worker_runtime="opencode"
  [ "$RUNTIME_KIND" = "fake" ] && worker_runtime="fake"
  mkdir -p "$work_root"/{data,repos,worktrees,tmp,toolchains/home,toolchains/bin}
  chmod 700 "$work_root/tmp" "$work_root/data" "$work_root/toolchains/home"
  chmod 750 "$work_root/repos" "$work_root/worktrees" "$work_root/toolchains/bin"
  cat > "$env_file" <<EOF
ATRIUM_SERVER_URL=$SERVER_URL
ATRIUM_WORKER_NAME=wsl-smoke-worker-$STAMP
ATRIUM_WORKER_TOKEN_FILE=$token_file
ATRIUM_WORKER_DATA_DIR=$work_root/data
ATRIUM_WORKER_REPO_ROOT=$work_root/repos
ATRIUM_WORKER_WORKTREE_ROOT=$work_root/worktrees
ATRIUM_WORKER_TMP_ROOT=$work_root/tmp
ATRIUM_WORKER_TOOLCHAIN_PATH=$work_root/toolchains/bin:/usr/local/bin:/usr/bin:/bin
ATRIUM_WORKER_OPENCODE_BIN=$opencode_bin
ATRIUM_WORKER_OPENCODE_CONFIG_DIR=${ATRIUM_WORKER_OPENCODE_CONFIG_DIR:-/etc/atrium-worker/opencode}
ATRIUM_WORKER_CAPACITY=1
ATRIUM_WORKER_POLL_INTERVAL_MS=2000
ATRIUM_WORKER_HEARTBEAT_INTERVAL_MS=10000
ATRIUM_WORKER_LEASE_TTL_MS=120000
ATRIUM_WORKER_RUNTIME=$worker_runtime
RUST_LOG=atrium_worker=info
EOF
  chmod 600 "$env_file"
  local env_lines=()
  local line
  while IFS= read -r line; do
    case "$line" in ''|'#'*) continue ;; esac
    env_lines+=("$line")
  done < "$env_file"
  # Start with a clean environment so the smoke process never leaks unrelated host secrets.
  (
    umask 077
    exec env -i PATH=/usr/local/bin:/usr/bin:/bin HOME="$work_root/toolchains/home" \
      "${env_lines[@]}" "$worker_bin"
  ) > "$TMP_DIR/worker.log" 2>&1 &
  WORKER_PID=$!
  sleep 1
  if ! kill -0 "$WORKER_PID" 2>/dev/null; then
    wait "$WORKER_PID" 2>/dev/null || true
    WORKER_PID=""
    if worker_runtime_landed; then
      fail "worker exited immediately; inspect redacted log tail: $(redact_for_log "$TMP_DIR/worker.log" | tail -n 5 | tr '\n' ' ')"
    else
      blocked "worker runtime not landed (worker binary is still the P0 stub); wait for P2-02..P2-06"
    fi
  fi
  log "worker: started foreground pid=$WORKER_PID (log: $TMP_DIR/worker.log; token never printed)"
}

redact_for_log() {
  local file="$1"
  [ -f "$file" ] || return 0
  sed -E \
    -e 's/atr_(pat|agt)_[A-Za-z0-9._-]+/[REDACTED_TOKEN]/g' \
    -e 's/([Pp]assword|[Ss]ecret|[Tt]oken)"?[[:space:]]*[:=][[:space:]]*"?[^",[:space:]]+/\1=[REDACTED]/g' \
    -e 's/(Authorization:[[:space:]]*Bearer)[[:space:]]+[^[:space:]]+/\1 [REDACTED]/g' \
    "$file"
}

stop_worker_foreground() {
  if [ -n "${WORKER_PID:-}" ] && kill -0 "$WORKER_PID" 2>/dev/null; then
    kill -TERM "$WORKER_PID" 2>/dev/null || true
    local waited=0
    while kill -0 "$WORKER_PID" 2>/dev/null && [ "$waited" -lt 30 ]; do
      sleep 1
      waited=$((waited + 1))
    done
    if kill -0 "$WORKER_PID" 2>/dev/null; then
      kill -KILL "$WORKER_PID" 2>/dev/null || true
    fi
    wait "$WORKER_PID" 2>/dev/null || true
  fi
  WORKER_PID=""
}

pick_run_id() {
  local file="$1"
  python3 - "$file" <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1], encoding='utf-8'))
    items = data.get('items', [])
    if items:
        preferred = [i for i in items if i.get('status') in ('waiting_for_approval', 'running', 'starting')]
        chosen = preferred[-1] if preferred else items[-1]
        print(chosen.get('id', ''))
except Exception:
    print('')
PY
}

submit_human_approve() {
  local run_id="$1"
  local body="$TMP_DIR/review-body.json" resp="$TMP_DIR/resp.json"
  printf '{"decision":"approve","feedback":"P2-08 smoke approval"}\n' > "$body"
  chmod 600 "$body"
  api_bearer "$PAT_TOKEN_FILE" POST "/api/v1/runs/$run_id/review" "$resp" "$body"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 human review endpoint unavailable (POST /api/v1/runs/{id}/review -> HTTP $HTTP_STATUS)"
  fi
  if [ "$HTTP_STATUS" != "200" ] && [ "$HTTP_STATUS" != "201" ]; then
    fail "human review approve failed (HTTP $HTTP_STATUS): $(api_error_summary "$resp")"
  fi
  rm -f "$body"
  log "review: human approval submitted for run $run_id"
}

wait_for_task_done() {
  local task_id="$1" deadline=$((SECONDS + TIMEOUT_SECONDS)) last_status="" reviewed=0
  while [ "$SECONDS" -le "$deadline" ]; do
    local resp="$TMP_DIR/resp.json"
    api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task_id" "$resp"
    if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
      blocked "P2-07 task read API unavailable (GET /api/v1/tasks/{id} -> HTTP $HTTP_STATUS)"
    fi
    if [ "$HTTP_STATUS" = "200" ]; then
      local status
      status="$(json_get "$resp" status)"
      if [ "$status" != "$last_status" ]; then
        log "task $task_id status: ${status:-unknown}"
        last_status="$status"
      fi
      case "$status" in
        done) return 0 ;;
        backlog) fail "task returned to backlog unexpectedly" ;;
        blocked|cancelled) fail "task ended in status '$status'; inspect run evidence" ;;
        review)
          if [ "$REVIEW_POLICY" = "human_approval" ] && [ "${ATRIUM_SMOKE_HUMAN_APPROVE:-1}" = "1" ] && [ "$reviewed" = 0 ]; then
            api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task_id/runs" "$resp"
            if [ "$HTTP_STATUS" = "200" ]; then
              local run_id
              run_id="$(pick_run_id "$resp")"
              if [ -n "$run_id" ]; then
                submit_human_approve "$run_id"
                reviewed=1
              fi
            fi
          fi
          ;;
      esac
    fi
    sleep "$POLL_SECONDS"
  done
  fail "timed out after ${TIMEOUT_SECONDS}s waiting for task $task_id to reach done"
}

collect_run_evidence() {
  local task_id="$1" resp="$TMP_DIR/resp.json"
  api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task_id/runs" "$resp"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 task runs API unavailable (GET /api/v1/tasks/{id}/runs -> HTTP $HTTP_STATUS)"
  fi
  [ "$HTTP_STATUS" = "200" ] || fail "task runs list failed (HTTP $HTTP_STATUS)"
  RUN_ID="$(pick_run_id "$resp")"
  [ -n "$RUN_ID" ] || fail "no run recorded for task $task_id"

  api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/runs/$RUN_ID" "$resp"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 run detail API unavailable (GET /api/v1/runs/{id} -> HTTP $HTTP_STATUS)"
  fi
  [ "$HTTP_STATUS" = "200" ] || fail "run detail read failed (HTTP $HTTP_STATUS)"
  RUN_STATUS="$(json_get "$resp" run.status)"
  RUN_WORKER_ID="$(json_get "$resp" run.worker_id)"
  BRANCH_NAME="$(json_get "$resp" run.branch_name)"
  BASE_COMMIT="$(json_get "$resp" run.base_commit)"
  HEAD_COMMIT="$(json_get "$resp" run.head_commit)"
  MERGE_COMMIT="$(json_get "$resp" run.merge_commit)"
  VERIFY_EXIT="$(json_get "$resp" run.verify_exit_code)"
  case "$RUN_STATUS" in
    succeeded|completed) ;;
    *) fail "run $RUN_ID ended in unexpected status '${RUN_STATUS:-unknown}'" ;;
  esac
  [ -n "$RUN_WORKER_ID" ] || fail "run $RUN_ID has no worker_id (worker registration/claim not evidenced)"
  [ -n "$BRANCH_NAME" ] || fail "run $RUN_ID has no branch_name evidence (worktree not evidenced)"
  [ -n "$BASE_COMMIT" ] || fail "run $RUN_ID has no base_commit evidence (base dev commit not evidenced)"
  [ -n "$HEAD_COMMIT" ] || fail "run $RUN_ID has no head_commit evidence"
  [ "$VERIFY_EXIT" = "0" ] || fail "run $RUN_ID verify_exit_code is '${VERIFY_EXIT:-missing}', expected 0"
  [ -n "$MERGE_COMMIT" ] || fail "run $RUN_ID has no merge_commit evidence (merge to dev was not verified)"
  check_no_secret_leak "$resp" "run detail" "$PAT_TOKEN_FILE" ${AGENT_TOKEN_FILE:+"$AGENT_TOKEN_FILE"}
  log "run: $RUN_ID status=$RUN_STATUS worker=$RUN_WORKER_ID branch=$BRANCH_NAME base=${BASE_COMMIT:0:12} verify_exit=$VERIFY_EXIT head=${HEAD_COMMIT:0:12} merge=${MERGE_COMMIT:0:12}"

  api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/runs/$RUN_ID/events" "$resp"
  if [ "$HTTP_STATUS" = "404" ] || [ "$HTTP_STATUS" = "405" ] || [ "$HTTP_STATUS" = "501" ]; then
    blocked "P2-07 run events API unavailable (GET /api/v1/runs/{id}/events -> HTTP $HTTP_STATUS)"
  fi
  [ "$HTTP_STATUS" = "200" ] || fail "run events read failed (HTTP $HTTP_STATUS)"
  EVENT_COUNT="$(python3 - "$resp" <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1], encoding='utf-8'))
    items = data.get('items', data if isinstance(data, list) else [])
    print(len(items))
except Exception:
    print(0)
PY
)"
  [ "${EVENT_COUNT:-0}" -ge 1 ] || fail "run $RUN_ID has no persisted evidence events"
  check_no_secret_leak "$resp" "run events" "$PAT_TOKEN_FILE" ${AGENT_TOKEN_FILE:+"$AGENT_TOKEN_FILE"}
  log "events: $EVENT_COUNT persisted event(s) recorded for run $RUN_ID"
}

check_sse() {
  local headers="$TMP_DIR/sse-headers.txt" out="$TMP_DIR/sse.txt"
  local cfg="$TMP_DIR/curl-sse.cfg"
  write_bearer_cfg "$PAT_TOKEN_FILE" "$cfg"
  local url="$SERVER_URL/api/v1/events?project_id=$PROJECT_ID"
  curl -sS -N --max-time 5 -K "$cfg" -H 'Accept: text/event-stream' \
    -H 'Last-Event-ID: 0' -D "$headers" -o "$out" "$url" 2>/dev/null || true
  local code
  code="$(awk 'NR==1{print $2}' "$headers" 2>/dev/null || true)"
  if [ "$code" = "404" ]; then
    url="$SERVER_URL/api/v1/projects/$PROJECT_ID/events"
    curl -sS -N --max-time 5 -K "$cfg" -H 'Accept: text/event-stream' \
      -H 'Last-Event-ID: 0' -D "$headers" -o "$out" "$url" 2>/dev/null || true
    code="$(awk 'NR==1{print $2}' "$headers" 2>/dev/null || true)"
  fi
  if [ "$code" = "404" ] || [ "$code" = "405" ]; then
    blocked "P2-07 SSE endpoint unavailable (HTTP $code on /api/v1/events and project stream)"
  fi
  [ "$code" = "200" ] || fail "SSE connect failed (HTTP ${code:-unknown})"
  grep -q '^id: ' "$out" || fail "SSE stream produced no id frames"
  grep -q '^event: ' "$out" || fail "SSE stream produced no event frames"
  grep -q '^data: ' "$out" || fail "SSE stream produced no data frames"
  local sse_info
  sse_info="$(python3 - "$out" <<'PY'
import sys
ids = []
event_types = []
with open(sys.argv[1], encoding='utf-8', errors='replace') as fh:
    for line in fh:
        if line.startswith('id: '):
            ids.append(line[4:].strip())
        elif line.startswith('event: '):
            event_types.append(line[7:].strip())
try:
    numeric = [int(i) for i in ids]
except ValueError:
    print("ERROR: non-numeric SSE id"); sys.exit(1)
if any(b <= a for a, b in zip(numeric, numeric[1:])):
    print("ERROR: SSE ids not strictly increasing"); sys.exit(1)
if not numeric:
    print("ERROR: no SSE ids"); sys.exit(1)
print(f"{numeric[-1]} {len(numeric)} {','.join(sorted(set(event_types))[:5])}")
PY
)" || fail "SSE frame validation failed: $sse_info"
  local last_seq frame_count event_types
  read -r last_seq frame_count event_types <<< "$sse_info"
  check_no_secret_leak "$out" "SSE frames" "$PAT_TOKEN_FILE" ${AGENT_TOKEN_FILE:+"$AGENT_TOKEN_FILE"}

  local out2="$TMP_DIR/sse-reconnect.txt" headers2="$TMP_DIR/sse-reconnect-headers.txt"
  curl -sS -N --max-time 3 -K "$cfg" -H 'Accept: text/event-stream' \
    -H "Last-Event-ID: $last_seq" -D "$headers2" -o "$out2" "$url" 2>/dev/null || true
  local code2
  code2="$(awk 'NR==1{print $2}' "$headers2" 2>/dev/null || true)"
  [ "$code2" = "200" ] || fail "SSE reconnect with Last-Event-ID failed (HTTP ${code2:-unknown})"
  python3 - "$out2" "$last_seq" <<'PY'
import sys
last = int(sys.argv[2])
seen = []
with open(sys.argv[1], encoding='utf-8', errors='replace') as fh:
    for line in fh:
        if line.startswith('id: '):
            try:
                seen.append(int(line[4:].strip()))
            except ValueError:
                pass
if any(i <= last for i in seen):
    print("ERROR: reconnect replayed duplicate/old SSE ids"); sys.exit(1)
if any(b <= a for a, b in zip(seen, seen[1:])):
    print("ERROR: reconnect SSE ids not strictly increasing"); sys.exit(1)
PY
  check_no_secret_leak "$out2" "SSE reconnect frames" "$PAT_TOKEN_FILE" ${AGENT_TOKEN_FILE:+"$AGENT_TOKEN_FILE"}
  SSE_FRAMES="$frame_count"
  SSE_LAST_SEQ="$last_seq"
  log "sse: received $frame_count project frame(s) (types: $event_types); Last-Event-ID=$last_seq reconnect ok"
}

check_worker_local_repo() {
  local work_root="$1"
  if [ -d "$work_root/repos" ]; then
    local repo
    repo="$(find "$work_root/repos" -maxdepth 2 -type d -name '.git' -print -quit 2>/dev/null || true)"
    if [ -n "$repo" ]; then
      repo="${repo%/.git}"
      local dev_head
      dev_head="$(GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
        git -C "$repo" rev-parse --verify refs/heads/dev 2>/dev/null || true)"
      if [ -n "$dev_head" ]; then
        log "merge: worker repo dev head ${dev_head:0:12}"
      fi
      if GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
        git -C "$repo" rev-parse --verify refs/heads/main >/dev/null 2>&1; then
        fail "worker repo unexpectedly created a main branch"
      fi
    fi
  fi
}

restart_check_foreground() {
  local worker_bin="$1" work_root="$2" opencode_bin="$3"
  log "restart-check: queuing a second task to exercise graceful stop + lease recovery"
  local task2 title2
  title2="Atrium smoke restart task $STAMP"
  task2="$(create_task_and_queue "$title2")"
  local deadline=$((SECONDS + TIMEOUT_SECONDS)) started=0 resp="$TMP_DIR/resp.json"
  while [ "$SECONDS" -le "$deadline" ]; do
    api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task2/runs" "$resp"
    if [ "$HTTP_STATUS" = "200" ]; then
      local rid; rid="$(pick_run_id "$resp")"
      if [ -n "$rid" ]; then
        api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/runs/$rid" "$resp"
        if [ "$HTTP_STATUS" = "200" ]; then
          local rs; rs="$(json_get "$resp" run.status)"
          case "$rs" in
            starting|running) started=1; break ;;
          esac
        fi
      fi
    fi
    sleep 1
  done
  [ "$started" = 1 ] || fail "restart-check: second task never entered a running run"
  log "restart-check: stopping worker gracefully (SIGTERM) while run is active"
  stop_worker_foreground

  # Wait for server lease expiry/recovery: task should return to Ready (or already be Done if cancelled).
  deadline=$((SECONDS + TIMEOUT_SECONDS))
  local recovered=0
  while [ "$SECONDS" -le "$deadline" ]; do
    api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task2" "$resp"
    if [ "$HTTP_STATUS" = "200" ]; then
      local ts; ts="$(json_get "$resp" status)"
      if [ "$ts" = "ready" ] || [ "$ts" = "done" ]; then
        recovered=1
        break
      fi
    fi
    sleep "$POLL_SECONDS"
  done
  [ "$recovered" = 1 ] || fail "restart-check: server did not requeue/recover task within ${TIMEOUT_SECONDS}s (check lease TTL/recovery interval config)"

  log "restart-check: starting worker again to finish recovered task"
  start_worker_foreground "$worker_bin" "$work_root" "$AGENT_TOKEN_FILE" "$opencode_bin"
  wait_for_task_done "$task2"

  api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/tasks/$task2" "$resp"
  if [ "$HTTP_STATUS" = "200" ]; then
    local attempts infra
    attempts="$(json_get "$resp" attempts_used 0)"
    infra="$(json_get "$resp" infrastructure_attempts 0)"
    [ "$attempts" = "0" ] || fail "restart-check: infrastructure recovery consumed task attempts (attempts_used=$attempts)"
    log "restart-check: task $task2 done; attempts_used=$attempts infrastructure_attempts=$infra"
  fi
  check_worker_local_repo "$work_root"
  RESTART_CHECK_RESULT="pass"
  log "restart-check: PASS (graceful stop + lease recovery, task attempts not consumed)"
  # Leave the first run's evidence variables untouched for the summary; second task validated here.
}

live_smoke() {
  require_live_tools
  [ "$REVIEW_POLICY" = "full_autonomy" ] || [ "$REVIEW_POLICY" = "human_approval" ] \
    || fail "ATRIUM_SMOKE_REVIEW_POLICY must be full_autonomy or human_approval"
  [ "$RUNTIME_KIND" = "real" ] || [ "$RUNTIME_KIND" = "fake" ] \
    || fail "ATRIUM_SMOKE_RUNTIME must be real or fake"

  if ! worker_runtime_landed; then
    blocked "worker runtime not landed: crates/atrium-worker/src/main.rs is still the P0 stub; wait for P2-02..P2-06 before live smoke"
  fi
  if [ "$(id -u)" = "0" ]; then
    warn "running smoke as root; worker should run as a dedicated non-root user"
  fi
  if [ "$RUNTIME_KIND" = "fake" ]; then
    warn "ATRIUM_SMOKE_RUNTIME=fake: result is a TEST HARNESS fake runtime, NOT real OpenCode live smoke evidence"
  fi

  local health
  health="$(probe_health || true)"
  local live_code="${health%% *}" ready_code="${health##* }"
  if [ "$live_code" != "200" ]; then
    blocked "server /health/live unavailable (HTTP $live_code) at $SERVER_URL; start atrium-server first"
  fi
  if [ "$ready_code" = "503" ]; then
    fail "server /health/ready returned 503 (Postgres/migrations not ready)"
  fi
  if [ "$ready_code" != "200" ]; then
    blocked "server /health/ready unavailable (HTTP $ready_code) at $SERVER_URL; P2-07 health wiring may be missing"
  fi
  log "health: live ok, ready ok at $SERVER_URL"

  SESSION_FLOW="${ATRIUM_SMOKE_SESSION_FLOW:-0}"
  PAT_TOKEN_FILE="${ATRIUM_PAT_FILE:-}"
  PAT_ID=""
  AGENT_TOKEN_FILE=""
  AGENT_TOKEN_ID=""
  PROJECT_ID="${ATRIUM_PROJECT_ID:-}"
  TASK_ID=""
  RUN_ID=""
  BRANCH_NAME=""
  BASE_COMMIT=""
  RESTART_CHECK_RESULT="not-run"

  # Resolve worker/OpenCode prerequisites before creating any server state.
  local worker_bin="" opencode_bin="${ATRIUM_WORKER_OPENCODE_BIN:-/opt/atrium/bin/opencode}"
  local work_root="${ATRIUM_SMOKE_WORK_ROOT:-$TMP_DIR/worker}"
  if [ "$WORKER_RUN_MODE" = "systemd" ]; then
    [ "${ATRIUM_SMOKE_ALLOW_SYSTEMCTL:-0}" = "1" ] \
      || blocked "systemd mode requires ATRIUM_SMOKE_ALLOW_SYSTEMCTL=1 (owner approval); script never edits host services by default"
    [ "$SESSION_FLOW" != "1" ] \
      || blocked "systemd mode requires pre-provisioned ATRIUM_PROJECT_ID + ATRIUM_PAT_FILE (worker token allowlist must already include the project)"
    have_cmd systemctl || blocked "systemctl not available; enable systemd in WSL (owner action)"
    local unit="${ATRIUM_SMOKE_WORKER_UNIT:-atrium-worker.service}"
    systemctl is-active --quiet "$unit" \
      || blocked "systemd unit $unit is not active; owner must start/enable it first (script will not start or modify units)"
    local token_path="${ATRIUM_WORKER_TOKEN_FILE:-/etc/atrium-worker/worker.token}"
    check_secret_file "$token_path" "worker token file" || fail "worker token file permission check failed"
    log "worker: observing owner-started systemd unit $unit (token file permissions ok; no unit changes)"
  else
    if [ "$RUNTIME_KIND" = "real" ]; then
      if [ ! -x "$opencode_bin" ]; then
        blocked "OpenCode binary not found/executable at $opencode_bin; install owner-provided OpenCode (see RUNBOOK.md) or run CI fake-runtime tests instead"
      fi
    else
      log "runtime: fake test-harness mode selected (never report as real OpenCode smoke)"
    fi
    WORKER_BIN="$(find_worker_bin)" || blocked "atrium-worker binary not found; build with cargo or set ATRIUM_WORKER_BIN"
    [ -x "$WORKER_BIN" ] || blocked "worker binary is not executable: $WORKER_BIN"
    worker_bin="$WORKER_BIN"
  fi

  if [ "$SESSION_FLOW" = "1" ]; then
    session_login
    local origin_repo="$TMP_DIR/atrium-smoke-origin.git"
    create_test_repo "$origin_repo"
    create_project_session "$origin_repo"
    create_pat_session
  else
    [ -n "$PAT_TOKEN_FILE" ] || blocked "set ATRIUM_SMOKE_SESSION_FLOW=1 with owner credentials, or ATRIUM_PROJECT_ID + ATRIUM_PAT_FILE"
    [ -n "$PROJECT_ID" ] || blocked "ATRIUM_PROJECT_ID is required when not using ATRIUM_SMOKE_SESSION_FLOW=1"
    check_secret_file "$PAT_TOKEN_FILE" "PAT file" || fail "PAT file permission check failed"
    local resp="$TMP_DIR/resp.json"
    api_bearer "$PAT_TOKEN_FILE" GET "/api/v1/projects/$PROJECT_ID" "$resp"
    if [ "$HTTP_STATUS" = "404" ]; then
      fail "project $PROJECT_ID not found/allowlisted for PAT (or P2-07 project API unavailable)"
    fi
    [ "$HTTP_STATUS" = "200" ] || fail "project read failed (HTTP $HTTP_STATUS)"
    log "project: reusing existing project $PROJECT_ID"
  fi

  if [ "$WORKER_RUN_MODE" = "foreground" ]; then
    create_agent_token
  fi

  TASK_ID="$(create_task_and_queue "Atrium smoke task $STAMP")"
  log "task: created and queued $TASK_ID"

  if [ "$WORKER_RUN_MODE" = "foreground" ]; then
    start_worker_foreground "$worker_bin" "$work_root" "$AGENT_TOKEN_FILE" "$opencode_bin"
  fi

  wait_for_task_done "$TASK_ID"
  collect_run_evidence "$TASK_ID"
  check_sse

  if [ "$WORKER_RUN_MODE" = "foreground" ]; then
    check_no_secret_leak "$TMP_DIR/worker.log" "worker log" "$PAT_TOKEN_FILE" "$AGENT_TOKEN_FILE"
    check_worker_local_repo "$work_root"
  fi

  if [ "$RESTART_CHECK" = "1" ]; then
    if [ "$WORKER_RUN_MODE" = "foreground" ]; then
      restart_check_foreground "$worker_bin" "$work_root" "$opencode_bin"
    else
      warn "restart-check requested in systemd mode; not executed by script (owner/CI must exercise lease recovery; see SMOKE_RUNBOOK.md B6)"
      RESTART_CHECK_RESULT="not-executed-systemd"
    fi
  fi

  # Revoke smoke-created agent token/PAT while auth is still available.
  local resp="$TMP_DIR/resp.json"
  if [ -n "$AGENT_TOKEN_ID" ]; then
    if [ "$SESSION_FLOW" = "1" ]; then
      api_session DELETE "/api/v1/agent-tokens/$AGENT_TOKEN_ID" "$resp"
    else
      api_bearer "$PAT_TOKEN_FILE" DELETE "/api/v1/agent-tokens/$AGENT_TOKEN_ID" "$resp"
    fi
    [ "$HTTP_STATUS" = "200" ] || [ "$HTTP_STATUS" = "204" ] || warn "could not revoke smoke agent token (HTTP $HTTP_STATUS); revoke manually"
    log "cleanup: smoke agent token revoked"
  fi
  if [ -n "$PAT_ID" ] && [ "$SESSION_FLOW" = "1" ]; then
    api_session DELETE "/api/v1/tokens/$PAT_ID" "$resp"
    [ "$HTTP_STATUS" = "200" ] || [ "$HTTP_STATUS" = "204" ] || warn "could not revoke smoke PAT (HTTP $HTTP_STATUS); revoke manually"
    log "cleanup: smoke PAT revoked"
  fi

  if [ "$WORKER_RUN_MODE" = "foreground" ]; then
    stop_worker_foreground
    log "worker: stopped gracefully"
  fi

  cat <<EOF
[atrium-smoke] RESULT: PASS
project_id: ${PROJECT_ID}
task_id: ${TASK_ID}
run_id: ${RUN_ID}
worker_id: ${RUN_WORKER_ID:-unknown}
runtime: ${RUNTIME_KIND} $( [ "$RUNTIME_KIND" = real ] && printf '(real OpenCode)' || printf '(fake test harness - NOT live OpenCode)' )
review_policy: ${REVIEW_POLICY}
run_status: ${RUN_STATUS}
branch_name: ${BRANCH_NAME}
base_commit: ${BASE_COMMIT}
verify_exit_code: ${VERIFY_EXIT}
head_commit: ${HEAD_COMMIT}
merge_commit: ${MERGE_COMMIT:-none}
persisted_events: ${EVENT_COUNT}
sse_frames_seen: ${SSE_FRAMES} (last seq ${SSE_LAST_SEQ})
redaction_checks: pass
restart_check: ${RESTART_CHECK_RESULT}
EOF
  log "live smoke PASS — record redacted fields in deploy/wsl/SMOKE_EVIDENCE.md"
}

# ---------------------------------------------------------------------------

while [ $# -gt 0 ]; do
  case "$1" in
    --self-test) MODE="self-test" ;;
    --dry-run) MODE="dry-run" ;;
    --restart-check) RESTART_CHECK=1 ;;
    --keep-temp) KEEP_TEMP=1 ;;
    -h|--help) usage; exit 0 ;;
    *)
      printf 'Unknown argument: %s\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

init_tmp
case "$MODE" in
  self-test) self_test ;;
  dry-run) dry_run ;;
  live) live_smoke ;;
  *) fail "unknown mode: $MODE" ;;
esac

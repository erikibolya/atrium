#!/usr/bin/env bash
# Build and replace a local Atrium worker container with built-in, host-side Docker hygiene.
#
# Portable across Linux/WSL2/macOS Docker hosts. It uses a stable local image tag, replaces the
# container only after the new image builds, then retires the previous image if unused.
# Disk admission and cache cleanup are managed by the worker and optional host sampler.
#
# Secrets are never printed: worker.env and token files are only referenced by path and mounted
# read-only/read via --env-file.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: deploy/worker/deploy-local.sh

Environment (all optional unless marked required):
  ATRIUM_REPO_ROOT                  repository root (default: script's ../..)
  ATRIUM_WORKER_ENV_FILE            worker env file (default: /etc/atrium-worker/worker.env) [required]
  ATRIUM_WORKER_TOKEN_FILE          worker token file (default: /etc/atrium-worker/worker.token) [required]
  ATRIUM_WORKER_OPENCODE_BIN        host OpenCode binary (default: /opt/atrium/bin/opencode) [required]
  ATRIUM_WORKER_OPENCODE_CONFIG_DIR host OpenCode config dir (default: /etc/atrium-worker/opencode)
  ATRIUM_WORKER_DOCKERFILE          Dockerfile (default: deploy/worker/Dockerfile)
  ATRIUM_WORKER_IMAGE_REPO          image repository (default: atrium-worker-local)
  ATRIUM_WORKER_IMAGE_TAG           stable local tag (default: local)
  ATRIUM_WORKER_CONTAINER           container name (default: atrium-worker-local)
  ATRIUM_WORKER_VOLUME              persistent named volume (default: atrium-worker-data)
  ATRIUM_WORKER_BIND_ROOT           optional host root with data/ repos/ worktrees/ tmp/ bind mounts
  ATRIUM_WORKER_HOST_SPACE_DIR      optional absolute path to the dedicated disk sample directory
  ATRIUM_WORKER_USER                optional container --user (e.g. 1000:1000 for bind mounts)
  ATRIUM_WORKER_START_GRACE_SECONDS wait before checking container state (default: 2)
  ATRIUM_BUILD_COMMIT               worker build commit (default: git HEAD or unknown)
  DOCKER_BUILDKIT                   explicit 0/1 override (default: auto if docker buildx exists)
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi
if [[ $# -gt 0 ]]; then
  echo "deploy-local.sh: unknown argument: $1" >&2
  usage >&2
  exit 2
fi

command -v docker >/dev/null 2>&1 || {
  echo "deploy-local.sh: docker CLI is required" >&2
  exit 1
}
docker version >/dev/null 2>&1 || {
  echo "deploy-local.sh: Docker daemon is not reachable" >&2
  exit 1
}

abs_path() {
  case "$1" in
    /*) printf '%s' "$1" ;;
    *) printf '%s/%s' "$PWD" "$1" ;;
  esac
}

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(abs_path "${ATRIUM_REPO_ROOT:-$SCRIPT_DIR/../..}")"
DOCKERFILE="$(abs_path "${ATRIUM_WORKER_DOCKERFILE:-$REPO_ROOT/deploy/worker/Dockerfile}")"
CONFIG_DIR="${ATRIUM_WORKER_CONFIG_DIR:-/etc/atrium-worker}"
ENV_FILE="$(abs_path "${ATRIUM_WORKER_ENV_FILE:-$CONFIG_DIR/worker.env}")"
TOKEN_FILE="$(abs_path "${ATRIUM_WORKER_TOKEN_FILE:-$CONFIG_DIR/worker.token}")"
OPENCODE_BIN="$(abs_path "${ATRIUM_WORKER_OPENCODE_BIN:-/opt/atrium/bin/opencode}")"
OPENCODE_CONFIG_DIR="$(abs_path "${ATRIUM_WORKER_OPENCODE_CONFIG_DIR:-$CONFIG_DIR/opencode}")"
IMAGE_REPO="${ATRIUM_WORKER_IMAGE_REPO:-atrium-worker-local}"
IMAGE_TAG="${ATRIUM_WORKER_IMAGE_TAG:-local}"
IMAGE="${IMAGE_REPO}:${IMAGE_TAG}"
CONTAINER="${ATRIUM_WORKER_CONTAINER:-atrium-worker-local}"
VOLUME="${ATRIUM_WORKER_VOLUME:-atrium-worker-data}"
BIND_ROOT="${ATRIUM_WORKER_BIND_ROOT:-}"
HOST_SPACE_DIR="${ATRIUM_WORKER_HOST_SPACE_DIR:-}"
WORKER_USER="${ATRIUM_WORKER_USER:-}"
START_GRACE="${ATRIUM_WORKER_START_GRACE_SECONDS:-2}"

for required in "$ENV_FILE" "$TOKEN_FILE" "$OPENCODE_BIN" "$DOCKERFILE"; do
  if [[ ! -e "$required" ]]; then
    echo "deploy-local.sh: required path not found: $required" >&2
    exit 1
  fi
done
if [[ ! -f "$ENV_FILE" || ! -r "$ENV_FILE" ]]; then
  echo "deploy-local.sh: worker env file is not readable: $ENV_FILE" >&2
  exit 1
fi
if [[ ! -f "$TOKEN_FILE" || ! -r "$TOKEN_FILE" ]]; then
  echo "deploy-local.sh: worker token file is not readable: $TOKEN_FILE" >&2
  exit 1
fi
if [[ ! -f "$OPENCODE_BIN" || ! -x "$OPENCODE_BIN" ]]; then
  echo "deploy-local.sh: OpenCode binary is not executable: $OPENCODE_BIN" >&2
  exit 1
fi
if [[ -n "$HOST_SPACE_DIR" ]]; then
  if [[ "$HOST_SPACE_DIR" != /* || "$HOST_SPACE_DIR" == / || "$HOST_SPACE_DIR" == *,* ||
        "$HOST_SPACE_DIR" == *\"* || "$HOST_SPACE_DIR" == *$'\n'* ||
        ! -d "$HOST_SPACE_DIR" || -L "$HOST_SPACE_DIR" ||
        "$(cd -P -- "$HOST_SPACE_DIR" && pwd)" != "$HOST_SPACE_DIR" ]]; then
    echo "deploy-local.sh: invalid disk sample directory" >&2
    exit 1
  fi
fi

if [[ -z "${ATRIUM_BUILD_COMMIT:-}" ]]; then
  if git -C "$REPO_ROOT" rev-parse --verify HEAD >/dev/null 2>&1; then
    ATRIUM_BUILD_COMMIT="$(git -C "$REPO_ROOT" rev-parse HEAD)"
  else
    ATRIUM_BUILD_COMMIT="unknown"
  fi
fi

old_image_id="$(docker image inspect -f '{{.Id}}' "$IMAGE" 2>/dev/null || true)"
if [[ -n "${DOCKER_BUILDKIT:-}" ]]; then
  export DOCKER_BUILDKIT
elif docker buildx version >/dev/null 2>&1; then
  export DOCKER_BUILDKIT=1
else
  unset DOCKER_BUILDKIT
fi
echo "deploy-local.sh: building $IMAGE from $DOCKERFILE (commit $ATRIUM_BUILD_COMMIT)"
docker build \
  --build-arg "ATRIUM_BUILD_COMMIT=$ATRIUM_BUILD_COMMIT" \
  -f "$DOCKERFILE" \
  -t "$IMAGE" \
  "$REPO_ROOT"

run_args=(
  --name "$CONTAINER"
  -d
  --restart unless-stopped
)
if [[ -n "$WORKER_USER" ]]; then
  run_args+=(--user "$WORKER_USER")
fi
run_args+=(--env-file "$ENV_FILE" -v "${VOLUME}:/var/lib/atrium-worker")
if [[ -n "$HOST_SPACE_DIR" ]]; then
  # Bind the directory: the host publishes a new inode on every atomic rename.
  run_args+=(
    --mount "type=bind,src=$HOST_SPACE_DIR,dst=/run/atrium-disk,readonly"
    -e "ATRIUM_WORKER_HOST_SPACE_FILE=/run/atrium-disk/host-space.json"
  )
fi

if [[ -n "$BIND_ROOT" ]]; then
  BIND_ROOT="$(abs_path "$BIND_ROOT")"
  mkdir -p "$BIND_ROOT/data" "$BIND_ROOT/repos" "$BIND_ROOT/worktrees" "$BIND_ROOT/tmp"
  run_args+=(
    -v "$BIND_ROOT/data:/var/lib/atrium-worker/data"
    -v "$BIND_ROOT/repos:/var/lib/atrium-worker/repos"
    -v "$BIND_ROOT/worktrees:/var/lib/atrium-worker/worktrees"
    -v "$BIND_ROOT/tmp:/var/lib/atrium-worker/tmp"
  )
fi
run_args+=(-v "${TOKEN_FILE}:/etc/atrium-worker/worker.token:ro")
if [[ -d "$OPENCODE_CONFIG_DIR" ]]; then
  run_args+=(-v "${OPENCODE_CONFIG_DIR}:/etc/atrium-worker/opencode:ro")
fi
run_args+=(-v "${OPENCODE_BIN}:/opt/atrium/bin/opencode:ro")

echo "deploy-local.sh: replacing container $CONTAINER"
docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
docker run "${run_args[@]}" "$IMAGE" >/dev/null

sleep "$START_GRACE"
running="$(docker inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null || true)"
if [[ "$running" != "true" ]]; then
  echo "deploy-local.sh: container $CONTAINER is not running; recent logs:" >&2
  docker logs --tail 40 "$CONTAINER" >&2 2>&1 || true
  exit 1
fi

new_image_id="$(docker image inspect -f '{{.Id}}' "$IMAGE")"
if [[ -n "$old_image_id" && "$old_image_id" != "$new_image_id" ]]; then
  docker image rm "$old_image_id" >/dev/null 2>&1 || true
fi

echo "deploy-local.sh: deployed $CONTAINER with $IMAGE ($new_image_id)"

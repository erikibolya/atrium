# Atrium Komodo deployment on Holly

LAN/VPN-only deployment of the Atrium v2 control plane (`atrium-server` + PostgreSQL 17 + Atrium
Ops UI) as a Komodo Stack on Holly, behind the existing Traefik network.

## Layout

| Purpose | Path on Holly |
|---|---|
| Source checkout for image builds | `/mnt/user/Development/repos/Atrium` |
| Live Komodo stack directory | `/mnt/user/appdata/komodo/periphery/stacks/atrium` |
| Stack files | `compose.yaml`, `.env` (mode 0600) |
| Persistent artifact root | `/mnt/user/appdata/atrium/artifacts` (owned `1000:1000`) |
| Public signed desktop files | `/mnt/user/appdata/atrium/updates` (read-only at `/app/ops/updates`) |
| Stack project / network | `atrium` (`atrium_default` + external `traefik_network`) |
| Public route (LAN/VPN) | `https://atrium.ibolya.cz` (`/ops/` Atrium Ops, `/api/v1/*` API, `/health/*`; `/` returns 404 by design) |

Keep this stack and its `atrium-pgdata` volume separate from the legacy `agentatrium-preview`
stack and `agentatrium-db`; do not reuse their database or volumes.

## Build the image

```bash
git clone --branch dev --single-branch https://github.com/erikibolya/atrium.git \
  /mnt/user/Development/repos/Atrium
cd /mnt/user/Development/repos/Atrium
git pull --ff-only
docker build -f deploy/komodo/Dockerfile.server \
  --build-arg ATRIUM_BUILD_COMMIT="$(git rev-parse HEAD)" \
  -t atrium-server:dev .
```

The image embeds `atrium-server`, `atrium-cli` (for owner bootstrap and ops tooling) and the
built Atrium Ops static UI at `/app/ops`. It runs as non-root uid/gid 1000.

## Stack files and secret env

```bash
install -d -m 0755 /mnt/user/appdata/komodo/periphery/stacks/atrium
install -d -m 0750 -o 1000 -g 1000 /mnt/user/appdata/atrium /mnt/user/appdata/atrium/artifacts
install -d -m 0755 /mnt/user/appdata/atrium/updates
install -m 0644 deploy/komodo/compose.yaml \
  /mnt/user/appdata/komodo/periphery/stacks/atrium/compose.yaml
test -f /mnt/user/appdata/komodo/periphery/stacks/atrium/.env \
  || install -m 0600 deploy/komodo/.env.example \
       /mnt/user/appdata/komodo/periphery/stacks/atrium/.env
chmod 600 /mnt/user/appdata/komodo/periphery/stacks/atrium/.env
```

Generate a unique database password (`openssl rand -hex 24`) and place it in the stack `.env`
(`POSTGRES_PASSWORD=...`). Never print or commit the value.

## Komodo Stack resource

Create/update the Komodo Stack with `files_on_host = true` (API `/write/CreateStack` or UI):

```json
{
  "name": "atrium",
  "config": {
    "server_id": "<Holly server id>",
    "project_name": "atrium",
    "files_on_host": true,
    "run_directory": "/mnt/user/appdata/komodo/periphery/stacks/atrium",
    "file_paths": ["compose.yaml"],
    "env_file_path": ".env",
    "auto_update": false,
    "auto_pull": false,
    "run_build": false
  }
}
```

Deploy through Komodo (`/execute/DeployStack` with the stack id), or for a controlled first start
in the run directory:

```bash
cd /mnt/user/appdata/komodo/periphery/stacks/atrium
docker compose --env-file .env -f compose.yaml config --quiet
docker compose --env-file .env -f compose.yaml up -d
```

## Bootstrap owner

Migrations run on server startup. Bootstrap the first owner inside the running app container;
read the password from stdin (never pass it in argv):

```bash
docker exec -it atrium-app sh -lc \
  'atrium-cli bootstrap-owner --email admin@ibolya.cz --name Administrator --password-stdin'
```

After login, create a personal access token for CLI/API use or use the desktop login screen
(`https://atrium.ibolya.cz`).

## Health and verification

```bash
curl -fsS https://atrium.ibolya.cz/health/live
curl -fsS https://atrium.ibolya.cz/health/ready
curl -fsS https://atrium.ibolya.cz/ops/ | head
docker inspect --format '{{.State.Health.Status}}' atrium-app
```

`/ops` serves the admin static UI with a strict CSP; `/api/v1/*` requires auth. The route has a
private-range Traefik allowlist as defense in depth, not as the auth boundary.

## Worker and desktop

The desktop dev channel reads `/ops/updates/dev/latest.json` and `latest.json.sig`.
Keep only verified public release files under `updates`; files in that directory are
available without authentication. Stage each complete version in a distinct directory
under `updates`, preserve the previous artifacts, and atomically repoint the relative
`dev` symlink. Verify the served manifest, signature and exact installer bytes over HTTPS.
See [desktop release procedure](../../docs/release/desktop.md) for signing and verification.

The worker (`atrium-worker`) runs natively on Linux/WSL per `deploy/wsl/RUNBOOK.md` with its own
scoped agent token and OpenCode binary/auth; real OpenCode provider smoke remains owner-gated.
Atrium Desktop for Windows is installed from the NSIS bundle built in
`apps/desktop/src-tauri/target/release/bundle/nsis/` (see `docs/release/desktop.md`); point its
server profile at `https://atrium.ibolya.cz`.

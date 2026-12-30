#!/usr/bin/env bash
set -euo pipefail

case ${1##*/} in
  p4_05_blazor_static-*)
    # libtest reports early returns as successes; expose captured stderr too.
    log=$(mktemp "${RUNNER_TEMP:?}/blazor.XXXXXXXX")
    "$@" --show-output --format pretty --color never 2>&1 | tee "$log"
    if grep -Fq 'SKIP: blazor-static' "$log"; then
      echo "::error::Required Blazor renderer test was skipped"
      exit 1
    fi
    grep -Fxq 'test blazor_static_renders_fixture_with_real_dotnet_offline_and_rebuilds_tailwind ... ok' "$log"
    grep -Fxq 'test blazor_static_toolchain_mismatch_missing_node_and_tailwind_cli_are_typed ... ok' "$log"
    grep -Fxq 'test blazor_static_build_compile_failure_is_task_build_failed ... ok' "$log"
    exit 0
    ;;
  p4_02_snapshot_sandbox-*|p4_04_playwright_web-*) ;;
  *) exec "$@" ;;
esac
source "$(dirname "$0")/bubblewrap.sh"

if [[ ${1##*/} == p4_02_snapshot_sandbox-* ]]; then
  log=$(mktemp "${RUNNER_TEMP:?}/containment.XXXXXXXX")
  "${scope[@]}" "$@" --show-output --format pretty --color never 2>&1 | tee "$log"
  grep -Fxq 'test bubblewrap_probe_checks_the_launch_namespaces_and_never_binds_the_host_root ... ok' "$log"
  grep -Fxq 'test bubblewrap_real_containment_when_available ... ok' "$log"
  if grep -Eq 'SKIP (bubblewrap containment|isolated loopback)' "$log"; then
    echo "::error::Required renderer containment test was skipped"
    exit 1
  fi
  exit 0
fi

# The adapter relies on outer isolation. Include the browser probe and the
# test listener in the same private network; expose no runner home or database.
# Keep resources beside Chrome, but put just the probed executable in the
# adapter's search directory. The sibling google-chrome script needs coreutils.
browser=${ATRIUM_RENDERER_BROWSER_BIN:?}
node=$(command -v node)
fixtures=$PWD/adapters/playwright-web/fixtures
adapter=${CARGO_TARGET_DIR:-"$GITHUB_WORKSPACE/target"}/debug/atrium-renderer-playwright-web
exec "${scope[@]}" /usr/bin/bwrap --unshare-all --unshare-user --disable-userns \
  --die-with-parent --new-session --cap-drop ALL --clearenv \
  --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --ro-bind /etc/fonts /etc/fonts --ro-bind /etc/ld.so.cache /etc/ld.so.cache \
  --dev /dev --proc /proc --tmpfs /tmp --chdir /tmp \
  --ro-bind "$node" /node/bin/node --ro-bind "${browser%/*}" /browser \
  --dir /browser-bin --symlink "/browser/${browser##*/}" /browser-bin/chrome \
  --ro-bind "$fixtures" "$fixtures" --ro-bind "$adapter" "$adapter" --ro-bind "$1" "$1" \
  --setenv PATH /node/bin:/usr/bin --setenv HOME /tmp --setenv CI true \
  --setenv ATRIUM_RENDERER_BROWSER_BIN /browser-bin/chrome -- "$@"

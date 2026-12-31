#!/usr/bin/env bash
set -euo pipefail

if [[ $EUID == 0 || ${TEST_DATABASE_URL:-} != postgres://atrium:atrium@127.0.0.1:5432/atrium_test ]]; then
  echo "::error::Decoder tests require the unprivileged runner and disposable CI database"
  exit 1
fi

source "$(dirname "$0")/bubblewrap.sh"
if [[ $# -gt 1 || ( $# -eq 1 && ${1:-} != --preflight ) ]]; then
  echo "Usage: bash scripts/ci/decoder.sh [--preflight]" >&2
  exit 2
fi

run_suite() {
  local log name
  local -a expected
  mapfile -t expected
  log=$(mktemp "${RUNNER_TEMP:?}/decoder.XXXXXXXX")
  "${scope[@]}" cargo test --locked -p atrium-server "$@" -- \
    --include-ignored --test-threads=1 --format pretty --color never | tee "$log"
  if (( ! ${#expected[@]} )) || ! grep -q "^test result: ok\\. ${#expected[@]} passed; 0 failed; 0 ignored;" "$log"; then
    echo "::error::Expected ${#expected[@]} passing tests and no ignored tests: $*"
    exit 1
  fi
  for name in "${expected[@]}"; do
    grep -Fxq "test $name ... ok" "$log" || { echo "::error::Missing passing test: $name"; exit 1; }
  done
}

run_suite --lib visual::derivation::contact:: <<'TESTS'
visual::derivation::contact::sandbox::real_webm_contact_sandbox
visual::derivation::contact::tests::malformed_inputs_are_unavailable
visual::derivation::contact::tests::real_webm_contact_sheet
visual::derivation::contact::webm::input_packet_and_duration_limits
visual::derivation::contact::webm::last_packet_can_land_on_but_not_beyond_the_duration
TESTS

if [[ ${1:-} == --preflight ]]; then
  exit 0
fi

run_suite --test p5_02_contact <<'TESTS'
streaming_webm_keeps_last_pts_at_duration
streaming_webm_keeps_last_pts_at_ten_second_cap
task_video_persists_one_contact_sheet_and_replays_original_evidence
contact_sheet_requires_project_access_and_both_intact_blobs
invalid_stored_timestamps_hide_the_sheet_but_keep_the_video_readable
streaming_webm_rejects_mismatched_dimensions_before_derivation
exhausted_preview_quota_preserves_original
TESTS

run_suite --test p5_02_video_headers <<'TESTS'
replay_after_header_limit_change
live_webm_requires_unambiguous_geometry
known_duration_bounds_annotations_before_commit
mp4_with_trailing_moov_and_audio_first
TESTS

# Exercise persistence here. The Studio Playwright job also drives the browser handoff.
run_suite --test p5_06_worker_proof browser::video::studio_video_browser <<'TESTS'
browser::video::studio_video_browser
TESTS

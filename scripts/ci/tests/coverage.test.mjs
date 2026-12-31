import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempDisposableSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import test from "node:test";

const root = resolve(import.meta.dirname, "../../..");
const read = file => readFileSync(resolve(root, file), "utf8").replaceAll("\r\n", "\n");
const workflow = read(".github/workflows/ci.yml");

function job(name) {
  const section = workflow.split(`\n  ${name}:\n`)[1];
  assert.ok(section, `Missing CI job: ${name}`);
  return section.split(/\n  [\w-]+:\n/)[0].replaceAll(/^\s*#.*$/gm, "");
}

test("each setup-node uses the exact checkout version, including jobs with npm caching", () => {
  assert.match(read(".node-version").trim(), /^\d+\.\d+\.\d+$/);
  const steps = workflow.split("\n      - ").filter(step => step.startsWith("uses: actions/setup-node@"));
  assert.ok(steps.length >= 6);
  for (const step of steps) {
    assert.match(step, /^          node-version-file: \.node-version$/m);
    assert.doesNotMatch(step, /^\s*node-version:/m);
  }
});

test("renderer runner rejects successful Blazor skips, missing cases and failed binaries", t => {
  const dir = mkdtempDisposableSync(resolve(tmpdir(), "blazor-runner-"));
  t.after(() => dir.remove());
  const binary = resolve(dir.path, "p4_05_blazor_static-abc123");
  const source = read("crates/atrium-renderer/tests/p4_05_blazor_static.rs");
  const names = [...source.matchAll(/async fn (blazor_static_\w+)\(/g)].map(([, name]) => name);
  assert.equal(names.length, 3);
  const output = names.map(name => `test ${name} ... ok`);
  function run(lines, status = 0, skip = false) {
    writeFileSync(binary, `#!/bin/bash
[[ $1 == --test-threads=1 ]] || exit 9
echo "$@"
cat <<'LOG'
${lines.join("\n")}
LOG
${skip ? "echo 'SKIP: blazor-static real render skipped: .NET SDK is unavailable' >&2" : ""}
exit ${status}
`, { mode: 0o700 });
    return spawnSync("bash", ["scripts/ci/test-runner.sh", binary, "--test-threads=1"], {
      cwd: root, encoding: "utf8", env: { ...process.env, RUNNER_TEMP: dir.path },
    });
  }
  assert.equal(run(output, 0, true).status, 1);
  for (const name of names) assert.equal(run(output.filter(line => !line.includes(name))).status, 1);
  assert.equal(run(output, 7).status, 7);
  const success = run(output);
  assert.equal(success.status, 0, success.stderr);
  assert.match(success.stdout, /--test-threads=1 --show-output --format pretty --color never/);
});

test("containment runner requires both bubblewrap results and preserves binary failures", t => {
  const dir = mkdtempDisposableSync(resolve(tmpdir(), "containment-runner-"));
  t.after(() => dir.remove());
  // Exercise the real pipeline without needing nested namespaces in the Ops job.
  writeFileSync(resolve(dir.path, "runner.sh"), read("scripts/ci/test-runner.sh"));
  writeFileSync(resolve(dir.path, "bubblewrap.sh"), "scope=()\n");
  const binary = resolve(dir.path, "p4_02_snapshot_sandbox-abc123");
  writeFileSync(binary, `#!/bin/bash
[[ "$*" == "--show-output --format pretty --color never" ]] || exit 9
printf '%s\\n' "$RESULTS"
printf '%s\\n' "$DIAGNOSTIC" >&2
exit "$STATUS"
`, { mode: 0o700 });
  const source = read("crates/atrium-renderer/tests/p4_02_snapshot_sandbox.rs");
  const names = [...source.matchAll(/(?:async )?fn (bubblewrap_\w+)\(/g)].map(([, name]) => name);
  assert.equal(names.length, 2);
  const lines = names.map(name => `test ${name} ... ok`);
  function run(results, status = 0, diagnostic = "") {
    const result = spawnSync("bash", ["runner.sh", binary], {
      cwd: dir.path, encoding: "utf8",
      env: { ...process.env, RUNNER_TEMP: dir.path, RESULTS: results.join("\n"),
        STATUS: String(status), DIAGNOSTIC: diagnostic },
    });
    assert.ifError(result.error);
    return result.status;
  }
  assert.equal(run(lines), 0);
  assert.equal(run(lines, 7), 7);
  for (const skip of ["SKIP bubblewrap containment", "SKIP isolated loopback"]) {
    assert.equal(run(lines, 0, skip), 1);
  }
  for (const line of lines) {
    const rest = lines.filter(other => other !== line);
    assert.equal(run(rest), 1, `missing: ${line}`);
    assert.equal(run([...rest, line.replace(/ok$/, "ignored")]), 1, `ignored: ${line}`);
  }
});

test("the renderer finds the probed Chrome binary without its sibling shell launcher", t => {
  const dir = mkdtempDisposableSync(resolve(tmpdir(), "browser-runner-"));
  t.after(() => dir.remove());
  // Inspect the runner's actual bwrap arguments without needing user namespaces in Ops.
  writeFileSync(resolve(dir.path, "runner.sh"), read("scripts/ci/test-runner.sh"));
  writeFileSync(resolve(dir.path, "bubblewrap.sh"), `scope=(/usr/bin/printf '%s\\0')\n`);
  const result = spawnSync("bash", ["runner.sh", "/tests/p4_04_playwright_web-abc123"], {
    cwd: dir.path, encoding: "utf8", env: {
      PATH: process.env.PATH, GITHUB_WORKSPACE: "/tests",
      ATRIUM_RENDERER_BROWSER_BIN: "/opt/google/chrome/chrome",
    },
  });
  assert.equal(result.status, 0, result.stderr);
  const argv = result.stdout.split("\0");
  const bundle = argv[argv.indexOf("/opt/google/chrome") + 1];
  const executable = argv[argv.indexOf("ATRIUM_RENDERER_BROWSER_BIN") + 1];
  assert.equal(bundle, "/browser");
  // The adapter gets only the executable's parent on PATH. The original bundle
  // also contains google-chrome, which the adapter would choose before chrome.
  assert.equal(executable, "/browser-bin/chrome");
  const link = argv.indexOf(executable);
  assert.deepEqual(argv.slice(link - 2, link), ["--symlink", `${bundle}/chrome`]);
  assert.equal(argv[argv.indexOf("PATH") + 1], "/node/bin:/usr/bin");
  for (const flag of ["--unshare-all", "--disable-userns", "--clearenv"]) assert.ok(argv.includes(flag));
});

test("MV3 recordings run serially after installing headed Chromium and private display tools", () => {
  const extension = job("extension");
  assert.match(extension, /runs-on: ubuntu-/);
  assert.doesNotMatch(extension, /xvfb-run|DISPLAY[:=]/);
  const lines = extension.split("\n").map(line => line.trim().replace(/^run: /, ""));
  const install = lines.indexOf("npm ci --prefix apps/extension");
  const browser = lines.indexOf("apps/extension/node_modules/.bin/playwright install --with-deps chromium");
  const tools = lines.findIndex(line => /^sudo apt-get install .*xvfb .*xdotool .*ffmpeg\b/.test(line));
  assert.ok(install >= 0 && browser > install && tools > install);
  for (const suite of ["quota", "duration", "integrity", "panels", "restart"]) {
    const command = `node apps/extension/tests/limits/${suite}/recording.mjs`;
    assert.ok(lines.indexOf(command) > Math.max(browser, tools), command);
  }
});

test("provision the desktop feature graph before offline Rust notice checks on both platforms", () => {
  const rust = job("rust");
  assert.match(rust, /for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do/);
  const provision = rust.indexOf('bash scripts/ci/desktop-graph.sh "$target"');
  assert.ok(provision > rust.indexOf("for target in ") && provision < rust.indexOf("node --test scripts/notices/rust"));
  const script = read("scripts/ci/desktop-graph.sh");
  assert.match(script, /cargo tree --locked --workspace --target "\$1" --edges normal,build --features tauri\/custom-protocol/);
  assert.match(read("scripts/notices/rust.mjs"), /"tree", "--locked", "--offline", "--workspace"/);
});

test("sandbox jobs use the Ubuntu release with a packaged Bubblewrap profile and matching PGDG libraries", () => {
  for (const name of ["rust", "extension"]) {
    const section = job(name);
    assert.match(section, /runs-on: ubuntu-26\.04\b/);
    assert.match(section, /source scripts\/ci\/bubblewrap\.sh/);
    assert.doesNotMatch(section, /sysctl|apparmor_parser|aa-disable|--privileged|continue-on-error/);
  }
  assert.match(read("scripts/ci/bubblewrap.sh"), /--unshare-all --unshare-user --disable-userns/);
  assert.match(job("rust"), /\blibicu78\b.*\blibxml2-16\b/);
  assert.match(read("scripts/ci/legacy-import.sh"), /\/apt resolute-pgdg main/);
});

test("only the workspace test step requires the provisioned PostgreSQL clients", () => {
  const rust = job("rust");
  const step = rust.split("\n      - ").find(s => s.includes("cargo test --locked --workspace --all-targets"));
  assert.match(step, /^          ATRIUM_REQUIRE_PG_TOOLS: '1'$/m);
  assert.equal(workflow.split("ATRIUM_REQUIRE_PG_TOOLS:").length, 2);
  const setup = rust.indexOf("bash scripts/ci/legacy-import.sh");
  assert.ok(setup >= 0 && setup < rust.indexOf(step));
});

test("PGDG logs package names and exact versions from every downloaded archive", () => {
  const script = read("scripts/ci/legacy-import.sh");
  assert.match(script, /download postgresql-17 postgresql-client-17 libpq5\n\s+for package in \*\.deb; do\n\s+dpkg-deb -f "\$package" Package Version\n\s+dpkg-deb -x "\$package" \./);
});

for (const [suite, target, name] of [
  ["desktop-ui", "p6_03_submission_browser", "hub_checks_committed_backlog_and_intake_after_response_loss"],
  ["desktop-ui", "p8_02_brief_browser", "brief_reviews_saved_capture_and_preserves_proposed_knowledge"],
  ["ops", "p3_09_ops_browser", "ops_reloads_interrupted_install_after_losing_abandon_response"],
]) {
  test(`${target} requires the exact ignored PostgreSQL browser scenario`, () => {
    const section = job(suite).replaceAll(/\\\n\s+/g, "");
    const command = `cargo test --locked -p atrium-server --test ${target} -- --ignored --exact ${name} `;
    const step = section.split("\n      - ").find(step => step.includes(command));
    assert.ok(step, command);
    assert.ok(rustTests(`tests/${target}`).includes(name));
    for (const dependency of ["npm ci --prefix apps/desktop", "playwright install --with-deps chromium"]) {
      assert.ok(section.indexOf(dependency) >= 0 && section.indexOf(dependency) < section.indexOf(command));
    }
    assert.match(step, /shell: bash/);
    assert.match(step, /TEST_DATABASE_URL: \*test-url/);
    const log = step.match(/\| tee "(\$RUNNER_TEMP\/[\w-]+\.log)"/)?.[1];
    assert.ok(log);
    assert.ok(step.includes(`grep -Fq 'test ${name} ... ' "${log}"`));
    assert.ok(step.includes(`grep -Fq 'test result: ok. 1 passed; 0 failed; 0 ignored;' "${log}"`));
  });
}

test("Ops checks the clean checkout, then tests the production build", () => {
  const lines = job("ops").split("\n").map(line => line.trim());
  const install = lines.indexOf("npm ci --prefix apps/ops");
  const probe = lines.indexOf("ATRIUM_CHECK_CLEAN_OPS=1 node --test scripts/ci/tests/coverage.test.mjs");
  const build = lines.indexOf("npm run build --prefix apps/ops");
  const suite = lines.findIndex(line => line.includes("npm test --prefix apps/ops"));
  assert.ok(install >= 0 && install < probe && probe < build && build < suite);
  assert.match(lines[suite], /^ATRIUM_OPS_REQUIRE_DIST=1 npm test --prefix apps\/ops\b/);
  const scripts = JSON.parse(read("apps/ops/package.json")).scripts;
  assert.match(scripts.build, /\bvite build\b/);
  assert.equal(scripts.test, "vitest run");
});

// Only the clean Ops job has both installed dependencies and an absent dist.
if (process.env.ATRIUM_CHECK_CLEAN_OPS === "1") {
  test("missing Ops dist is an explicit skip locally and a failure when required", t => {
    const cwd = resolve(root, "apps/ops");
    assert.ok(!existsSync(resolve(cwd, "dist/index.html")));
    const dir = mkdtempDisposableSync(resolve(tmpdir(), "ops-coverage-"));
    t.after(() => dir.remove());
    for (const required of ["0", "1"]) {
      const output = resolve(dir.path, `${required}.json`);
      const result = spawnSync(process.execPath, [
        "node_modules/vitest/vitest.mjs", "run", "tests/p7_02_i18n_theme_kb.test.tsx",
        "-t", "CSP-compatible static shell", "--reporter=json", `--outputFile=${output}`,
      ], { cwd, encoding: "utf8", env: { ...process.env, ATRIUM_OPS_REQUIRE_DIST: required } });
      assert.equal(result.status, Number(required), result.stderr + result.stdout);
      const report = JSON.parse(readFileSync(output, "utf8"));
      const checks = report.testResults.flatMap(file => file.assertionResults)
        .filter(check => check.title.includes("CSP-compatible static shell"));
      assert.equal(checks.length, 1);
      if (required === "1") {
        assert.equal(checks[0].status, "failed");
        assert.match(checks[0].failureMessages.join("\n"), /Missing apps\/ops\/dist\/index.html/);
      } else {
        assert.match(checks[0].status, /^(pending|skipped)$/);
      }
    }
  });
}

test("Windows checks formatting and committed schemas from the workspace root", () => {
  const steps = job("windows-native").split("\n      - ");
  const setup = steps.findIndex(step => step.includes("dtolnay/rust-toolchain@"));
  assert.ok(setup > 0);
  assert.match(steps[setup], /components: rustfmt\b/);
  for (const command of ["cargo fmt --all -- --check", "cargo test --locked -p atrium-contracts --test schema_export"]) {
    const index = steps.findIndex(step => step.trimEnd().endsWith(`\n        run: ${command}`));
    assert.ok(index > setup, command);
    assert.doesNotMatch(steps[index], /working-directory:|continue-on-error:/);
  }
});

test("Windows provisions Media Foundation before requiring the real in-memory AVC test", () => {
  const steps = job("windows-native").split("\n      - ");
  const setup = steps.findIndex(step => step.includes("Get-WindowsFeature Server-Media-Foundation"));
  const engine = steps.findIndex(step => step.includes("cargo test --locked -p atrium-windows-capture --all-targets"));
  assert.ok(setup > 0 && engine > setup);
  assert.match(steps[setup], /Install-WindowsFeature Server-Media-Foundation/);
  assert.match(steps[setup], /throw /);
  assert.doesNotMatch(steps[setup] + steps[engine], /continue-on-error|--skip|--exclude/);
  assert.match(steps[engine], /encoder::tests::synthetic_nv12_produces_one_avc_track_in_memory \.\.\. ok/);
});

test("Windows reparse point test fails in CI before allowing a local privilege skip", () => {
  const source = read("apps/desktop/src-tauri/crates/atrium-windows-capture/src/privacy/tests.rs");
  const failure = source.split("if let Err(error) = symlink_file(&path, &link) {")[1]?.split("return;")[0];
  assert.ok(failure);
  assert.match(failure, /assert_eq!\(error\.raw_os_error\(\), Some\(1314\)\)/);
  assert.match(failure, /assert!\(\s*std::env::var_os\("CI"\)\.is_none\(\)/);
  assert.match(failure, /writeln!\(\s*std::io::stderr\(\),\s*"SKIP: .*1314/);
});

test("native jobs select Linux P6, synthetic MP4 and both Windows Capture configurations", () => {
  const linux = job("desktop-ui").split("\n      - ").find(step => step.includes("--test p5_05_capture_mp4"));
  assert.match(linux, /working-directory: apps\/desktop\/src-tauri/);
  assert.match(linux, /^ +cargo test --locked -p atrium-desktop --all-targets$/m);
  assert.match(linux.replaceAll(/\\\n\s+/g, ""), /--test p5_05_capture_mp4 -- --include-ignored\b/);
  for (const target of ["p6_01_profile_save", "p6_07_updater", "p6_07_version_policy"]) {
    assert.match(read(`apps/desktop/src-tauri/tests/${target}.rs`), /#\[(tokio::)?test\]/);
  }
  const windows = job("windows-native");
  assert.match(windows, /runs-on: windows-latest/);
  assert.doesNotMatch(windows, /secrets\.|signer|publish|tauri build|workflow_dispatch/);
  assert.match(windows, /cargo test --locked -p atrium-windows-capture --all-targets/);
  for (const feature of ["", " --features windows-recording"]) {
    const command = `cargo test --locked -p atrium-desktop${feature}`;
    assert.ok(windows.includes(`${command} --lib capture::`));
    assert.ok(windows.includes(`${command} --test p5_05_capture --test p5_05_capture_backend`));
  }
  for (const path of ["tests/p5_05_capture_backend.rs", "src/capture/windows_video.rs"]) {
    const names = [...read(`apps/desktop/src-tauri/${path}`).matchAll(/#\[test\]\s+fn (\w+)/g)];
    assert.ok(names.some(([, name]) => windows.includes(`::${name} ... ok`)), path);
  }
});

function rustTests(path, prefix = "") {
  const source = read(`crates/atrium-server/${path}.rs`);
  return [...source.matchAll(/#\[(?:tokio::)?test\]\s*(?:#\[ignore[^\n]*\]\s*)?(?:async )?fn (\w+)/g)]
    .map(([, name]) => prefix + name);
}

test("decoder runs the actual named contact, MP4 and worker video tests including ignored cases", () => {
  assert.match(job("rust"), /run: bash scripts\/ci\/decoder\.sh/);
  const decoder = read("scripts/ci/decoder.sh");
  assert.match(decoder, /cargo test --locked -p atrium-server "\$@" -- \\\n\s+--include-ignored/);
  const suites = [...decoder.matchAll(/^run_suite (.+) <<'TESTS'\n([^]*?)\nTESTS$/gm)]
    .map(([, args, names]) => [args, names.split("\n").sort()]);
  const contact = ["sandbox", "tests", "webm"].flatMap(module =>
    rustTests(`src/visual/derivation/contact/${module}`, `visual::derivation::contact::${module}::`));
  const video = "browser::video::studio_video_browser";
  assert.deepEqual(suites, [
    ["--lib visual::derivation::contact::", contact.sort()],
    ["--test p5_02_contact", rustTests("tests/p5_02_contact").sort()],
    ["--test p5_02_video_headers", rustTests("tests/p5_02_video_headers").sort()],
    [`--test p5_06_worker_proof ${video}`, rustTests("tests/p5_06_worker_proof/video", "browser::video::")],
  ]);
  assert.ok(suites[2][1].includes("mp4_with_trailing_moov_and_audio_first"));
  assert.deepEqual(suites[3][1], [video]);
});

test("the MV3 preview job verifies the sandboxed FFmpeg and synthetic frames before browser intake", () => {
  const step = job("extension").split("\n      - ").find(s => s.includes("ATRIUM_VISUAL_WEBM_CONTACT_SHEETS: '1'"));
  const check = step.indexOf("bash scripts/ci/decoder.sh --preflight");
  assert.ok(check >= 0 && check < step.indexOf("npm run test:browser"));
  const decoder = read("scripts/ci/decoder.sh");
  const stop = decoder.indexOf('if [[ ${1:-} == --preflight ]]');
  assert.ok(stop > decoder.indexOf("::tests::real_webm_contact_sheet\n") &&
    stop < decoder.indexOf("run_suite --test p5_02_contact"));
});

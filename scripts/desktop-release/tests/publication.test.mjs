import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const root = new URL("../../../", import.meta.url);
const workflow = readFileSync(new URL(".github/workflows/desktop-release.yml", root), "utf8");
const [validate, windows, packaging] = workflow.split(/^  (?:windows-tauri-check|package-windows):$/m);

test("only publication provisions and checks notices before signing", () => {
  const condition = "if: ${{ inputs.publish && !inputs.dry_run }}";
  assert.match(validate, /runs-on: ubuntu-latest/);
  assert.doesNotMatch(validate, /secrets\.|continue-on-error|environment:/);
  const steps = validate.split(/^      - name: /m);
  const setup = steps.findIndex(step => step.includes("dtolnay/rust-toolchain@"));
  const gate = steps.findIndex(step => step.includes("run: bash scripts/ci/desktop-notices.sh"));
  assert.ok(setup > 0 && gate > setup, "missing publication prerequisites or gate");
  for (const i of [setup, gate]) assert.equal(steps[i].split("\n")[1].trim(), condition);
  assert.match(packaging, /needs: \[validate, windows-tauri-check\]/);
  assert.doesNotMatch(packaging, /windows-recording/);
});

test("Windows recording requires a passing Tauri unit test", () => {
  assert.match(windows, /--features windows-recording --lib capture::windows_video:: .*--color never/);
  assert.ok(windows.includes("test result: ok\\. [1-9][0-9]* passed;"));
  assert.match(windows, /if \(-not .* -match .*\) \{ throw /);
});

test("notice checks consume each generated report and propagate either CLI failure", {
  skip: process.platform === "win32" && "publication runs under Linux Bash",
}, () => {
  const commands = ["scripts/notices/assets.mjs", "scripts/notices/rust.mjs desktop windows", "scripts/notices/web.mjs"];
  const run = fail => spawnSync("/bin/bash", ["-c", `
    npm() { echo "npm $*"; }
    cargo() {
      echo "cargo $*" >&2
      [[ "$1" != "$FAIL" ]]
    }
    node() {
      local args="$*"
      echo "node $args" >&2
      if [[ $args == *" --check" ]]; then
        read -r report && [[ "$report" == "\${args% --check}" ]] || return 2
      else
        echo "$*"
      fi
      [[ "$*" != "$FAIL" ]]
    }
    source scripts/ci/desktop-notices.sh
  `], { cwd: root, env: { PATH: "/nonexistent", FAIL: fail }, encoding: "utf8" });
  const ok = run("");
  assert.equal(ok.status, 0, ok.stderr);
  for (const dir of ["packages/tokens", "packages/annotations", "packages/ui", "apps/desktop", "apps/ops"]) {
    assert.ok(ok.stdout.includes(`npm ci --prefix ${dir}`), dir);
  }
  assert.ok(ok.stderr.includes("cargo fetch --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --target x86_64-pc-windows-msvc"));
  assert.ok(ok.stderr.includes("cargo tree --locked --workspace --target x86_64-pc-windows-msvc --edges normal,build --features tauri/custom-protocol"));
  for (const phase of ["fetch", "tree"]) {
    const failed = run(phase);
    assert.notEqual(failed.status, 0);
    assert.doesNotMatch(failed.stderr, /node scripts\/notices/);
  }
  for (const cmd of commands) {
    for (const args of [cmd, `${cmd} --check`]) {
      assert.ok(ok.stderr.split("\n").includes(`node ${args}`));
      assert.notEqual(run(args).status, 0, args);
    }
  }
});

import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { lintNoRawColors } from "@atrium/tokens";
import { captureRouteDescriptor } from "../src/modules/capture/index";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktopRoot = path.resolve(here, "..");
const captureUiRoot = path.join(desktopRoot, "src", "modules", "capture");
const tauriRoot = path.join(desktopRoot, "src-tauri");
const captureRustRoot = path.join(tauriRoot, "src", "capture");

function collectFiles(dir: string, extensions: string[]): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const stats = statSync(full);
    if (stats.isDirectory()) {
      files.push(...collectFiles(full, extensions));
    } else if (extensions.some((extension) => entry.endsWith(extension))) {
      files.push(full);
    }
  }
  return files;
}

describe("P5-05 desktop capture security gates (static)", () => {
  it("keeps capture UI free of browser persistence, raw HTML injection, console logging and token fixtures", () => {
    const files = collectFiles(captureUiRoot, [".ts", ".tsx", ".css"]);
    expect(files.length).toBeGreaterThanOrEqual(12);
    const violations: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      const relative = path.relative(desktopRoot, file);
      for (const [label, pattern] of [
        ["localStorage", /\blocalStorage\b/],
        ["sessionStorage", /\bsessionStorage\b/],
        ["indexedDB", /\bindexedDB\b/],
        ["document.cookie", /\bdocument\.cookie\b/],
        ["dangerouslySetInnerHTML", /dangerouslySetInnerHTML/],
        ["innerHTML", /\.innerHTML\b/],
        ["console logging", /\bconsole\.(log|info|warn|error|debug)\s*\(/],
        ["window.open", /\bwindow\.open\s*\(/],
        ["worker route", /\/api\/v1\/worker\//],
        ["token query parameter", /[?&](access_token|token|pat|authorization)=/i],
        ["token fixture", /atr_(pat|agt)_[A-Za-z0-9_-]{8,}/],
      ] as const) {
        if (pattern.test(source)) violations.push(`${relative}: ${label}`);
      }
    }
    expect(violations).toEqual([]);
    // P6-05 adds the connection/pairing surface under `modules/capture/connection`; it is
    // included in the same persistence/logging/token-fixture security scan above.
    expect(
      readdirSync(captureUiRoot).some((entry) => entry === "connection"),
    ).toBe(true);
  });

  it("contains no raw color literals in capture source or P5-05 tests", () => {
    const files = [
      ...collectFiles(captureUiRoot, [".ts", ".tsx"]),
      ...collectFiles(path.join(desktopRoot, "tests"), [".ts", ".tsx"]).filter((file) =>
        path.basename(file).startsWith("p5_05_"),
      ),
    ];
    const findings: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      const results = lintNoRawColors(source);
      for (const finding of results) {
        findings.push(
          `${path.relative(desktopRoot, file)}:${finding.line}: ${finding.message ?? JSON.stringify(finding)}`,
        );
      }
    }
    expect(findings).toEqual([]);
  });

  it("keeps the Rust capture module free of raw shell execution, unsafe code and secret fixtures", () => {
    const files = collectFiles(captureRustRoot, [".rs"]);
    expect(files.length).toBeGreaterThanOrEqual(10);
    const violations: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      const relative = path.relative(tauriRoot, file);
      const normalizedRelative = relative.split(path.sep).join("/");
      // The real Windows GDI/RegisterHotKey backend necessarily calls Win32 APIs through
      // `unsafe`; confine that exception to capture/windows.rs (all other capture Rust files
      // remain unsafe-free and no capture module may spawn shell/processes).
      const allowWin32Unsafe = normalizedRelative.endsWith("src/capture/windows.rs");
      for (const [label, pattern] of [
        ["std::process::Command", /std::process::Command/],
        ["Command::new", /Command::new\s*\(/],
        ["shell executable", /cmd\.exe|\/bin\/sh|powershell/i],
        ...(allowWin32Unsafe
          ? []
          : ([
              ["unsafe block", /\bunsafe\s*\{/],
              ["unsafe fn", /\bunsafe\s+fn\b/],
            ] as const)),
        ["localStorage", /localStorage/],
      ] as const) {
        if (pattern.test(source)) violations.push(`${relative}: ${label}`);
      }
      if (!relative.endsWith("redaction.rs") && /atr_(pat|agt)_[A-Za-z0-9_-]{8,}/.test(source)) {
        violations.push(`${relative}: token fixture in production source`);
      }
      if (!relative.endsWith("redaction.rs") && /\batr_(pat|agt)_\b/.test(source)) {
        violations.push(`${relative}: token prefix literal outside redaction`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("registers capture commands, keeps capture capability least-privilege and CSP tight", () => {
    const lib = readFileSync(path.join(tauriRoot, "src", "lib.rs"), "utf8");
    expect(lib).toContain("pub mod capture;");
    expect(lib).toContain("app.manage(capture::CaptureState::new(capture_data_dir));");
    for (const command of [
      "capture_capabilities",
      "capture_list_sources",
      "capture_snapshot",
      "capture_thumbnail",
      "capture_video_start",
      "capture_video_finished",
      "capture_video_stop",
      "capture_video_cancel",
      "capture_hotkey_status",
      "capture_hotkey_register",
      "capture_hotkey_unregister",
      "capture_draft_save",
      "capture_draft_load",
      "capture_draft_list",
      "capture_draft_delete",
      "capture_upload",
      "capture_intake_create_task",
      "capture_intake_attach",
    ]) {
      expect(lib).toContain(`capture::commands::${command}`);
    }

    const capability = JSON.parse(
      readFileSync(path.join(tauriRoot, "capabilities", "capture.json"), "utf8"),
    ) as { identifier: string; windows: string[]; permissions: string[] };
    expect(capability.identifier).toBe("atrium-capture");
    expect(capability.windows).toEqual(["capture"]);
    expect(capability.permissions).toEqual(["core:default"]);

    const config = JSON.parse(
      readFileSync(path.join(tauriRoot, "tauri.conf.json"), "utf8"),
    ) as { app: { withGlobalTauri: boolean; security: { csp: string } } };
    expect(config.app.withGlobalTauri).toBe(false);
    const csp = config.app.security.csp;
    expect(csp).toContain("default-src 'self'");
    expect(csp).toContain("script-src 'self'");
    expect(csp).not.toContain("'unsafe-eval'");
    expect(csp).not.toContain("https:");
    expect(csp).not.toContain("ws:");
    const connect = csp
      .split(";")
      .map((part) => part.trim())
      .find((part) => part.startsWith("connect-src"))!;
    for (const token of connect.split(/\s+/).slice(1)) {
      expect(["'self'", "ipc:", "http://ipc.localhost"]).toContain(token);
    }
  });

  it("exposes the route descriptor/handoff and uses only the local annotations dependency", () => {
    expect(captureRouteDescriptor.id).toBe("capture");
    expect(captureRouteDescriptor.windowLabel).toBe("capture");
    expect(captureRouteDescriptor.labelKey).toBe("capture.title");
    expect(captureRouteDescriptor.matches("capture")).toBe(true);
    expect(captureRouteDescriptor.matches("hub")).toBe(false);
    expect(typeof captureRouteDescriptor.component).toBe("function");

    const pkg = JSON.parse(
      readFileSync(path.join(desktopRoot, "package.json"), "utf8"),
    ) as { dependencies: Record<string, string> };
    expect(pkg.dependencies["@atrium/annotations"]).toBe("file:../../packages/annotations");
    expect(Object.keys(pkg.dependencies).sort()).toEqual([
      "@atrium/annotations",
      "@atrium/tokens",
      "@atrium/ui",
      "@dagrejs/dagre",
      "@tanstack/react-query",
      "@tanstack/react-virtual",
      "@tauri-apps/api",
      "@xyflow/react",
      "dompurify",
      "lucide-react",
      "react",
      "react-dom",
      "zod",
    ]);
    const readme = readFileSync(path.join(captureUiRoot, "README.md"), "utf8");
    expect(readme).toContain("captureRouteDescriptor");
    expect(readme).toContain("createTauriCaptureModuleDefaults");
    expect(readme).toContain("connection/**");
  });
});

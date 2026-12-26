import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const desktopRoot = process.cwd();
const tauriRoot = path.join(desktopRoot, "src-tauri");

function readJson<T>(file: string): T {
  return JSON.parse(readFileSync(file, "utf8")) as T;
}

describe("Tauri v2 desktop configuration", () => {
  const config = readJson<{
    productName: string;
    version: string;
    identifier: string;
    build: {
      beforeDevCommand: string;
      beforeBuildCommand: string;
      devUrl: string;
      frontendDist: string;
    };
    app: {
      withGlobalTauri: boolean;
      security: { csp: string };
      windows: Array<{
        label: string;
        title: string;
        width: number;
        height: number;
        minWidth: number;
        minHeight: number;
      }>;
    };
    bundle: { active: boolean; targets: string[]; icon: string[] };
  }>(path.join(tauriRoot, "tauri.conf.json"));

  it("pins the frozen app identifier and window builder defaults", () => {
    expect(config.productName).toBe("Atrium");
    expect(config.identifier).toBe("dev.erikibolya.atrium");
    expect(config.version).toBe(readJson<{version:string}>(path.join(desktopRoot, "package.json")).version);
    expect(config.build.devUrl).toBe("http://127.0.0.1:1420");
    expect(config.build.frontendDist).toBe("../dist");
    expect(config.build.beforeDevCommand).toBe("npm run dev");
    expect(config.build.beforeBuildCommand).toBe("npm run build");
  });

  it("keeps a non-null CSP and disables the global Tauri API", () => {
    expect(config.app.withGlobalTauri).toBe(false);
    expect(typeof config.app.security.csp).toBe("string");
    expect(config.app.security.csp.length).toBeGreaterThan(0);
    expect(config.app.security.csp).toContain("default-src 'self'");
    expect(config.app.security.csp).toContain("script-src 'self'");
  });

  it("plays private video previews only from local blob URLs", () => {
    const directives = config.app.security.csp.split(";").map(item => item.trim());
    expect(directives.filter(item => item.startsWith("media-src"))).toEqual(["media-src blob:"]);
    expect(directives).toContain("connect-src 'self' ipc: http://ipc.localhost");
  });

  it("declares the primary hub window", () => {
    const hub = config.app.windows.find((window) => window.label === "hub");
    expect(hub).toBeDefined();
    expect(hub?.title).toBe("Atrium");
    expect(hub?.width).toBeGreaterThanOrEqual(1200);
    expect(hub?.height).toBeGreaterThanOrEqual(800);
    expect(hub?.minWidth).toBeGreaterThanOrEqual(960);
    expect(hub?.minHeight).toBeGreaterThanOrEqual(600);
  });

  it("references existing placeholder bundle icons", () => {
    expect(config.bundle.active).toBe(true);
    expect(config.bundle.targets).toContain("nsis");
    expect(config.bundle.icon.length).toBeGreaterThan(0);
    for (const icon of config.bundle.icon) {
      expect(existsSync(path.join(tauriRoot, icon))).toBe(true);
    }
  });

  it("defines least-privilege capabilities for each window label", () => {
    for (const label of ["hub", "studio", "capture", "brief"]) {
      const capability = readJson<{
        identifier: string;
        windows: string[];
        permissions: string[];
      }>(path.join(tauriRoot, "capabilities", `${label}.json`));
      expect(capability.identifier).toBe(`atrium-${label}`);
      expect(capability.windows).toContain(label);
      expect(capability.permissions).toContain("core:default");
      expect(capability.permissions.every((permission) => permission.startsWith("core:"))).toBe(
        true,
      );
    }
  });

  it("keeps the Tauri app a separate Cargo workspace with pinned crate versions", () => {
    const cargo = readFileSync(path.join(tauriRoot, "Cargo.toml"), "utf8");
    expect(cargo).toMatch(/^\[workspace\]/m);
    expect(cargo).toContain('name = "atrium-desktop"');
    expect(cargo).toContain('tauri = { version = "=2.13.1"');
    expect(cargo).toContain('tauri-build = { version = "=2.8.1"');
    expect(existsSync(path.join(tauriRoot, "build.rs"))).toBe(true);
    expect(existsSync(path.join(tauriRoot, "src", "main.rs"))).toBe(true);
    expect(existsSync(path.join(tauriRoot, "src", "lib.rs"))).toBe(true);
    expect(existsSync(path.join(tauriRoot, "src", "tray.rs"))).toBe(true);
    const lib = readFileSync(path.join(tauriRoot, "src", "lib.rs"), "utf8");
    expect(lib).toContain("generate_context!");
    expect(lib).toContain("tray::setup_tray");
    expect(readFileSync(path.join(tauriRoot, "build.rs"), "utf8")).toContain(
      "tauri_build::build()",
    );
  });
});

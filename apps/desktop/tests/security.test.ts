import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { getBuiltInTheme } from "@atrium/tokens";

import { AtriumApiClient, buildQuery, createBridgeTransport } from "../src/lib/api/client";
import { AtriumApiError, toAtriumApiError } from "../src/lib/api/errors";
import type { TauriDeps, TauriChannelLike } from "../src/lib/runtime/tauri";
import { createTauriNativeBridge } from "../src/lib/runtime/tauri";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktopRoot = path.resolve(here, "..");
const srcRoot = path.join(desktopRoot, "src");
const tauriRoot = path.join(desktopRoot, "src-tauri");

function collectSourceFiles(dir: string, extensions: string[]): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const stats = statSync(full);
    if (stats.isDirectory()) {
      files.push(...collectSourceFiles(full, extensions));
    } else if (extensions.some((extension) => entry.endsWith(extension))) {
      files.push(full);
    }
  }
  return files;
}

describe("desktop security gates (static)", () => {
  it("never uses localStorage/sessionStorage, cookies, raw HTML injection or console logging in app source", () => {
    const files = collectSourceFiles(srcRoot, [".ts", ".tsx"]).filter(
      (file) => !file.includes(`${path.sep}modules${path.sep}`),
    );
    expect(files.length).toBeGreaterThan(30);
    const violations: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      const relative = path.relative(desktopRoot, file);
      for (const [label, pattern] of [
        ["localStorage", /\blocalStorage\s*[.[]/],
        ["sessionStorage", /\bsessionStorage\s*[.[]/],
        ["document.cookie", /\bdocument\.cookie\b/],
        ["dangerouslySetInnerHTML", /dangerouslySetInnerHTML/],
        ["console logging", /\bconsole\.(log|info|warn|error|debug)\s*\(/],
        ["window.open", /\bwindow\.open\s*\(/],
      ] as const) {
        if (pattern.test(source)) violations.push(`${relative}: ${label}`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("keeps credential storage and URLs out of the WebView source (no token URLs)", () => {
    const files = collectSourceFiles(srcRoot, [".ts", ".tsx"]).filter(
      (file) => !file.includes(`${path.sep}modules${path.sep}`),
    );
    const violations: string[] = [];
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      const relative = path.relative(desktopRoot, file);
      if (/[?&](access_token|token|pat|authorization)=/i.test(source)) {
        violations.push(`${relative}: token query parameter`);
      }
      if (/\/api\/v1\/worker\//.test(source)) {
        violations.push(`${relative}: worker route referenced by desktop UI`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("keeps the Rust shell free of raw shell strings and narrow CSP/capabilities", () => {
    const rustFiles = collectSourceFiles(path.join(tauriRoot, "src"), [".rs"]);
    for (const file of rustFiles) {
      const source = readFileSync(file, "utf8");
      const testSplit = source.split("#[cfg(test)]")[0]!;
      expect(testSplit, path.basename(file)).not.toMatch(/std::process::Command|Command::new\(/);
      expect(testSplit, path.basename(file)).not.toMatch(/cmd\.exe|\/bin\/sh|powershell/);
      const launches = testSplit.match(/\b(?:posix_spawnp?|f?execv\w*)\s*\(/g) ?? [];
      if (file === path.join(tauriRoot, "src/updater/native/linux.rs")) {
        expect(launches).toEqual(["execv(", "posix_spawn("]);
        expect(testSplit).toContain("execv(&executable(file), &[name])");
        expect(testSplit).toMatch(/posix_spawn\(\s*executable\(file\)\.as_c_str\(\),/);
        expect(testSplit).toContain('&[c"atrium-desktop", c"--version"]');
      } else {
        expect(launches, path.basename(file)).toEqual([]);
      }
    }
    const config = JSON.parse(
      readFileSync(path.join(tauriRoot, "tauri.conf.json"), "utf8"),
    ) as {
      identifier: string;
      app: { withGlobalTauri: boolean; security: { csp: string } };
    };
    expect(config.identifier).toBe("dev.erikibolya.atrium");
    expect(config.app.withGlobalTauri).toBe(false);
    expect(config.app.security.csp).toContain("default-src 'self'");
    expect(config.app.security.csp).toContain("script-src 'self'");
    expect(config.app.security.csp).not.toContain("'unsafe-eval'");
    expect(config.app.security.csp).not.toContain("https:");
    expect(config.app.security.csp).not.toContain("ws:");
    for (const label of ["hub", "studio", "capture", "brief"]) {
      const cap = JSON.parse(
        readFileSync(path.join(tauriRoot, "capabilities", `${label}.json`), "utf8"),
      ) as { identifier: string; windows: string[]; permissions: string[] };
      expect(cap.identifier).toBe(`atrium-${label}`);
      expect(cap.windows).toEqual([label]);
      expect(cap.permissions).toEqual(["core:default"]);
    }
    // Keyring target is frozen and credential fields are never present in settings types.
    const authSource = readFileSync(path.join(tauriRoot, "src", "auth.rs"), "utf8");
    expect(authSource).toContain('KEYRING_SERVICE: &str = "dev.erikibolya.atrium"');
    expect(authSource).toContain("keyring::Entry::new");
    const settingsSource = readFileSync(path.join(tauriRoot, "src", "settings.rs"), "utf8");
    const settingsProduction = settingsSource.split("#[cfg(test)]")[0]!;
    expect(settingsProduction).not.toMatch(/pub\s+\w*token\w*\s*:/i);
    expect(settingsProduction).not.toMatch(/pub\s+\w*password\w*\s*:/i);
    expect(settingsProduction).not.toMatch(/csrf/i);
  });
});

describe("Tauri bridge IPC mapping", () => {
  function setupBridge() {
    const calls: Array<{ command: string; args: Record<string, unknown> | undefined }> = [];
    const listeners: Array<{ event: string; handler: (event: { payload: unknown }) => void }> = [];
    const channels: Array<TauriChannelLike<unknown>> = [];
    let nextResult: (command: string, args?: Record<string, unknown>) => unknown = () => undefined;
    const deps: TauriDeps = {
      invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args });
        return nextResult(command, args);
      }),
      listen: vi.fn(async (event, handler) => {
        listeners.push({ event, handler });
        return () => undefined;
      }),
      createChannel: <T,>() => {
        const channel: TauriChannelLike<T> = { onmessage: null };
        channels.push(channel as TauriChannelLike<unknown>);
        return channel;
      },
    };
    return {
      bridge: createTauriNativeBridge(deps),
      calls,
      listeners,
      channels,
      setResult: (fn: typeof nextResult) => {
        nextResult = fn;
      },
    };
  }

  it("sends only an opaque offer id and window readiness to the native updater", async () => {
    const { bridge, calls } = setupBridge();
    await bridge.updaterCheck();
    await bridge.updaterCheck(true);
    await bridge.updaterInstall("offer-1");
    await bridge.updaterInstallResult("offer-1");
    await bridge.updaterReady("request-1", false);
    expect(calls).toEqual([
      { command: "updater_check", args: undefined },
      { command: "updater_check", args: { startup: true } },
      { command: "updater_install", args: { offerId: "offer-1" } },
      { command: "updater_install_result", args: { offerId: "offer-1" } },
      { command: "updater_ready", args: { requestId: "request-1", ready: false } },
    ]);
  });

  it("maps command args (camelCase) and nested wire structs (snake_case) precisely", async () => {
    const { bridge, calls, setResult } = setupBridge();
    setResult((command) => {
      if (command === "settings_get") {
        return { version: 1, locale: "en", profiles: [] };
      }
      if (command === "settings_update") {
        return { version: 1, locale: "cs", profiles: [] };
      }
      if (command === "server_test") {
        return { ok: true, status: 200, server_url: "http://127.0.0.1:8080" };
      }
      if (command === "window_set_theme") return undefined;
      return undefined;
    });
    await bridge.settingsGet();
    await bridge.settingsUpdate({ locale: "cs" });
    await bridge.serverTest("http://127.0.0.1:8080");
    await bridge.profileSave({ name: "Work", server_url: "https://work.example.test" });
    await bridge.profileRemove("profile-1");
    await bridge.profileSetActive("profile-1");
    await bridge.authStatus("profile-1");
    await bridge.authStatus();
    const serverUrl = "https://work.example.test";
    const owner = { profileId: "profile-1", serverUrl, accountId: "account-a" };
    await bridge.authLoginPat("profile-1", "atr_pat_TEST_0123456789abcdef", serverUrl);
    await bridge.authLoginPassword("profile-1", "erik@example.test", "secret", serverUrl);
    await bridge.authLogout("profile-1", true, owner);
    await bridge.eventsCloseAll(owner);
    await bridge.apiRequest("profile-1", {
      method: "POST",
      path: "/api/v1/tasks/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01/queue",
      body: { priority: "high" },
    });
    const lightBackground = getBuiltInTheme("atrium-light")!.tokens.surfaces["bg-window"];
    await bridge.windowSetTheme({
      appearance: "light",
      background: lightBackground,
      theme_id: "atrium-light",
    });
    await bridge.windowOpen("studio");
    await bridge.windowControl("minimize", "hub");
    await bridge.externalOpen("https://docs.example.test/path");
    await bridge.notificationShow({ title: "Review ready", body: "A task awaits review." });
    await bridge.traySetBadge(2, 1);

    const find = (command: string, index = 0) =>
      calls.filter((call) => call.command === command)[index]?.args;

    expect(find("settings_update")).toEqual({ patch: { locale: "cs" } });
    expect(find("server_test")).toEqual({ serverUrl: "http://127.0.0.1:8080" });
    expect(find("profile_save")).toEqual({
      input: { name: "Work", server_url: "https://work.example.test" },
    });
    expect(find("profile_remove")).toEqual({ profileId: "profile-1" });
    expect(find("profile_set_active")).toEqual({ profileId: "profile-1" });
    expect(find("auth_status", 0)).toEqual({ profileId: "profile-1" });
    expect(find("auth_status", 1)).toEqual({ profileId: null });
    expect(find("auth_login_pat")).toEqual({
      profileId: "profile-1",
      serverUrl,
      token: "atr_pat_TEST_0123456789abcdef",
    });
    expect(find("auth_login_password")).toEqual({
      profileId: "profile-1",
      serverUrl,
      email: "erik@example.test",
      password: "secret",
    });
    expect(find("auth_logout")).toEqual({ profileId: "profile-1", revoke: true, owner });
    expect(find("events_close_all")).toEqual({ owner });
    expect(find("api_request")).toEqual({
      profileId: "profile-1",
      request: {
        method: "POST",
        path: "/api/v1/tasks/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01/queue",
        body: { priority: "high" },
      },
    });
    expect(find("window_set_theme")).toEqual({
      request: { appearance: "light", background: lightBackground, theme_id: "atrium-light" },
    });
    expect(find("window_open")).toEqual({ label: "studio" });
    expect(find("window_control")).toEqual({ action: "minimize", label: "hub" });
    expect(find("external_open")).toEqual({ url: "https://docs.example.test/path" });
    expect(find("notification_show")).toEqual({
      request: { title: "Review ready", body: "A task awaits review." },
    });
    expect(find("tray_set_badge")).toEqual({ unread: 2, needsAttention: 1 });

    // Tokens never appear in command arguments other than the dedicated login command.
    for (const call of calls) {
      if (call.command === "auth_login_pat" || call.command === "auth_login_password") continue;
      const serialized = JSON.stringify(call.args ?? {});
      expect(serialized).not.toContain("atr_pat_TEST_");
      expect(serialized).not.toContain('"secret"');
    }
  });

  it("streams events over a Tauri Channel and closes via events_close", async () => {
    const { bridge, calls, channels, setResult } = setupBridge();
    setResult((command) => (command === "events_open" ? 9 : undefined));
    const owner = { profileId: "profile-1", serverUrl: "https://work.example.test", accountId: "account-a" };
    const received: unknown[] = [];
    const close = await bridge.eventsOpen(
      {
        stream_id: "sse:account:profile-1:1",
        profile_id: "profile-1",
        path: "/api/v1/me/events",
        last_event_id: 7,
      },
      (message) => received.push(message),
      owner,
    );
    expect(findEventsOpenArgs(calls)).toEqual({
      owner,
      request: {
        stream_id: "sse:account:profile-1:1",
        profile_id: "profile-1",
        path: "/api/v1/me/events",
        last_event_id: 7,
      },
      onEvent: expect.any(Object),
    });
    expect(channels).toHaveLength(1);
    expect(calls[0]!.args?.onEvent).toBe(channels[0]);
    channels[0]!.onmessage?.({ kind: "chunk", data: "data: {}\n\n" });
    channels[0]!.onmessage?.({ kind: "closed", status: 200 });
    expect(received).toEqual([
      { kind: "chunk", data: "data: {}\n\n" },
      { kind: "closed", status: 200 },
    ]);
    close();
    close();
    expect(calls.filter((call) => call.command === "events_close")).toEqual([
      { command: "events_close", args: { streamId: "sse:account:profile-1:1", owner, generation: 9 } },
    ]);
  });

  it.each([0, 7])("retains the conditional revision %i on its way to the Rust proxy", async (revision) => {
    const { bridge, calls } = setupBridge();
    const request = {
      method: "PATCH",
      path: "/api/v1/projects/p/design/studies/s",
      if_match_revision: revision,
      body: { title: "Revised" },
    };
    await bridge.apiRequest("profile-1", Object.assign({}, request, { headers: { "If-Match": "*" } }));
    expect(calls[0]?.args?.request).toEqual(request);
  });

  it("forwards a Studio idempotency key without exposing arbitrary headers", async () => {
    const { bridge, calls } = setupBridge();
    const owner = { profileId: "profile-1", accountId: "account-a", serverUrl: "https://work.example.test" };
    const request = {
      method: "POST",
      path: "/api/v1/projects/p/design/studies",
      idempotency_key: "desktop-design_study:abc-123",
      body: { title: "Billing", brief: "Billing page" },
    };
    await bridge.apiRequest(owner.profileId, Object.assign({}, request, { headers: { "X-Test": "ignored" } }), owner);
    expect(calls[0]?.args).toEqual({ profileId: owner.profileId, owner, request });
    const close = await bridge.eventsOpen(
      { stream_id: "sse:1", profile_id: owner.profileId, path: "/api/v1/me/events" },
      () => undefined,
      owner,
    );
    expect(findEventsOpenArgs(calls)?.owner).toEqual(owner);
    close();
  });

  it("normalizes Tauri command rejection payloads into typed AtriumApiError instances", async () => {
    const { bridge, setResult } = setupBridge();
    setResult(() => {
      throw { code: "invalid_path", message: "API path is not allowed.", status: null, retryable: false };
    });
    await expect(bridge.apiRequest("profile-1", { method: "GET", path: "/api/v1/worker/claim" })).rejects.toMatchObject({
      code: "invalid_path",
    });
    await expect(
      bridge.eventsOpen(
        { stream_id: "sse:1", profile_id: "profile-1", path: "/api/v1/me/events" },
        () => undefined,
        { profileId: "profile-1", serverUrl: "https://work.example.test", accountId: "account-a" },
      ),
    ).rejects.toBeInstanceOf(AtriumApiError);
    expect(toAtriumApiError({ code: "auth_required", message: "Sign in." })).toBeInstanceOf(AtriumApiError);
  });

  it("subscribes to Rust events and forwards payloads", async () => {
    const { bridge, listeners } = setupBridge();
    const handler = vi.fn();
    await bridge.onEvent("atrium://auth-revoked", handler);
    expect(listeners[0]!.event).toBe("atrium://auth-revoked");
    listeners[0]!.handler({ payload: { profile_id: "profile-1" } });
    expect(handler).toHaveBeenCalledWith({ profile_id: "profile-1" });
  });
});

function findEventsOpenArgs(calls: Array<{ command: string; args?: Record<string, unknown> }>) {
  return calls.find((call) => call.command === "events_open")?.args;
}

describe("typed API client over the Rust proxy transport", () => {
  it("parses snapshots, query strings and typed error envelopes", async () => {
    const fakeNative = {
      apiRequest: vi.fn(async (_profileId: string | undefined, request: { method: string; path: string }) => {
        if (request.path === "/api/v1/projects?limit=50") {
          return {
            status: 200,
            body: JSON.stringify({ items: [{ id: "p1", name: "Checkout" }], has_more: false }),
            stream_seq: 12,
            etag: 'W/"1"',
          };
        }
        if (request.path === "/api/v1/tasks/t1") {
          return {
            status: 409,
            body: JSON.stringify({
              error: {
                code: "revision_conflict",
                message: "Revision conflict.",
                request_id: "req-1",
                retryable: false,
              },
            }),
          };
        }
        return { status: 404, body: "{}" };
      }),
    };
    const client = new AtriumApiClient(createBridgeTransport(fakeNative), () => "profile-test");
    const projects = await client.listProjects({ limit: 50 });
    expect(projects.data.items).toEqual([{ id: "p1", name: "Checkout" }]);
    expect(projects.streamSeq).toBe(12);
    expect(projects.etag).toBe('W/"1"');
    expect(fakeNative.apiRequest.mock.calls[0]![0]).toBe("profile-test");

    await expect(client.getTask("t1")).rejects.toMatchObject({
      code: "revision_conflict",
      status: 409,
      requestId: "req-1",
    });
    expect(buildQuery({ a: 1, b: undefined, c: ["x", "y"], d: true })).toBe("?a=1&c=x&c=y&d=true");
    expect(buildQuery({})).toBe("");
  });
});

import test from "node:test";
import assert from "node:assert/strict";
import {
  CONFIG_STORAGE_KEY,
  ConfigError,
  DEFAULT_CONFIG,
  DEFAULT_SERVER_URL,
  FORBIDDEN_EXTENSION_SCOPES,
  MAX_CACHED_PROJECTS,
  REQUIRED_CAPTURE_SCOPE,
  RECOMMENDED_SCOPES,
  connectionReference,
  configForDisplay,
  disconnectConfig,
  hasOriginPermission,
  intakeAccess,
  loadConfig,
  maskToken,
  normalizeServerUrl,
  originPattern,
  removeOriginPermission,
  requestOriginPermission,
  requireExpectedConnection,
  saveConfig,
  setConnectionState,
  setSelectedProject,
  validatePat,
  validatePatProfile,
  type PermissionsLike,
} from "../src/lib/config.ts";
import { createMemoryStorage } from "../src/lib/storage.ts";
import { REDACTED, redactSecrets, redactToken, redactUrl } from "../src/lib/redaction.ts";
import { BASE_TIME, IDS, OTHER_PAT, VALID_PAT, VALID_SCOPES, validAuthMe } from "./helpers.ts";

test("server URLs normalize to origin + optional path without trailing slash", () => {
  assert.equal(normalizeServerUrl("https://atrium.test/"), "https://atrium.test");
  assert.equal(normalizeServerUrl(" http://127.0.0.1:8080/// "), "http://127.0.0.1:8080");
  assert.equal(normalizeServerUrl("https://example.test/atrium/"), "https://example.test/atrium");
  assert.equal(normalizeServerUrl("HTTPS://Example.TEST/Path/"), "https://example.test/Path");
});

test("bad, non-http or credential-bearing server URLs are refused", () => {
  assert.throws(() => normalizeServerUrl(""), /required/i);
  assert.throws(() => normalizeServerUrl("   "), /required/i);
  assert.throws(() => normalizeServerUrl("not a url"), /invalid/i);
  assert.throws(() => normalizeServerUrl("javascript:alert(1)"), /http/i);
  assert.throws(() => normalizeServerUrl("ftp://atrium.test"), /http/i);
  assert.throws(() => normalizeServerUrl("https://user:pass@atrium.test"), /credentials/i);
  assert.throws(() => normalizeServerUrl("https://atrium.test/?token=1"), /query/i);
  assert.throws(() => normalizeServerUrl("https://atrium.test/#frag"), /query/i);
});

test("plain http server URLs are limited to loopback hosts", () => {
  assert.equal(normalizeServerUrl("http://localhost:8080/"), "http://localhost:8080");
  assert.equal(normalizeServerUrl("http://127.0.0.1:8080"), "http://127.0.0.1:8080");
  assert.equal(normalizeServerUrl("http://[::1]:8080/"), "http://[::1]:8080");
  for (const raw of [
    "http://atrium.test",
    "http://192.168.1.20:8080",
    "http://0.0.0.0:8080",
    "http://127.0.0.2:8080",
    "http://localhost.atrium.test",
  ]) {
    assert.throws(
      () => normalizeServerUrl(raw),
      (error: unknown) =>
        error instanceof ConfigError &&
        error.code === "validation_failed" &&
        /https/i.test(error.message) &&
        /localhost/i.test(error.message),
      `expected ${raw} to require https`,
    );
  }
  assert.equal(normalizeServerUrl("https://atrium.test"), "https://atrium.test");
  assert.equal(normalizeServerUrl("https://192.168.1.20:8443/"), "https://192.168.1.20:8443");
});

test("stored insecure or malformed server URLs drop retained token and connection state", async () => {
  const storage = createMemoryStorage({
    [CONFIG_STORAGE_KEY]: {
      server_url: "http://atrium.test",
      token: VALID_PAT,
      connected: true,
      connected_at: BASE_TIME,
      project_id: IDS.project,
      projects: [{ id: IDS.project, name: "Atrium", role: "member" }],
    },
  });
  const config = await loadConfig(storage);
  assert.equal(config.server_url, DEFAULT_SERVER_URL);
  assert.equal(config.token, "");
  assert.equal(config.connected, false);
  assert.equal(config.project_id, null);
  assert.deepEqual(config.projects, []);
});

test("originPattern limits host permission to the configured origin", () => {
  assert.equal(originPattern("https://atrium.test/some/path"), "https://atrium.test/*");
  assert.equal(originPattern("http://127.0.0.1:8080/"), "http://127.0.0.1:8080/*");
});

test("validatePat accepts only scoped atr_pat_ tokens with 43 URL-safe chars", () => {
  assert.equal(validatePat(VALID_PAT), VALID_PAT);
  assert.equal(validatePat(`  ${VALID_PAT}  `), VALID_PAT);
  assert.throws(() => validatePat(""), /required/i);
  assert.throws(() => validatePat("atr_agt_" + "A".repeat(43)), /atr_pat_/);
  assert.throws(() => validatePat("atr_pat_short"), /atr_pat_/);
  assert.throws(() => validatePat(`atr_pat_${"A".repeat(44)}`), /atr_pat_/);
  assert.throws(() => validatePat(`atr_pat_${"!".repeat(43)}`), /atr_pat_/);
  assert.equal(maskToken(VALID_PAT), "atr_pat_…");
  assert.equal(maskToken(""), "");
});

test("validatePatProfile enforces a least-privilege non-admin PAT with capture:write", () => {
  assert.doesNotThrow(() =>
    validatePatProfile({ kind: "pat", read_only: false, scopes: VALID_SCOPES }),
  );
  assert.doesNotThrow(() =>
    validatePatProfile({ kind: "pat", read_only: false, scopes: ["capture:*", "project:read"] }),
  );
  assert.equal(FORBIDDEN_EXTENSION_SCOPES.includes("ops:admin"), true);
  assert.equal(RECOMMENDED_SCOPES.includes(REQUIRED_CAPTURE_SCOPE), true);
  const rejects = (profile: Parameters<typeof validatePatProfile>[0], code: string) => {
    assert.throws(
      () => validatePatProfile(profile),
      (error: unknown) =>
        error instanceof Error && (error as { code?: string }).code === code,
    );
  };
  rejects({ kind: "session", read_only: false, scopes: VALID_SCOPES }, "not_pat");
  rejects({ kind: "agent", read_only: false, scopes: ["worker:claim"] }, "not_pat");
  rejects({ kind: "pat", read_only: true, scopes: VALID_SCOPES }, "read_only_token");
  rejects({ kind: "pat", read_only: false, scopes: [] }, "unscoped_token");
  rejects({ kind: "pat", read_only: false, scopes: ["capture:write", "ops:admin"] }, "admin_token");
  rejects({ kind: "pat", read_only: false, scopes: ["capture:write", "ops:action"] }, "admin_token");
  rejects({ kind: "pat", read_only: false, scopes: ["capture:write", "token:manage"] }, "admin_token");
  rejects({ kind: "pat", read_only: false, scopes: ["capture:write", "audit:read"] }, "admin_token");
  rejects({ kind: "pat", read_only: false, scopes: ["project:read", "task:read"] }, "missing_capture_scope");
  // The PAT profile fixture matches the accepted shape.
  const me = validAuthMe();
  assert.doesNotThrow(() => validatePatProfile(me.principal));
});

test("intake grants honor project roles, archive state and per-resource wildcard scopes", async () => {
  const storage = createMemoryStorage();
  const saved = await saveConfig({
    server_url: "https://atrium.test", token: VALID_PAT, connected: true, connected_at: BASE_TIME,
    project_id: IDS.project, projects: [{ id: IDS.project, name: "Atrium", role: "viewer", status: "active" }],
    profile: { account_id: IDS.user, display_name: null, email: null, global_role: "member",
      scopes: ["capture:*", "task:*"], read_only: false },
  }, storage);
  assert.deepEqual(intakeAccess(saved), {
    archived: false, capture: true, create: false, attach: false, discuss: false,
    readTasks: true, readComments: true, hint: "destination.roleDenied",
  });
  for (const global_role of ["owner", "admin"] as const) {
    const elevated = await saveConfig({
      ...saved, projects: [{ ...saved.projects[0]!, role: null }], profile: { ...saved.profile!, global_role },
    }, storage);
    assert.deepEqual(intakeAccess(elevated), {
      archived: false, capture: true, create: true, attach: true, discuss: true,
      readTasks: true, readComments: true, hint: null,
    });
    const closed = { ...elevated, projects: [{ ...elevated.projects[0]!, status: "archived" }] };
    assert.deepEqual(intakeAccess(closed), {
      archived: true, capture: false, create: false, attach: false, discuss: false,
      readTasks: true, readComments: true, hint: "destination.archived",
    });
    assert.equal(intakeAccess({ ...elevated, profile: { ...elevated.profile!, scopes: ["capture:*", "task:read"] } }).create, false);
  }
});

test("a delayed panel action is invalid after a grant change at the same verification timestamp", async () => {
  const current = await saveConfig({
    server_url: "https://atrium.test", token: VALID_PAT, connected: true, connected_at: BASE_TIME,
    project_id: IDS.project, projects: [{ id: IDS.project, name: "Atrium", role: "member", status: "active" }],
    profile: { account_id: IDS.user, display_name: null, email: null, global_role: "member",
      scopes: ["capture:write", "task:write"], read_only: false },
  }, createMemoryStorage());
  const reference = connectionReference(current);
  assert.equal(JSON.stringify(reference).includes(VALID_PAT), false);
  requireExpectedConnection(current, structuredClone(reference));
  for (const profile of [
    { ...current.profile!, global_role: "admin" as const },
    { ...current.profile!, token_id: IDS.draft2 },
    { ...current.profile!, read_only: true },
    { ...current.profile!, scopes: ["capture:write"] },
  ]) {
    assert.throws(() => requireExpectedConnection({ ...current, profile }, reference), { code: "connection_changed" });
  }
  for (const change of [{ status: "archived" }, { role: "manager" }]) {
    assert.throws(() => requireExpectedConnection({ ...current, projects: [{ ...current.projects[0]!, ...change }] },
      reference), { code: "connection_changed" });
  }
});

test("a stale panel cannot select a project on a different pairing with the same project list", async () => {
  const storage = createMemoryStorage();
  const first = await saveConfig({
    server_url: "https://atrium.test", token: VALID_PAT, connected: true, connected_at: BASE_TIME,
    projects: [{ id: IDS.project, name: "First", role: "member" }],
  }, storage);
  const other = await saveConfig({ ...first, token: OTHER_PAT }, storage);
  await assert.rejects(() => setSelectedProject(IDS.project, storage, first), { code: "connection_changed" });
  assert.deepEqual(await loadConfig(storage), other);
});

test("saveConfig, loadConfig, setConnectionState and disconnectConfig persist the connection state", async () => {
  const storage = createMemoryStorage();
  assert.deepEqual(await loadConfig(storage), { ...DEFAULT_CONFIG, profile: null, projects: [] });

  const saved = await saveConfig(
    { server_url: "https://atrium.test/", token: VALID_PAT, connected: false },
    storage,
  );
  assert.deepEqual(saved, {
    schema_version: 1,
    server_url: "https://atrium.test",
    token: VALID_PAT,
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  });
  assert.deepEqual(await loadConfig(storage), saved);

  const profile = {
    account_id: IDS.user,
    display_name: "Erik Example",
    email: "erik@atrium.test",
    scopes: VALID_SCOPES,
    read_only: false,
  };
  const projects = [
    { id: IDS.project, name: "Atrium", slug: "atrium", role: "member", status: "active" },
  ];
  const connected = await setConnectionState(
    {
      connected: true,
      connected_at: BASE_TIME,
      profile,
      projects,
    },
    storage,
  );
  assert.equal(connected.connected, true);
  assert.equal(connected.connected_at, BASE_TIME);
  assert.equal(connected.project_id, IDS.project);
  assert.deepEqual(connected.profile, profile);
  assert.deepEqual(connected.projects, projects);
  assert.equal((await loadConfig(storage)).token, VALID_PAT);

  const selected = await setSelectedProject(IDS.project, storage);
  assert.equal(selected.project_id, IDS.project);
  await assert.rejects(() => setSelectedProject("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99", storage), /not available/i);
  const cleared = await setSelectedProject(null, storage);
  assert.equal(cleared.project_id, null);

  const disconnected = await disconnectConfig(storage);
  assert.deepEqual(disconnected, {
    schema_version: 1,
    server_url: "https://atrium.test",
    token: "",
    connected: false,
    connected_at: null,
    project_id: null,
    profile: null,
    projects: [],
  });
  assert.equal((await loadConfig(storage)).token, "");
  // reconnecting requires a token again
  const unverified = await setConnectionState({ connected: true }, storage);
  assert.equal(unverified.connected, false);
});

test("saveConfig validates URL and PAT and never leaks the token in display data", async () => {
  const storage = createMemoryStorage();
  await assert.rejects(
    async () => saveConfig({ server_url: "ftp://x", token: VALID_PAT, connected: false }, storage),
    /http/i,
  );
  await assert.rejects(
    async () => saveConfig({ server_url: "http://atrium.test", token: VALID_PAT, connected: false }, storage),
    /https/i,
  );
  await assert.rejects(
    async () => saveConfig({ server_url: "https://atrium.test", token: "bad", connected: false }, storage),
    /atr_pat_/,
  );
  const saved = await saveConfig(
    { server_url: "https://atrium.test", token: OTHER_PAT, connected: true },
    storage,
  );
  assert.equal(saved.connected, true);
  assert.ok(saved.connected_at);
  const display = configForDisplay(saved);
  assert.deepEqual(display, {
    server_url: "https://atrium.test",
    connected: true,
    has_token: true,
    connected_at: saved.connected_at,
    project_id: null,
    profile: null,
    projects: [],
  });
  assert.equal(JSON.stringify(display).includes(OTHER_PAT), false);
  const stored = await storage.get(CONFIG_STORAGE_KEY);
  assert.ok(JSON.stringify(stored).includes(OTHER_PAT));
  // Token is stored only under the local config key (never a second/sync copy).
  const keys = Object.keys(await storage.get(null));
  assert.deepEqual(keys, [CONFIG_STORAGE_KEY]);
  await disconnectConfig(storage);
  assert.equal(JSON.stringify(await storage.get(null)).includes(OTHER_PAT), false);
});

test("loadConfig repairs corrupt or partially invalid stored config and bounds cached projects", async () => {
  const storage = createMemoryStorage({
    [CONFIG_STORAGE_KEY]: {
      server_url: "javascript:alert(1)",
      token: "not-a-pat",
      connected: true,
      connected_at: BASE_TIME,
      project_id: "p1",
    },
  });
  const config = await loadConfig(storage);
  assert.equal(config.server_url, DEFAULT_SERVER_URL);
  assert.equal(config.token, "");
  assert.equal(config.connected, false);
  assert.equal(config.connected_at, null);
  assert.equal(config.project_id, null);
  // Connected requires a valid token.
  await storage.set({
    [CONFIG_STORAGE_KEY]: {
      server_url: "https://atrium.test/",
      token: VALID_PAT,
      connected: true,
      profile: { display_name: "  Erik  ", email: "erik@atrium.test", scopes: VALID_SCOPES, read_only: false },
      projects: [
        { id: IDS.project, name: "Atrium", role: "member" },
        { id: IDS.project, name: "duplicate" },
        { id: "bad", name: 123, role: 7 },
      ],
      project_id: IDS.task,
    },
  });
  const config2 = await loadConfig(storage);
  assert.equal(config2.connected, true);
  assert.equal(config2.server_url, "https://atrium.test");
  assert.equal(config2.projects.length, 2);
  assert.equal(config2.projects[0]!.name, "Atrium");
  assert.equal(config2.projects[1]!.name, "bad");
  assert.equal(config2.projects[1]!.role, null);
  // project_id not in cached projects is repaired to null.
  assert.equal(config2.project_id, null);
  assert.equal(config2.profile?.display_name, "Erik");

  const many = Array.from({ length: MAX_CACHED_PROJECTS + 10 }, (_, i) => ({
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(i).padStart(4, "0")}`,
    name: `Project ${i}`,
    role: "member",
  }));
  await storage.set({
    [CONFIG_STORAGE_KEY]: {
      server_url: "https://atrium.test",
      token: VALID_PAT,
      connected: true,
      projects: many,
    },
  });
  const bounded = await loadConfig(storage);
  assert.equal(bounded.projects.length, MAX_CACHED_PROJECTS);
});

test("permission helpers query only the server origin", async () => {
  const queries: Array<{ contains: unknown; request: unknown; remove: unknown }> = [];
  const permissions: PermissionsLike = {
    async contains(query) {
      queries.push({ contains: query, request: null, remove: null });
      return false;
    },
    async request(query) {
      queries.push({ contains: null, request: query, remove: null });
      return true;
    },
    async remove(query) {
      queries.push({ contains: null, request: null, remove: query });
      return true;
    },
  };
  assert.equal(await hasOriginPermission("https://atrium.test/path", permissions), false);
  assert.equal(await requestOriginPermission("https://atrium.test/", permissions), true);
  assert.equal(await removeOriginPermission("https://atrium.test/", permissions), true);
  assert.deepEqual(queries[0]?.contains, { origins: ["https://atrium.test/*"] });
  assert.deepEqual(queries[1]?.request, { origins: ["https://atrium.test/*"] });
  assert.deepEqual(queries[2]?.remove, { origins: ["https://atrium.test/*"] });
  assert.equal(await removeOriginPermission("https://atrium.test/", { contains: async () => true, request: async () => true }), false);
});

test("disconnect releases the current grant only after saving, and tolerates cleanup failure", async () => {
  const storage = createMemoryStorage();
  const old = await saveConfig({ server_url: "https://first.test/a", token: VALID_PAT, connected: true }, storage);
  const current = await saveConfig({ ...old, token: OTHER_PAT }, storage);
  const attempts: Array<{ origins: string[]; tokenCleared: boolean }> = [];
  const permissions: PermissionsLike = {
    async contains() { return true; },
    async request() { return true; },
    async remove({ origins }) {
      attempts.push({ origins, tokenCleared: !(await loadConfig(storage)).token });
      throw new Error("permission API unavailable");
    },
  };
  await assert.rejects(disconnectConfig(storage, old, permissions), { code: "connection_changed" });
  const broken = { ...storage, async set() { throw new Error("quota"); } };
  await assert.rejects(disconnectConfig(broken, current, permissions), /quota/);
  assert.deepEqual(await loadConfig(storage), current);
  assert.deepEqual(attempts, []);
  const cleared = await disconnectConfig(storage, current, permissions);
  assert.deepEqual(attempts, [{ origins: ["https://first.test/*"], tokenCleared: true }]);
  assert.equal(cleared.token, "");
  assert.deepEqual(await loadConfig(storage), cleared);
});

test("redaction strips secrets, token patterns and URL query values", () => {
  assert.equal(redactToken(VALID_PAT), "atr_pat_…");
  assert.equal(redactToken(`atr_agt_${"x".repeat(43)}`), "atr_agt_…");
  assert.equal(redactSecrets(`failed with ${VALID_PAT}`, [VALID_PAT]), "failed with [REDACTED]");
  assert.equal(
    redactSecrets("got atr_pat_abc123 + atr_agt_xyz"),
    `got ${REDACTED} + ${REDACTED}`,
  );
  assert.equal(
    redactUrl("https://user:pass@atrium.test/cb?token=secret#frag"),
    "https://atrium.test/cb?token=redacted",
  );
  assert.equal(redactUrl("not a url"), "");
});

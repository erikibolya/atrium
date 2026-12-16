import test from "node:test";
import assert from "node:assert/strict";
import {
  TraceCollector,
  TraceScrubError,
  isSensitiveTraceQueryKey,
  sanitizeActionMessage,
  scrubTraceDocument,
  scrubTraceUrl,
  traceDocumentToJson,
  validateTraceDocument,
} from "../src/background/recording-trace.ts";

const TOKEN = `atr_pat_${"Q".repeat(43)}`;
const JWT = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signature_secret_value";
const SECRETS = [TOKEN, JWT, "hunter2", "cookie-value-123", "session-secret"];

test("scrubTraceUrl drops fragments, userinfo and sensitive query pairs and redacts remaining secrets", () => {
  assert.equal(isSensitiveTraceQueryKey("access_token"), true);
  assert.equal(isSensitiveTraceQueryKey("code"), true);
  assert.equal(isSensitiveTraceQueryKey("session"), true);
  assert.equal(isSensitiveTraceQueryKey("page"), false);
  const url = scrubTraceUrl(
    `https://user:${"pw"}:@example.test/path?access_token=${TOKEN}&page=2&code=abc123&q=${JWT}#frag`,
    4096,
  );
  assert.ok(url);
  assert.match(url, /^https:\/\/example\.test\/path/);
  assert.equal(url.includes("access_token"), false);
  assert.equal(url.includes("code="), false);
  assert.equal(url.includes("frag"), false);
  assert.equal(url.includes("pw"), false);
  assert.equal(url.includes(TOKEN), false);
  assert.equal(url.includes(JWT), false);
  assert.equal(url.includes("page=2"), true);
  assert.equal(scrubTraceUrl("chrome-extension://abc/page"), null);
  assert.equal(scrubTraceUrl("data:text/plain,secret"), null);
  assert.equal(scrubTraceUrl("", 4096), null);
  const long = scrubTraceUrl(`https://example.test/${"a".repeat(100)}`, 40);
  assert.ok(long);
  assert.equal(long.length <= 40, true);
});

test("scrubTraceDocument keeps only allowlisted trace v1 fields and removes secrets/headers/cookies/keystrokes", () => {
  const raw = {
    version: 1,
    console: [
      {
        level: "warning",
        timestamp_ms: 12.4,
        message: `Authorization: Bearer ${TOKEN} cookie=abc ${JWT}`,
        extra: "drop me",
      },
      { level: "debug", timestamp_ms: 20, message: "debug text" },
      { level: "bogus", timestamp_ms: 30, message: "mapped to info" },
    ],
    network: [
      {
        method: "post",
        url: `https://example.test/api?token=${TOKEN}&safe=1#hash`,
        status: 201,
        duration_ms: 42.6,
        requestHeaders: { Authorization: `Bearer ${TOKEN}` },
        responseHeaders: { "Set-Cookie": "session=secret" },
        cookies: ["session=secret"],
        postData: `password=hunter2&token=${TOKEN}`,
      },
      { method: "GET", url: "ws://example.test/socket", status: 101 },
      { method: "GET", url: "https://example.test/ok", headers: { Cookie: "secret=1" } },
    ],
    actions: [
      { kind: "click", timestamp_ms: 5, target: `button#pay password=hunter2 ${TOKEN}`, key: "Enter", text: "typed" },
      { kind: "key", timestamp_ms: 7, target: "input#card", key: "4", text: "4242" },
      { kind: "navigation", timestamp_ms: 9, target: "https://example.test/next?token=abc" },
      { kind: "scroll", timestamp_ms: 9 },
    ],
    headers: { Authorization: `Bearer ${TOKEN}` },
    cookies: ["session=secret"],
  };
  const scrubbed = scrubTraceDocument(raw, { limits: { maxEntriesPerSection: 100 } });
  const json = traceDocumentToJson(scrubbed.document);
  for (const secret of [...SECRETS, "4242", "typed", "Enter", "input#card", "Set-Cookie", "requestHeaders", "postData"]) {
    assert.equal(json.includes(secret), false, `trace leaked ${secret}: ${json}`);
  }
  assert.equal(json.includes("cookie"), false);
  assert.equal(json.includes("password=hunter2"), false);
  assert.equal(scrubbed.document.version, 1);
  assert.equal(scrubbed.document.console.length, 3);
  assert.equal(scrubbed.document.console[0]!.level, "warn");
  assert.equal(scrubbed.document.console[1]!.level, "info");
  assert.equal(scrubbed.document.network.length, 2);
  assert.equal(scrubbed.document.network[0]!.method, "POST");
  assert.equal(scrubbed.document.network[0]!.status, 201);
  assert.equal(scrubbed.document.network[0]!.duration_ms, 43);
  assert.equal(scrubbed.document.actions.length, 3);
  assert.equal(scrubbed.document.actions[0]!.kind, "click");
  assert.equal(scrubbed.document.actions[1]!.kind, "key");
  assert.equal(scrubbed.document.actions[2]!.kind, "navigation");
  assert.equal(scrubbed.document.actions[2]!.target?.includes("token"), false);
  assert.equal("target" in scrubbed.document.actions[1]!, false);
  assert.equal("key" in scrubbed.document.actions[0]!, false);
  assert.equal("text" in scrubbed.document.actions[0]!, false);
  assert.equal(scrubbed.summary.redacted, true);
  assert.equal(scrubbed.summary.truncated, false);
  const validation = validateTraceDocument(scrubbed.document);
  assert.equal(validation.ok, true);
});

test("scrubTraceDocument caps entries/bytes, truncates deterministically and rejects unsupported versions", () => {
  const raw = {
    version: 1,
    console: Array.from({ length: 10 }, (_, i) => ({
      level: "info",
      timestamp_ms: i,
      message: `message ${i} ${"x".repeat(60)}`,
    })),
    network: Array.from({ length: 10 }, (_, i) => ({
      method: "GET",
      url: `https://example.test/${i}?page=${i}`,
    })),
    actions: [],
  };
  const byEntries = scrubTraceDocument(raw, { limits: { maxEntriesPerSection: 3 } });
  assert.equal(byEntries.summary.truncated, true);
  assert.equal(byEntries.document.console.length, 3);
  assert.equal(byEntries.document.network.length, 3);
  const byBytes = scrubTraceDocument(raw, {
    limits: { maxEntriesPerSection: 100, maxBytes: 360 },
  });
  assert.equal(byBytes.summary.truncated, true);
  assert.equal(byBytes.summary.bytes <= 360, true);
  assert.equal(byBytes.document.console.length + byBytes.document.network.length < 20, true);
  assert.throws(
    () => scrubTraceDocument({ version: 2 }),
    (error: unknown) => error instanceof TraceScrubError && error.code === "unsupported_version",
  );
  assert.throws(
    () => scrubTraceDocument({ version: 1, console: "nope" }),
    (error: unknown) => error instanceof TraceScrubError && error.code === "malformed_trace",
  );
  assert.throws(
    () => scrubTraceDocument(null),
    (error: unknown) => error instanceof TraceScrubError && error.code === "malformed_trace",
  );
  assert.throws(
    () => scrubTraceDocument({ version: 1 }, { limits: { maxBytes: 5 } }),
    (error: unknown) => error instanceof TraceScrubError && error.code === "too_large",
  );
  // Strict validation rejects keystroke target and unknown fields.
  assert.equal(
    validateTraceDocument({
      version: 1,
      console: [],
      network: [],
      actions: [{ kind: "key", timestamp_ms: 1, target: "input" }],
    }).ok,
    false,
  );
  assert.equal(
    validateTraceDocument({
      version: 1,
      console: [],
      network: [],
      actions: [],
      headers: {},
    }).ok,
    false,
  );
});

test("TraceCollector ingests debugger events into bounded scrubbed trace entries without headers/cookies/keystrokes", () => {
  let now = 1_000;
  const collector = new TraceCollector({ nowMs: () => now, secrets: [TOKEN] });
  collector.ingestDebuggerEvent("Network.requestWillBeSent", {
    requestId: "r1",
    request: {
      method: "POST",
      url: `https://example.test/checkout?token=${TOKEN}&lang=cs#frag`,
      headers: { Authorization: `Bearer ${TOKEN}`, Cookie: "session=cookie-value-123" },
      postData: `password=hunter2&card=4242424242424242`,
    },
  });
  now = 1_150;
  collector.ingestDebuggerEvent("Network.responseReceived", {
    requestId: "r1",
    response: {
      status: 500,
      headers: { "Set-Cookie": "session=cookie-value-123" },
    },
  });
  now = 1_400;
  collector.ingestDebuggerEvent("Network.loadingFinished", { requestId: "r1", encodedDataLength: 10 });
  collector.ingestDebuggerEvent("Runtime.consoleAPICalled", {
    type: "error",
    args: [
      { type: "string", value: `Request failed for ${TOKEN}` },
      { type: "object", description: `Object password=hunter2`, preview: { properties: [{ value: "secret" }] } },
    ],
  });
  collector.ingestDebuggerEvent("Log.entryAdded", {
    entry: { level: "warning", text: `JWT ${JWT} expired` },
  });
  collector.ingestDebuggerEvent("Page.frameNavigated", {
    frame: { id: "f1", url: `https://example.test/next?session=session-secret&ok=1` },
  });
  collector.ingestDebuggerEvent("Page.frameNavigated", {
    frame: { id: "f2", parentId: "f1", url: "https://example.test/iframe?token=abc" },
  });
  const action = sanitizeActionMessage({
    kind: "click",
    target: `button#pay Bearer ${TOKEN}`,
    key: "Enter",
    text: "typed-secret",
    value: "4242",
  });
  assert.ok(action);
  collector.addAction(action.kind, action.target);
  collector.addAction("key", "input#card-should-be-dropped");
  collector.addNavigation(`https://example.test/after?code=abc&page=3`);

  const snapshot = collector.snapshot();
  const json = traceDocumentToJson(snapshot.document);
  for (const secret of [TOKEN, JWT, "hunter2", "cookie-value-123", "session-secret", "4242", "4242424242424242", "typed-secret", "input#card-should-be-dropped", "Authorization", "Set-Cookie"]) {
    assert.equal(json.includes(secret), false, `collector leaked ${secret}: ${json}`);
  }
  assert.equal(snapshot.document.network.length, 1);
  assert.equal(snapshot.document.network[0]!.method, "POST");
  assert.equal(snapshot.document.network[0]!.status, 500);
  assert.equal(snapshot.document.network[0]!.duration_ms, 400);
  assert.equal(snapshot.document.network[0]!.url.includes("token"), false);
  assert.equal(snapshot.document.network[0]!.url.includes("lang=cs"), true);
  assert.equal(snapshot.document.console.length, 2);
  assert.equal(snapshot.document.console[0]!.level, "error");
  assert.equal(snapshot.document.console[1]!.level, "warn");
  const nav = snapshot.document.actions.find((entry) => entry.kind === "navigation" && entry.target?.includes("/next"));
  assert.ok(nav);
  assert.equal(nav!.target!.includes("token"), false);
  assert.equal(snapshot.document.actions.some((entry) => entry.target?.includes("iframe")), false);
  const keyActions = snapshot.document.actions.filter((entry) => entry.kind === "key");
  assert.ok(keyActions.length >= 1);
  for (const keyAction of keyActions) assert.equal(keyAction.target, undefined);
  assert.equal(validateTraceDocument(snapshot.document).ok, true);
});

test("sanitizeActionMessage never keeps keystroke text and bounds targets", () => {
  assert.deepEqual(
    sanitizeActionMessage({ kind: "key", target: "input#password", key: "a", text: "secret", value: "x" }),
    { kind: "key" },
  );
  const click = sanitizeActionMessage({
    kind: "click",
    target: `button password=${TOKEN}`,
    timestamp_ms: 15,
    key: "x",
    text: "secret",
  });
  assert.ok(click);
  assert.equal(click.kind, "click");
  assert.equal(click.target?.includes(TOKEN), false);
  assert.equal(click.timestamp_ms, 15);
  assert.equal("key" in click, false);
  assert.equal("text" in click, false);
  assert.equal(sanitizeActionMessage({ kind: "scroll" }), null);
  assert.equal(sanitizeActionMessage("bad"), null);
});

import { describe, expect, it } from "vitest";

import {
  authErrorKey,
  isUuid,
  normalizeDeepLinkAction,
  normalizeServerUrl,
  normalizeWindowLabel,
  validatePatInput,
} from "../src/lib/auth/validation";

const UUID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";

describe("server profile URL validation", () => {
  it("normalizes http/https origins", () => {
    expect(normalizeServerUrl("https://atrium.example.test/")).toEqual({
      ok: true,
      value: "https://atrium.example.test",
    });
    expect(normalizeServerUrl(" http://127.0.0.1:8080 ")).toEqual({
      ok: true,
      value: "http://127.0.0.1:8080",
    });
    expect(normalizeServerUrl("https://example.test:8443").ok).toBe(true);
  });

  it("rejects non-http schemes, credentials, paths, queries and hostile input", () => {
    for (const raw of [
      "",
      "file:///C:/Windows/win.ini",
      "javascript:alert(1)",
      "data:text/html,hi",
      "ftp://example.test",
      "atrium://open?window=hub",
      "https://user:pass@example.test",
      "https://example.test/api",
      "https://example.test/?token=abc",
      "https://example.test/#frag",
      "https://example.test/a path",
      "not a url",
    ]) {
      const result = normalizeServerUrl(raw);
      expect(result.ok, raw).toBe(false);
      expect(result.value).toBeUndefined();
      expect(result.message ?? "").not.toContain("atr_pat_");
    }
  });
});

describe("PAT input validation", () => {
  const valid = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

  it("accepts a trimmed scoped PAT", () => {
    expect(validatePatInput(`  ${valid}\n`)).toEqual({ ok: true, value: valid });
  });

  it("rejects agent tokens, empty tokens, short values, whitespace and control chars", () => {
    for (const raw of [
      "",
      "atr_pat_short",
      "atr_agt_TEST_0123456789abcdefghijklmnopqrstuvwxyz",
      "atr_pat_TEST_with space 12345678",
      "atr_pat_TEST_newline\n12345678",
      `atr_pat_${"a".repeat(600)}`,
    ]) {
      const result = validatePatInput(raw);
      expect(result.ok, raw).toBe(false);
      if (raw.trim().length > 0) {
        expect(result.message ?? "").not.toContain(raw.trim());
      }
      expect(result.message ?? "").not.toContain("atr_pat_TEST");
    }
  });
});

describe("deep link payload validation in the UI", () => {
  it("accepts validated window + UUID references", () => {
    expect(
      normalizeDeepLinkAction({
        window: "studio",
        task_id: UUID.toUpperCase(),
        project_id: UUID,
        extra: "ignored",
      }),
    ).toEqual({
      window: "studio",
      task_id: UUID,
      project_id: UUID,
    });
    expect(normalizeDeepLinkAction({ window: "hub" })).toEqual({ window: "hub" });
  });

  it("rejects unknown windows, non-UUID references and malformed payloads", () => {
    expect(normalizeDeepLinkAction({ window: "evil" })).toBeNull();
    expect(normalizeDeepLinkAction({ window: "hub", task_id: "../../etc" })).toBeNull();
    expect(normalizeDeepLinkAction({ window: "hub", task_id: "123" })).toBeNull();
    expect(normalizeDeepLinkAction({ window: "hub", task_id: "javascript:alert(1)" })).toBeNull();
    expect(normalizeDeepLinkAction("atrium://open?window=hub")).toBeNull();
    expect(normalizeDeepLinkAction(null)).toBeNull();
    expect(isUuid(UUID)).toBe(true);
    expect(isUuid("not-a-uuid")).toBe(false);
  });

  it("normalizes window labels and error keys", () => {
    expect(normalizeWindowLabel("design")).toBe("studio");
    expect(normalizeWindowLabel(" STUDIO ")).toBe("studio");
    expect(normalizeWindowLabel("capture")).toBe("capture");
    expect(normalizeWindowLabel("ops")).toBeNull();
    expect(normalizeWindowLabel("../../etc")).toBeNull();
    expect(authErrorKey("invalid_token;drop table")).toBe("invalid_tokendroptable");
    expect(authErrorKey(null)).toBe("generic");
  });
});

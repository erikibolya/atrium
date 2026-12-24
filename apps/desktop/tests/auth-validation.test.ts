import { describe, expect, it } from "vitest";

import {
  authErrorKey,
  isUuid,
  normalizeDeepLinkAction,
  normalizeServerUrl,
  normalizeWindowLabel,
  parseRecoveryLink,
  validateNewPassword,
  validatePatInput,
  validateRecoveryEmail,
  validateRecoveryToken,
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

describe("auth recovery input and link parsing", () => {
  const token = "tok_reset_0123456789abcdef";

  it("extracts reset/invite tokens from query, path and hash locations", () => {
    expect(parseRecoveryLink(null)).toEqual({ mode: "login", token: "" });
    expect(parseRecoveryLink({ pathname: "/", search: "", hash: "" })).toEqual({
      mode: "login",
      token: "",
    });
    expect(parseRecoveryLink({ pathname: `/reset/${token}` })).toEqual({
      mode: "reset",
      token,
    });
    expect(parseRecoveryLink({ pathname: `/invite/${token}` })).toEqual({
      mode: "invite",
      token,
    });
    expect(parseRecoveryLink({ pathname: "/", search: `?reset_token=${token}` })).toEqual({
      mode: "reset",
      token,
    });
    expect(parseRecoveryLink({ pathname: "/", search: `?invite_token=${token}` })).toEqual({
      mode: "invite",
      token,
    });
    expect(parseRecoveryLink({ pathname: "/", hash: `#/reset/${token}` })).toEqual({
      mode: "reset",
      token,
    });
    // Explicit query tokens take precedence; malformed/oversized tokens are ignored.
    expect(
      parseRecoveryLink({
        pathname: `/invite/${token}`,
        search: `?reset_token=${token}`,
      }),
    ).toEqual({ mode: "reset", token });
    expect(parseRecoveryLink({ search: "?reset_token=bad%20token" })).toEqual({
      mode: "login",
      token: "",
    });
    expect(parseRecoveryLink({ search: `?invite_token=${"a".repeat(600)}` })).toEqual({
      mode: "login",
      token: "",
    });
  });

  it("validates emails, one-time tokens and new passwords without echoing secrets", () => {
    expect(validateRecoveryEmail("  Owner@Example.test ")).toEqual({
      ok: true,
      value: "Owner@Example.test",
    });
    for (const bad of ["", "not-an-email", "a@b", "a b@example.test", "a@example\ntest"]) {
      const result = validateRecoveryEmail(bad);
      expect(result.ok, bad).toBe(false);
      expect(result.code).toBe("invalid_email");
    }
    expect(validateRecoveryToken(` ${token} `)).toEqual({ ok: true, value: token });
    for (const bad of ["", "has space", "line\nbreak", "a".repeat(513)]) {
      const result = validateRecoveryToken(bad);
      expect(result.ok, bad).toBe(false);
      expect(result.code).toBe("invalid_token_input");
      if (bad.length >= 3) {
        expect(result.message ?? "").not.toContain(bad);
      }
    }
    const weak = "short-SEC";
    expect(validateNewPassword(weak)).toMatchObject({
      ok: false,
      code: "password_too_short",
    });
    expect(validateNewPassword(weak).message ?? "").not.toContain("SECRET");
    expect(validateNewPassword("")).toMatchObject({ ok: false, code: "invalid_password" });
    expect(validateNewPassword("a long enough password")).toEqual({
      ok: true,
      value: "a long enough password",
    });
    expect(validateNewPassword("x".repeat(1025))).toMatchObject({
      ok: false,
      code: "invalid_password",
    });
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
    expect(
      normalizeDeepLinkAction({
        window: "studio",
        project_id: "0193B7A2-5C1E-7F30-9A44-2B8F1C6D9E00",
        study_id: "0193B7A2-5C1E-7F30-9A44-2B8F1C6D9F01",
      }),
    ).toEqual({
      window: "studio",
      project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
      study_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f01",
    });
    expect(normalizeDeepLinkAction({ window: "studio", study_id: "not-a-uuid" })).toBeNull();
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

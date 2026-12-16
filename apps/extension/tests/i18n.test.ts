import test from "node:test";
import assert from "node:assert/strict";
import {
  catalogKeys,
  describeError,
  getLanguage,
  hasMessageKey,
  interpolate,
  normalizeLanguage,
  setLanguage,
  t,
  LANGUAGE_STORAGE_KEY,
  SUPPORTED_LANGUAGES,
} from "../src/lib/i18n.ts";
import { ConfigError } from "../src/lib/config.ts";
import { connectErrorMessage } from "../src/lib/sidepanel-model.ts";

test("EN and CS catalogs have the same keys and non-empty strings", () => {
  assert.deepEqual([...SUPPORTED_LANGUAGES], ["en", "cs"]);
  const enKeys = catalogKeys("en");
  const csKeys = catalogKeys("cs");
  assert.deepEqual(csKeys, enKeys);
  assert.ok(enKeys.length > 120);
  for (const key of enKeys) {
    assert.equal(hasMessageKey(key), true);
    const en = t(key as never, undefined, "en");
    const cs = t(key as never, undefined, "cs");
    assert.ok(en.trim().length > 0, `empty EN string for ${key}`);
    assert.ok(cs.trim().length > 0, `empty CS string for ${key}`);
    assert.notEqual(en, key, `missing EN catalog entry for ${key}`);
    assert.notEqual(cs, key, `missing CS catalog entry for ${key}`);
  }
  // Czech strings are genuinely localized for key UI labels.
  assert.notEqual(t("conn.heading", undefined, "en"), t("conn.heading", undefined, "cs"));
  assert.equal(t("conn.connect", undefined, "cs"), "Připojit");
  assert.equal(t("destination.heading", undefined, "cs"), "Cíl");
  assert.equal(t("settings.heading", undefined, "cs"), "Nastavení");
});

test("interpolation and unknown-key fallbacks are deterministic", () => {
  assert.equal(interpolate("Hello {name}, {count} item(s)", { name: "Erik", count: 2 }), "Hello Erik, 2 item(s)");
  assert.equal(interpolate("Missing {x}", {}), "Missing {x}");
  assert.equal(interpolate("Plain"), "Plain");
  assert.equal(t("annotation.pin", { number: 3 }, "en"), "Pin 3");
  assert.equal(t("annotation.pin", { number: 3 }, "cs"), "Špendlík 3");
});

test("language selection is bounded to EN/CS and cached under the language storage key", () => {
  const writes: Array<[string, string]> = [];
  const original = (globalThis as { localStorage?: unknown }).localStorage;
  (globalThis as { localStorage?: unknown }).localStorage = {
    setItem(key: string, value: string) {
      writes.push([key, value]);
    },
    getItem() {
      return null;
    },
  };
  try {
    assert.equal(normalizeLanguage("cs"), "cs");
    assert.equal(normalizeLanguage("de"), "en");
    assert.equal(normalizeLanguage(null), "en");
    assert.equal(setLanguage("cs"), "cs");
    assert.equal(getLanguage(), "cs");
    assert.equal(setLanguage("fr"), "en");
    assert.equal(getLanguage(), "en");
    assert.deepEqual(writes[0], [LANGUAGE_STORAGE_KEY, "cs"]);
  } finally {
    if (original === undefined) delete (globalThis as { localStorage?: unknown }).localStorage;
    else (globalThis as { localStorage?: unknown }).localStorage = original;
    setLanguage("en");
  }
});

test("error descriptions are localized, typed and never leak secret text", () => {
  const token = `atr_pat_${"Z".repeat(43)}`;
  assert.match(describeError({ code: "network_error" }, "en"), /unreachable/i);
  assert.match(describeError({ code: "network_error" }, "cs"), /dostupné/i);
  assert.match(describeError({ code: "invalid_token" }, "en"), /token/i);
  assert.match(describeError({ code: "insufficient_scope" }, "en"), /scope/i);
  assert.match(describeError({ code: "not_found" }, "en"), /not found/i);
  assert.match(describeError({ code: "conflict" }, "en"), /conflict/i);
  assert.match(describeError({ code: "idempotency_conflict" }, "en"), /already uploaded/i);
  assert.match(
    describeError({ code: "payload_too_large", details: { max_bytes: 25 * 1024 * 1024 } }, "en"),
    /25 MiB/,
  );
  assert.match(
    describeError({ code: "rate_limited", details: { retry_after_ms: 12_000 } }, "en"),
    /12s/,
  );
  assert.match(describeError({ code: "rate_limited", details: { retry_after_ms: 12_000 } }, "cs"), /12s/);
  assert.match(describeError({ code: "validation_failed", message: `bad ${token}` }, "en"), /Atrium rejected/i);
  // Unknown HTTP status falls back to status semantics.
  assert.match(describeError({ code: "http_413", status: 413 }, "en"), /too large/i);
  assert.match(describeError({ code: "http_401", status: 401 }, "en"), /connect/i);

  assert.equal(
    connectErrorMessage(
      new ConfigError("admin_token", "Use a least-privilege PAT without admin scopes."),
      "en",
    ),
    describeError({ code: "admin_token" }, "en"),
  );
  assert.match(
    connectErrorMessage(new ConfigError("validation_failed", "Server URL is required."), "en"),
    /Server URL is required/,
  );
});

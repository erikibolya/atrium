import test from "node:test";
import assert from "node:assert/strict";
import {
  REDACTED,
  redactDraftForUpload,
  redactJsonValue,
  redactSecrets,
  redactText,
  redactToken,
  redactUrl,
} from "../src/lib/redaction.ts";
import { createAnnotationForDraft } from "../src/lib/annotation-bridge.ts";
import { BASE_TIME, IDS, OTHER_PAT, VALID_PAT, makeDraft } from "./helpers.ts";

const FAKE_AGENT = `atr_agt_${"B".repeat(43)}`;

function assertRedacted(output: string, secret: string): void {
  assert.equal(output.includes(secret), false, `secret leaked in: ${output}`);
  assert.ok(output.includes(REDACTED), `missing marker in: ${output}`);
}

test("redaction covers Atrium tokens, provider tokens, JWTs and Authorization headers", () => {
  assertRedacted(redactSecrets(`pat ${VALID_PAT}`), VALID_PAT);
  assertRedacted(redactSecrets(`agent ${FAKE_AGENT}`), FAKE_AGENT);
  assertRedacted(redactSecrets("github ghp_abcdefghijklmnopqrstuvwxyz0123456789"), "ghp_abcdefghijklmnopqrstuvwxyz0123456789");
  assertRedacted(redactSecrets("auth Bearer abcDEF123-._~+/="), "abcDEF123-._~+/=");
  assertRedacted(redactSecrets("Authorization: Bearer topsecretvalue123"), "topsecretvalue123");
  const header = redactSecrets("Authorization: Basic dXNlcjpwYXNz\nCookie: session=rawcookievalue\nX-Api-Key: k-123456");
  assert.equal(header.includes("dXNlcjpwYXNz"), false);
  assert.equal(header.includes("rawcookievalue"), false);
  assert.equal(header.includes("k-123456"), false);
  assert.match(header, /Authorization: \[REDACTED\]/);
  assert.match(header, /Cookie: \[REDACTED\]/);
  const jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signature1234567890";
  assertRedacted(redactSecrets(`jwt ${jwt}`), jwt);
  assertRedacted(
    redactSecrets("-----BEGIN PRIVATE KEY-----\nabcdefghijklmnop\n-----END PRIVATE KEY-----"),
    "abcdefghijklmnop",
  );
});

test("redaction covers URLs, query tokens, assignments, cookies and DATABASE_URL", () => {
  const url = redactSecrets("https://alice:hunter2@example.test/checkout?token=abc123&tab=2&api_key=key999&code=xyz");
  assert.equal(url.includes("alice"), false);
  assert.equal(url.includes("hunter2"), false);
  assert.equal(url.includes("abc123"), false);
  assert.equal(url.includes("key999"), false);
  assert.equal(url.includes("xyz"), false);
  assert.match(url, /tab=2/);
  assert.match(url, /\?token=\[REDACTED\]/);

  const assignments = redactSecrets(
    "password=hunter2 token: abc123 secret='s3cr3t' DATABASE_URL=postgres://atrium:dbpass@localhost:5432/atrium",
  );
  for (const secret of ["hunter2", "abc123", "s3cr3t", "dbpass"]) {
    assert.equal(assignments.includes(secret), false, `leaked ${secret}: ${assignments}`);
  }
  assert.match(assignments, /password=\[REDACTED\]/);

  const jsonLike = redactSecrets('{"access_token":"tok-123","email":"erik@atrium.test","refresh_token":"ref-456"}');
  assert.equal(jsonLike.includes("tok-123"), false);
  assert.equal(jsonLike.includes("ref-456"), false);
  assert.match(jsonLike, /erik@atrium\.test/);

  const known = redactSecrets(`known secret ${OTHER_PAT} in text`, [OTHER_PAT]);
  assertRedacted(known, OTHER_PAT);
  // Redaction is idempotent.
  assert.equal(redactSecrets(url), url);
  assert.equal(redactSecrets(assignments), assignments);
  assert.equal(redactSecrets(jsonLike), jsonLike);
});

test("redactDraftForUpload scrubs text fields and notes but preserves evidence geometry", () => {
  const draft = makeDraft({
    url: `https://user:pw@example.test/a?token=querysecret&ok=1`,
    page_title: `Title ${VALID_PAT}`,
    summary: `Summary password=hunter2 Bearer abcdef123456`,
  });
  const pin = createAnnotationForDraft(draft, { type: "pin", point: { x: 0.25, y: 0.75 } }, { color: "#f43f5e" });
  const noted = {
    ...draft,
    annotations: [{ ...pin, note: `note ${FAKE_AGENT} email me` }],
    upload_state: "failed" as const,
    last_error: `failed with ${VALID_PAT}`,
  };
  const redacted = redactDraftForUpload(noted);
  const serialized = JSON.stringify(redacted);
  for (const secret of [VALID_PAT, FAKE_AGENT, "querysecret", "hunter2", "abcdef123456", ":pw@"]) {
    assert.equal(serialized.includes(secret), false, `draft leaked ${secret}`);
  }
  assert.equal(redacted.annotations[0]!.id, pin.id);
  assert.equal(redacted.annotations[0]!.type, "pin");
  if (redacted.annotations[0]!.type === "pin") {
    assert.equal(redacted.annotations[0]!.x, 0.25);
    assert.equal(redacted.annotations[0]!.y, 0.75);
  }
  assert.equal(redacted.image_data_url, draft.image_data_url);
  assert.match(redacted.annotations[0]!.note ?? "", /\[REDACTED\]/);
  assert.match(redacted.url, /ok=1/);
  assert.match(redacted.last_error ?? "", /\[REDACTED\]/);
  assert.equal(redactText("same as redactSecrets"), redactSecrets("same as redactSecrets"));
});

test("redactJsonValue recursively scrubs sensitive keys and nested strings", () => {
  const output = redactJsonValue({
    token: VALID_PAT,
    nested: { password: "hunter2", note: `text ${VALID_PAT}`, list: ["Bearer abcdef123456", 42] },
    safe: "visible",
    authorization: "Bearer xyz",
  }) as Record<string, unknown>;
  assert.equal(output.token, REDACTED);
  assert.equal(output.authorization, REDACTED);
  const nested = output.nested as Record<string, unknown>;
  assert.equal(nested.password, REDACTED);
  assert.equal(String(nested.note).includes(VALID_PAT), false);
  assert.equal((nested.list as string[])[0], `Bearer ${REDACTED}`);
  assert.equal((nested.list as unknown[])[1], 42);
  assert.equal(output.safe, "visible");
});

test("display helpers never reveal token characters", () => {
  assert.equal(redactToken(VALID_PAT), "atr_pat_…");
  assert.equal(redactToken(FAKE_AGENT), "atr_agt_…");
  assert.equal(redactToken("secret"), "…");
  assert.equal(redactToken(""), "");
  assert.equal(redactUrl("https://user:pass@atrium.test/cb?token=secret#frag"), "https://atrium.test/cb?token=redacted");
  assert.equal(redactUrl("not a url"), "");
  assert.equal(VALID_PAT.length, 51);
  assert.equal(IDS.project.length, 36);
  assert.equal(BASE_TIME.length, 24);
});

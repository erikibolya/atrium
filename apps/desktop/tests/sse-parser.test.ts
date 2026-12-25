import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const testDir = path.dirname(fileURLToPath(import.meta.url));

import { SseParser } from "../src/lib/events/parser";
import { computeReconnectDelay } from "../src/lib/events/backoff";
import {
  isKnownEventType,
  normalizeEventEnvelope,
  parseEventEnvelope,
  streamResetPayload,
} from "../src/lib/events/types";

describe("SSE wire parser", () => {
  it("parses id/event/data frames across arbitrary chunk boundaries", () => {
    const parser = new SseParser();
    const raw =
      'id: 10\nevent: task.updated\ndata: {"seq":10}\n\n' +
      'id: 11\ndata: line1\ndata: line2\n\n';
    const messages = [];
    for (const chunk of [raw.slice(0, 5), raw.slice(5, 23), raw.slice(23, 50), raw.slice(50)]) {
      messages.push(...parser.feed(chunk));
    }
    expect(messages).toEqual([
      { id: "10", event: "task.updated", data: '{"seq":10}' },
      { id: "11", data: "line1\nline2" },
    ]);
    expect(parser.lastId).toBe("11");
  });

  it("handles CRLF, CR, BOM and a CRLF split across chunks", () => {
    const parser = new SseParser();
    expect(parser.feed("\ufeffdata: a\r")).toEqual([]);
    expect(parser.feed("\ndata: b\r\n\r\n")).toEqual([{ data: "a\nb" }]);
    const second = new SseParser();
    expect(second.feed("data: one\r\rdata: two\r\r")).toEqual([
      { data: "one" },
      { data: "two" },
    ]);
  });

  it("ignores keepalive comments and unknown fields", () => {
    const parser = new SseParser();
    const messages = parser.feed(": keepalive\n\nunknown: field\n\ndata: value\n\n: ping\n");
    expect(messages).toEqual([{ data: "value" }]);
  });

  it("parses retry directives with bounds and persists last event id", () => {
    const parser = new SseParser();
    const messages = parser.feed("retry: 3000\nid: 7\n\nretry: 999999\ndata: x\n\nretry: nope\ndata: y\n\n");
    expect(messages[0]).toEqual({ data: "x", id: "7", retry: 60000 });
    expect(messages[1]).toEqual({ data: "y", id: "7" });
    expect(parser.serverRetryMs).toBe(60000);
    expect(parser.lastId).toBe("7");
  });

  it("ignores id values containing NUL and dispatches empty data only when data fields exist", () => {
    const parser = new SseParser();
    expect(parser.feed("event: nonsense\n\n")).toEqual([]);
    expect(parser.feed("id: a\u0000b\nid: good\ndata:\n\n")).toEqual([
      { data: "", id: "good" },
    ]);
    expect(parser.lastId).toBe("good");
  });

  it("flushes a trailing event at EOF and resets on demand", () => {
    const parser = new SseParser();
    expect(parser.feed("data: trailing")).toEqual([]);
    expect(parser.end()).toEqual([{ data: "trailing" }]);
    parser.reset();
    expect(parser.feed("data: fresh\n\n")).toEqual([{ data: "fresh" }]);
    expect(parser.lastId).toBeUndefined();
  });

  it("discards oversized lines without throwing", () => {
    const parser = new SseParser();
    const huge = `data: ${"a".repeat(1_100_000)}`;
    expect(() => parser.feed(huge)).not.toThrow();
    expect(parser.feed("\n\ndata: ok\n\n")).toEqual([{ data: "ok" }]);
  });
});

describe("event envelope validation (contracts §4)", () => {
  const valid = {
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
    seq: 1042,
    stream_id: "project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    type: "task.updated",
    version: 1,
    project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    occurred_at: "2026-12-15T12:34:56.789Z",
    actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
    resource: { kind: "task", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", revision: 7 },
    payload: { status: "running", priority: "high" },
  };

  it("accepts the documented envelope and ignores unknown fields", () => {
    const parsed = parseEventEnvelope(JSON.stringify({ ...valid, future_field: { x: 1 } }));
    expect(parsed).not.toBeNull();
    expect(parsed?.seq).toBe(1042);
    expect(parsed?.type).toBe("task.updated");
    expect(parsed?.resource?.revision).toBe(7);
    expect((parsed as unknown as Record<string, unknown>).future_field).toBeUndefined();
    expect(isKnownEventType("task.updated")).toBe(true);
    expect(isKnownEventType("future.unknown")).toBe(false);
  });

  it("rejects malformed or incomplete envelopes", () => {
    const invalidCases: unknown[] = [
      null,
      [],
      "string",
      { ...valid, id: "" },
      { ...valid, seq: 0 },
      { ...valid, seq: "1042" },
      { ...valid, stream_id: "" },
      { ...valid, type: "Bad Type" },
      { ...valid, version: 0 },
      { ...valid, occurred_at: "not-a-date" },
      { ...valid, actor: { kind: "user", id: "" } },
      { ...valid, payload: [] },
      { ...valid, resource: { kind: "task", id: "x", revision: -1 } },
    ];
    for (const value of invalidCases) {
      expect(normalizeEventEnvelope(value)).toBeNull();
    }
    expect(parseEventEnvelope("{not json")).toBeNull();
  });

  it("parses stream.reset payloads tolerantly", () => {
    const reset = normalizeEventEnvelope({
      ...valid,
      type: "stream.reset",
      seq: 500,
      payload: { reason: "cursor_expired", snapshot_required: true },
    });
    expect(reset).not.toBeNull();
    expect(streamResetPayload(reset!)).toEqual({
      reason: "cursor_expired",
      snapshot_required: true,
    });
    const missing = normalizeEventEnvelope({
      ...valid,
      type: "stream.reset",
      payload: {},
    });
    expect(streamResetPayload(missing!)).toEqual({
      reason: "stream_reset",
      snapshot_required: true,
    });
  });

  it("parses the committed contract fixture and aligns field names with atrium-contracts", () => {
    const fixturePath = path.resolve(testDir, "fixtures/events-envelope.json");
    const fixture = JSON.parse(readFileSync(fixturePath, "utf8")) as unknown;
    const parsed = normalizeEventEnvelope(fixture);
    expect(parsed).not.toBeNull();
    expect(parsed?.seq).toBe(1042);
    expect(parsed?.resource?.revision).toBe(7);
    expect(parsed?.payload).toEqual({ status: "running", priority: "high" });

    const contractSource = readFileSync(
      path.resolve(testDir, "../../../crates/atrium-contracts/src/events.rs"),
      "utf8",
    );
    expect(contractSource).toContain("pub struct EventEnvelope<P = serde_json::Value>");
    expect(contractSource).toContain("pub seq: u64");
    expect(contractSource).toContain("pub stream_id: StreamId");
    expect(contractSource).toContain("pub struct EventResource");
    expect(contractSource).toContain("pub struct StreamResetPayload");
    expect(contractSource).toContain('rename = "stream.reset"');
  });
});

describe("reconnect backoff", () => {
  it("grows exponentially and applies bounded jitter", () => {
    const opts = { random: () => 0.5, jitter: 0.2, baseMs: 500, maxMs: 8000 };
    const attempts = [0, 1, 2, 3, 4, 5].map((attempt) => computeReconnectDelay(attempt, opts));
    expect(attempts[0]).toBe(450); // cap 500, equal jitter band [400, 500], random 0.5 -> 450
    expect(attempts[1]).toBeGreaterThanOrEqual(attempts[0]!);
    expect(attempts[2]).toBeGreaterThan(attempts[1]!);
    expect(Math.max(...attempts)).toBeLessThanOrEqual(8000);
    expect(computeReconnectDelay(100, { ...opts, jitter: 0 })).toBe(8000);
  });

  it("uses deterministic bounds for jitter extremes and server retry floors", () => {
    expect(computeReconnectDelay(2, { baseMs: 500, jitter: 0.2, random: () => 0 })).toBe(1600);
    expect(computeReconnectDelay(2, { baseMs: 500, jitter: 0.2, random: () => 1 })).toBe(2000);
    expect(
      computeReconnectDelay(0, { baseMs: 400, jitter: 0, serverRetryMs: 3000 }),
    ).toBe(3000);
    expect(
      computeReconnectDelay(0, { baseMs: 400, jitter: 0, serverRetryMs: 999_999 }),
    ).toBe(60000);
    expect(computeReconnectDelay(0, { baseMs: 400, jitter: 0, serverRetryMs: 5 })).toBe(400);
  });
});

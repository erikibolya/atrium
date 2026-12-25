import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { describe, expect, it, vi } from "vitest";

import { AtriumApiError } from "../src/lib/api/errors";
import { RealtimeStreamClient, type ConnectionState } from "../src/lib/events/client";
import { createFetchSseTransport } from "../src/lib/events/transport";
import type { EventEnvelope } from "../src/lib/events/types";

interface FakeServer {
  baseUrl: string;
  requests: Array<{ url: string; headers: IncomingMessage["headers"] }>;
  close(): Promise<void>;
}

async function startServer(
  handler: (
    request: IncomingMessage,
    response: ServerResponse,
    index: number,
  ) => void,
): Promise<FakeServer> {
  const requests: FakeServer["requests"] = [];
  let index = 0;
  const server = createServer((request, response) => {
    requests.push({ url: request.url ?? "", headers: request.headers });
    handler(request, response, index);
    index += 1;
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return {
    baseUrl: `http://127.0.0.1:${port}`,
    requests,
    close: () =>
      new Promise<void>((resolve) => {
        server.closeAllConnections?.();
        server.close(() => resolve());
      }),
  };
}

function eventEnvelope(seq: number, type = "task.updated"): EventEnvelope {
  return {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(seq).padStart(4, "0")}`,
    seq,
    stream_id: "project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    type,
    version: 1,
    project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    occurred_at: "2026-12-15T12:34:56.789Z",
    actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
    resource: { kind: "task", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", revision: seq },
    payload: { status: "running" },
  };
}

function sseFrame(event: EventEnvelope): string {
  return `id: ${event.seq}\nevent: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`;
}

async function waitUntil(predicate: () => boolean, timeoutMs = 3000): Promise<void> {
  const started = Date.now();
  while (!predicate()) {
    if (Date.now() - started > timeoutMs) {
      throw new Error("Timed out waiting for condition");
    }
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

describe("fetch SSE transport against a local fake SSE server", () => {
  it("streams chunks, sends Last-Event-ID and never places credentials in the URL", async () => {
    const server = await startServer((_request, response) => {
      response.writeHead(200, {
        "Content-Type": "text/event-stream; charset=utf-8",
        "Cache-Control": "no-cache",
      });
      const frame = sseFrame(eventEnvelope(11));
      // Split a frame across two TCP writes to exercise incremental parsing.
      const middle = Math.floor(frame.length / 2);
      response.write(frame.slice(0, middle));
      setTimeout(() => response.write(frame.slice(middle)), 10);
    });
    try {
      const transport = createFetchSseTransport({
        baseUrl: server.baseUrl,
        headers: () => ({ Authorization: "Bearer atr_pat_TEST_transport_0123456789" }),
      });
      const events: EventEnvelope[] = [];
      const states: ConnectionState[] = [];
      const token = "atr_pat_TEST_transport_0123456789";
      const client = new RealtimeStreamClient({
        streamKey: "project:p1",
        profileId: "profile-test",
        path: "/api/v1/projects/p1/events",
        transport,
        snapshot: {
          fetch: async () => ({ snapshot: { ok: true }, asOfSeq: 10 }),
          apply: vi.fn(),
        },
        onEvent: (event) => events.push(event),
        onStateChange: (state) => states.push(state),
      });
      client.start();
      await waitUntil(() => events.length === 1);
      expect(events[0]!.seq).toBe(11);
      expect(client.getState()).toBe("live");
      expect(states).toEqual(["connecting", "live"]);

      const request = server.requests[0]!;
      expect(request.url).toBe("/api/v1/projects/p1/events");
      expect(request.url).not.toContain(token);
      expect(request.url).not.toContain("token=");
      expect(request.headers["last-event-id"]).toBe("10");
      expect(request.headers["authorization"]).toBe(`Bearer ${token}`);
      expect(request.headers["accept"]).toBe("text/event-stream");
      client.stop();
      await waitUntil(() => states.includes("closed"));
    } finally {
      await server.close();
    }
  });

  it("reconnects after server close and resumes with Last-Event-ID", async () => {
    const server = await startServer((_request, response, index) => {
      response.writeHead(200, { "Content-Type": "text/event-stream" });
      if (index === 0) {
        response.write(sseFrame(eventEnvelope(11)));
        response.end();
      } else {
        response.write(sseFrame(eventEnvelope(12)));
        // Keep the second connection open until the test stops the client.
        setTimeout(() => response.end(), 500);
      }
    });
    try {
      const transport = createFetchSseTransport({ baseUrl: server.baseUrl });
      const events: EventEnvelope[] = [];
      const resets: string[] = [];
      const client = new RealtimeStreamClient({
        streamKey: "project:p1",
        profileId: "profile-test",
        path: "/api/v1/projects/p1/events",
        transport,
        snapshot: {
          fetch: async () => ({ snapshot: { ok: true }, asOfSeq: 10 }),
          apply: vi.fn(),
        },
        onEvent: (event) => events.push(event),
        onReset: (reason) => resets.push(reason),
        baseBackoffMs: 5,
        maxBackoffMs: 20,
        random: () => 0.5,
      });
      client.start();
      await waitUntil(() => events.length === 2);
      expect(events.map((event) => event.seq)).toEqual([11, 12]);
      expect(resets).toEqual([]);
      expect(server.requests).toHaveLength(2);
      expect(server.requests[0]!.headers["last-event-id"]).toBe("10");
      expect(server.requests[1]!.headers["last-event-id"]).toBe("11");
      client.stop();
    } finally {
      await server.close();
    }
  });

  it("maps upstream 401 to a typed error and revokes without reconnecting", async () => {
    const server = await startServer((_request, response) => {
      response.writeHead(401, {
        "Content-Type": "application/json",
        "X-Request-Id": "req-401",
      });
      response.end(
        JSON.stringify({
          error: {
            code: "invalid_token",
            message: "Token is invalid.",
            request_id: "req-401",
            retryable: false,
          },
        }),
      );
    });
    try {
      const transport = createFetchSseTransport({ baseUrl: server.baseUrl });
      const revoked = vi.fn();
      const client = new RealtimeStreamClient({
        streamKey: "project:p1",
        profileId: "profile-test",
        path: "/api/v1/projects/p1/events",
        transport,
        snapshot: {
          fetch: async () => ({ snapshot: {}, asOfSeq: 0 }),
          apply: vi.fn(),
        },
        onRevoked: revoked,
      });
      client.start();
      await waitUntil(() => revoked.mock.calls.length === 1);
      expect(client.getState()).toBe("revoked");
      const error = revoked.mock.calls[0]![0] as AtriumApiError;
      expect(error).toBeInstanceOf(AtriumApiError);
      expect(error.status).toBe(401);
      expect(error.code).toBe("invalid_token");
      expect(error.requestId).toBe("req-401");
      await new Promise((resolve) => setTimeout(resolve, 30));
      expect(server.requests).toHaveLength(1);
    } finally {
      await server.close();
    }
  });

  it("rejects invalid paths before fetching", async () => {
    const transport = createFetchSseTransport({ baseUrl: "http://127.0.0.1:1" });
    await expect(
      transport.open(
        {
          streamId: "sse:test:1",
          profileId: "profile-test",
          path: "https://evil.example/events",
          lastEventId: null,
        },
        { onChunk: () => undefined, onClosed: () => undefined },
      ),
    ).rejects.toMatchObject({ code: "invalid_path" });
  });
});

import { describe, expect, it, vi } from "vitest";

import { AtriumApiError } from "../src/lib/api/errors";
import { computeReconnectDelay } from "../src/lib/events/backoff";
import {
  RealtimeStreamClient,
  makeStreamId,
  type ConnectionState,
} from "../src/lib/events/client";
import type {
  SseTransport,
  SseTransportHandlers,
  SseTransportRequest,
} from "../src/lib/events/transport";
import type { EventEnvelope } from "../src/lib/events/types";

describe("stream ids", () => {
  it("are unique across reloads and valid for the Rust SSE guard", () => {
    const first = makeStreamId("sse:account:profile-1");
    const second = makeStreamId("sse:account:profile-1");
    expect(first).not.toBe(second);
    for (const id of [first, second]) {
      expect(id.length).toBeLessThanOrEqual(128);
      expect(id).toMatch(/^[A-Za-z0-9:_-]+$/);
    }
  });
});

class FakeScheduler {
  private nextId = 1;
  readonly timers: Array<{ id: number; delay: number; callback: () => void }> = [];
  setTimeout = (callback: () => void, delay: number): ReturnType<typeof setTimeout> => {
    const id = this.nextId++;
    this.timers.push({ id, delay, callback });
    return id as unknown as ReturnType<typeof setTimeout>;
  };
  clearTimeout = (handle: ReturnType<typeof setTimeout>): void => {
    const id = Number(handle);
    const index = this.timers.findIndex((timer) => timer.id === id);
    if (index >= 0) this.timers.splice(index, 1);
  };
  runNext(): number | null {
    const timer = this.timers.shift();
    if (!timer) return null;
    timer.callback();
    return timer.delay;
  }
  delays(): number[] {
    return this.timers.map((timer) => timer.delay);
  }
}

interface ControlledBehavior {
  (request: SseTransportRequest, handlers: SseTransportHandlers): Promise<() => void>;
}

class ControlledTransport implements SseTransport {
  readonly opens: SseTransportRequest[] = [];
  readonly closes: string[] = [];
  handlers: SseTransportHandlers | null = null;
  behavior: ControlledBehavior = async (request, handlers) => {
    this.handlers = handlers;
    return () => {
      this.closes.push(request.streamId);
    };
  };

  async open(request: SseTransportRequest, handlers: SseTransportHandlers) {
    this.opens.push(request);
    return this.behavior(request, handlers);
  }

  chunk(data: string) {
    this.handlers?.onChunk(data);
  }

  event(event: EventEnvelope) {
    this.chunk(`id: ${event.seq}\nevent: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`);
  }

  rawEvent(event: unknown) {
    this.chunk(`data: ${JSON.stringify(event)}\n\n`);
  }

  close(status = 200) {
    const handlers = this.handlers;
    this.handlers = null;
    handlers?.onClosed(status);
  }
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

let eventCounter = 0;
function makeEvent(overrides: Partial<EventEnvelope> & { seq: number; type: string }): EventEnvelope {
  eventCounter += 1;
  const { seq, type, ...rest } = overrides;
  return {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(eventCounter).padStart(4, "0")}`,
    seq,
    stream_id: "project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    type,
    version: 1,
    project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    occurred_at: "2026-12-15T12:34:56.789Z",
    actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
    resource: { kind: "task", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03", revision: 1 },
    payload: { status: "running" },
    ...rest,
  };
}

function setupClient(overrides: {
  transport?: ControlledTransport;
  scheduler?: FakeScheduler;
  snapshot?: Array<
    | { snapshot: unknown; asOfSeq: number | null }
    | Promise<{ snapshot: unknown; asOfSeq: number | null }>
  >;
  options?: Record<string, unknown>;
} = {}) {
  const transport = overrides.transport ?? new ControlledTransport();
  const scheduler = overrides.scheduler ?? new FakeScheduler();
  const snapshotQueue = overrides.snapshot ?? [
    { snapshot: { name: "initial" }, asOfSeq: 10 },
    { snapshot: { name: "recovered" }, asOfSeq: 13 },
  ];
  let fetchIndex = 0;
  const fetchSnapshot = vi.fn(async () => {
    const item = snapshotQueue[Math.min(fetchIndex, snapshotQueue.length - 1)];
    fetchIndex += 1;
    if (!item) return { snapshot: {}, asOfSeq: 0 };
    return await item;
  });
  const applySnapshot = vi.fn();
  const events: EventEnvelope[] = [];
  const resets: string[] = [];
  const states: ConnectionState[] = [];
  const revoked = vi.fn();
  const unknown: EventEnvelope[] = [];
  const errors: AtriumApiError[] = [];
  const client = new RealtimeStreamClient<unknown>({
    streamKey: "project:test",
    profileId: "profile-test",
    path: "/api/v1/projects/p1/events",
    transport,
    snapshot: { fetch: fetchSnapshot, apply: applySnapshot },
    onEvent: (event) => events.push(event),
    onReset: (reason) => resets.push(reason),
    onStateChange: (state) => states.push(state),
    onRevoked: revoked,
    onUnknownEvent: (event) => unknown.push(event),
    onError: (error) => errors.push(error),
    setTimeout: scheduler.setTimeout,
    clearTimeout: scheduler.clearTimeout,
    random: () => 0.5,
    baseBackoffMs: 500,
    maxBackoffMs: 8000,
    ...(overrides.options ?? {}),
  });
  return {
    client,
    transport,
    scheduler,
    fetchSnapshot,
    applySnapshot,
    events,
    resets,
    states,
    revoked,
    unknown,
    errors,
  };
}

async function flush() {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe("RealtimeStreamClient snapshot-first recovery", () => {
  it("fetches the snapshot, stores as_of_seq and opens SSE with Last-Event-ID", async () => {
    const { client, transport, fetchSnapshot, applySnapshot, states } = setupClient();
    client.start();
    await flush();
    expect(fetchSnapshot).toHaveBeenCalledTimes(1);
    expect(applySnapshot).toHaveBeenCalledWith({ name: "initial" }, 10);
    expect(transport.opens).toHaveLength(1);
    expect(transport.opens[0]).toMatchObject({
      profileId: "profile-test",
      path: "/api/v1/projects/p1/events",
      lastEventId: 10,
    });
    expect(client.getLastEventId()).toBe(10);
    expect(states).toEqual(["connecting", "live"]);
    expect(client.getState()).toBe("live");
  });

  it("opens at the server head (no Last-Event-ID) when the snapshot has no cursor and accepts a non-zero first seq", async () => {
    const { client, transport, resets, events } = setupClient({
      snapshot: [{ snapshot: { name: "initial" }, asOfSeq: 0 }],
    });
    client.start();
    await flush();
    expect(transport.opens).toHaveLength(1);
    expect(transport.opens[0]!.lastEventId).toBeNull();
    expect(client.getLastEventId()).toBeNull();
    expect(client.getState()).toBe("live");

    // Global event seq is 7 because earlier project events were deleted/filtered; without a
    // Last-Event-ID cursor this is the first event from the server head and must not loop.
    transport.event(makeEvent({ seq: 7, type: "project.created" }));
    expect(events.map((event) => event.seq)).toEqual([7]);
    expect(resets).toEqual([]);
    expect(client.getLastEventId()).toBe(7);
    expect(client.getState()).toBe("live");
  });

  it("applies contiguous events, ignores duplicates/stale/unknown/malformed frames and advances seq for unknown types", async () => {
    const { client, transport, events, unknown, errors } = setupClient();
    client.start();
    await flush();

    const first = makeEvent({ seq: 11, type: "task.updated" });
    transport.event(first);
    expect(events).toHaveLength(1);
    expect(client.getLastEventId()).toBe(11);

    // Duplicate event id and old seq are ignored.
    transport.event(first);
    transport.event(makeEvent({ seq: 10, type: "task.updated" }));
    expect(events).toHaveLength(1);

    // Unknown event types are tolerated, advance seq, and never reach onEvent.
    const unknownEvent = makeEvent({ seq: 12, type: "future.unknown" });
    transport.event(unknownEvent);
    expect(events).toHaveLength(1);
    expect(unknown).toHaveLength(1);
    expect(client.getLastEventId()).toBe(12);

    // Malformed JSON and malformed envelopes are ignored without breaking the stream.
    transport.chunk("data: {not json}\n\n");
    transport.rawEvent({ ...makeEvent({ seq: 13, type: "task.updated" }), payload: [] });
    transport.rawEvent({ ...makeEvent({ seq: 13, type: "task.updated" }), type: "Bad Type" });
    expect(events).toHaveLength(1);
    expect(errors).toEqual([]);

    // Unknown payload/resource fields are ignored; a valid next event still applies.
    const next = makeEvent({
      seq: 13,
      type: "task.updated",
      payload: { status: "done", future_field: { nested: true } },
    });
    transport.event({ ...next, future_top_level: "ignored" } as EventEnvelope);
    expect(events).toHaveLength(2);
    expect(client.getLastEventId()).toBe(13);
    expect(events[1]!.type).toBe("task.updated");
  });

  it("tolerates global seq gaps on filtered streams and keeps a monotonic Last-Event-ID cursor", async () => {
    const { client, transport, scheduler, fetchSnapshot, events, resets, unknown } = setupClient({
      snapshot: [{ snapshot: { name: "initial" }, asOfSeq: 10 }],
    });
    client.start();
    await flush();
    transport.event(makeEvent({ seq: 11, type: "task.updated" }));
    expect(events.map((event) => event.seq)).toEqual([11]);

    // Server seq is global while the project stream is filtered; seq 12 belongs to another
    // project. seq 13 must apply directly without snapshot recovery.
    transport.event(makeEvent({ seq: 13, type: "task.updated" }));
    expect(events.map((event) => event.seq)).toEqual([11, 13]);
    expect(resets).toEqual([]);
    expect(fetchSnapshot).toHaveBeenCalledTimes(1);
    expect(client.getLastEventId()).toBe(13);
    expect(client.getState()).toBe("live");

    // Late/duplicate events <= cursor are ignored and never move Last-Event-ID backwards.
    transport.event(makeEvent({ seq: 12, type: "task.updated" }));
    transport.event(makeEvent({ seq: 11, type: "task.updated" }));
    expect(events.map((event) => event.seq)).toEqual([11, 13]);
    expect(client.getLastEventId()).toBe(13);

    // Cursor advances across further gaps, including unknown event types.
    transport.event(makeEvent({ seq: 19, type: "future.unknown" }));
    expect(unknown.map((event) => event.seq)).toEqual([19]);
    expect(client.getLastEventId()).toBe(19);
    transport.event(makeEvent({ seq: 25, type: "task.updated" }));
    expect(events.map((event) => event.seq)).toEqual([11, 13, 25]);
    expect(resets).toEqual([]);
    expect(fetchSnapshot).toHaveBeenCalledTimes(1);

    // Reconnect preserves the latest monotonic cursor.
    transport.close(200);
    expect(client.getState()).toBe("reconnecting");
    expect(client.getLastEventId()).toBe(25);
    scheduler.runNext();
    await flush();
    expect(transport.opens).toHaveLength(2);
    expect(transport.opens[1]!.lastEventId).toBe(25);
    expect(client.getState()).toBe("live");
  });

  it("applies buffered events with gaps during snapshot recovery without another repair loop", async () => {
    const recovery = deferred<{ snapshot: unknown; asOfSeq: number }>();
    const { client, transport, fetchSnapshot, applySnapshot, events, resets, states } = setupClient({
      snapshot: [
        { snapshot: { name: "initial" }, asOfSeq: 10 },
        recovery.promise,
      ],
    });
    client.start();
    await flush();
    transport.event(makeEvent({ seq: 11, type: "task.updated" }));
    expect(events).toHaveLength(1);

    // True stream reset triggers recovery + snapshot refetch.
    const reset = makeEvent({
      seq: 20,
      type: "stream.reset",
      payload: { reason: "cursor_expired", snapshot_required: true },
    });
    transport.event(reset);
    await flush();
    expect(resets).toContain("cursor_expired");
    expect(fetchSnapshot).toHaveBeenCalledTimes(2);
    expect(client.getState()).toBe("reconnecting");

    // Live events keep arriving on the old stream; some belong to other projects.
    const buffered14 = makeEvent({ seq: 14, type: "task.updated" });
    const buffered21 = makeEvent({ seq: 21, type: "task.updated" });
    const buffered25 = makeEvent({ seq: 25, type: "run.status_changed" });
    transport.event(buffered14);
    transport.event(buffered21);
    transport.event(buffered25);
    recovery.resolve({ snapshot: { name: "recovered" }, asOfSeq: 20 });
    await flush();
    expect(applySnapshot).toHaveBeenLastCalledWith({ name: "recovered" }, 20);
    // Buffered <= as_of_seq dropped; newer events apply even with gaps in their own sequence.
    expect(events.map((event) => event.seq)).toEqual([11, 21, 25]);
    expect(client.getLastEventId()).toBe(25);
    expect(transport.opens[1]!.lastEventId).toBe(25);
    expect(states).toContain("reconnecting");
    expect(client.getState()).toBe("live");
    expect(resets).not.toContain("seq_gap");

    // Replaying seq 21 after resume is ignored.
    transport.event(buffered21);
    expect(events.map((event) => event.seq)).toEqual([11, 21, 25]);
  });

  it("buffers live events during recovery before applying snapshot and drops events <= as_of_seq", async () => {
    const recovery = deferred<{ snapshot: unknown; asOfSeq: number }>();
    const { client, transport, events, applySnapshot } = setupClient({
      snapshot: [{ snapshot: { name: "initial" }, asOfSeq: 10 }, recovery.promise],
    });
    client.start();
    await flush();
    // stream.reset triggers recovery; snapshot fetch pending.
    const reset = makeEvent({
      seq: 20,
      type: "stream.reset",
      payload: { reason: "cursor_expired", snapshot_required: true },
    });
    transport.event(reset);
    await flush();
    expect(client.getState()).toBe("reconnecting");
    // Live events continue on old stream while recovery is pending.
    const stale = makeEvent({ seq: 20, type: "task.updated" });
    const buffered21 = makeEvent({ seq: 21, type: "task.updated" });
    const buffered22 = makeEvent({ seq: 22, type: "task.updated" });
    transport.event(stale);
    transport.event(buffered21);
    transport.event(buffered22);
    expect(events).toHaveLength(0);
    recovery.resolve({ snapshot: { name: "recovered" }, asOfSeq: 21 });
    await flush();
    expect(applySnapshot).toHaveBeenLastCalledWith({ name: "recovered" }, 21);
    expect(events.map((event) => event.seq)).toEqual([22]);
    expect(client.getLastEventId()).toBe(22);
    expect(transport.opens).toHaveLength(2);
    expect(transport.opens[1]!.lastEventId).toBe(22);
    expect(client.getState()).toBe("live");
  });

  it("handles stream.reset by refetching snapshots and resuming from the reset head sequence", async () => {
    const { client, transport, applySnapshot, events, resets } = setupClient({
      snapshot: [
        { snapshot: { name: "initial" }, asOfSeq: 10 },
        { snapshot: { name: "after-reset" }, asOfSeq: 20 },
      ],
    });
    client.start();
    await flush();
    const reset = makeEvent({
      seq: 20,
      type: "stream.reset",
      payload: { reason: "cursor_expired", snapshot_required: true },
    });
    transport.event(reset);
    await flush();
    expect(resets).toContain("cursor_expired");
    expect(applySnapshot).toHaveBeenLastCalledWith({ name: "after-reset" }, 20);
    expect(transport.opens).toHaveLength(2);
    expect(transport.opens[1]!.lastEventId).toBe(20);
    expect(events).toHaveLength(0);
    expect(client.getState()).toBe("live");
    transport.event(makeEvent({ seq: 21, type: "task.updated" }));
    expect(events.map((event) => event.seq)).toEqual([21]);
  });

  it("reconnects with exponential backoff and jitter using Last-Event-ID", async () => {
    const { client, transport, scheduler, states, errors } = setupClient({
      snapshot: [{ snapshot: {}, asOfSeq: 4 }],
    });
    client.start();
    await flush();
    expect(client.getState()).toBe("live");

    transport.close(200);
    expect(client.getState()).toBe("reconnecting");
    expect(scheduler.timers).toHaveLength(1);
    expect(scheduler.timers[0]!.delay).toBe(
      computeReconnectDelay(0, { baseMs: 500, maxMs: 8000, random: () => 0.5 }),
    );

    // Reconnect succeeds with the same Last-Event-ID.
    scheduler.runNext();
    await flush();
    expect(transport.opens).toHaveLength(2);
    expect(transport.opens[1]!.lastEventId).toBe(4);
    expect(client.getState()).toBe("live");

    // Failed reconnect attempts grow the delay (attempt is reset after a successful open).
    transport.behavior = async () => {
      throw new AtriumApiError({
        code: "network_error",
        message: "offline",
        status: null,
        retryable: true,
      });
    };
    transport.close(200);
    const firstDelay = scheduler.timers[0]!.delay;
    scheduler.runNext();
    await flush();
    expect(errors.length).toBeGreaterThanOrEqual(1);
    const secondDelay = scheduler.timers[0]!.delay;
    expect(secondDelay).toBeGreaterThan(firstDelay);
    expect(secondDelay).toBe(computeReconnectDelay(1, { baseMs: 500, maxMs: 8000, random: () => 0.5 }));
    expect(states).toContain("reconnecting");
  });

  it("treats 401/403 as revocation: stops streaming, never reconnects, and reports the error", async () => {
    for (const status of [401, 403]) {
      const transport = new ControlledTransport();
      transport.behavior = async () => {
        throw new AtriumApiError({
          code: status === 401 ? "invalid_token" : "forbidden",
          message: "Revoked",
          status,
          retryable: false,
        });
      };
      const { client, scheduler, revoked } = setupClient({
        transport,
        snapshot: [{ snapshot: {}, asOfSeq: 1 }],
      });
      client.start();
      await flush();
      expect(client.getState()).toBe("revoked");
      expect(revoked).toHaveBeenCalledTimes(1);
      expect(revoked.mock.calls[0]![0].status).toBe(status);
      expect(scheduler.timers).toHaveLength(0);
      expect(transport.opens).toHaveLength(1);
      transport.close(200);
      expect(client.getState()).toBe("revoked");
      expect(scheduler.timers).toHaveLength(0);
    }
  });

  it("recovers from 409/410 cursor errors by refetching the snapshot", async () => {
    for (const [status, reason] of [
      [409, "cursor_conflict"],
      [410, "cursor_gone"],
    ] as const) {
      const transport = new ControlledTransport();
      let calls = 0;
      transport.behavior = async (request, handlers) => {
        calls += 1;
        if (calls === 1) {
          throw new AtriumApiError({
            code: "conflict",
            message: "cursor rejected",
            status,
            retryable: false,
          });
        }
        transport.handlers = handlers;
        return () => {
          transport.closes.push(request.streamId);
        };
      };
      const { client, fetchSnapshot, resets, applySnapshot } = setupClient({
        transport,
        snapshot: [
          { snapshot: { name: "initial" }, asOfSeq: 5 },
          { snapshot: { name: "recovered" }, asOfSeq: 9 },
        ],
      });
      client.start();
      await flush();
      expect(fetchSnapshot).toHaveBeenCalledTimes(2);
      expect(resets).toContain(reason);
      expect(applySnapshot).toHaveBeenLastCalledWith({ name: "recovered" }, 9);
      expect(transport.opens).toHaveLength(2);
      expect(transport.opens[1]!.lastEventId).toBe(9);
      expect(client.getState()).toBe("live");
    }
  });

  it("uses the fallback path once when the primary stream returns 404", async () => {
    const transport = new ControlledTransport();
    transport.behavior = async (request, handlers) => {
      if (request.path === "/api/v1/me/events") {
        throw new AtriumApiError({
          code: "not_found",
          message: "Not found",
          status: 404,
          retryable: false,
        });
      }
      transport.handlers = handlers;
      return () => {
        transport.closes.push(request.streamId);
      };
    };
    const client = new RealtimeStreamClient({
      streamKey: "account",
      profileId: "profile-test",
      path: "/api/v1/me/events",
      fallbackPath: "/api/v1/events",
      transport,
      snapshot: { fetch: async () => ({ snapshot: {}, asOfSeq: 0 }), apply: vi.fn() },
      setTimeout: new FakeScheduler().setTimeout,
      clearTimeout: new FakeScheduler().clearTimeout,
    });
    client.start();
    await flush();
    expect(transport.opens.map((open) => open.path)).toEqual([
      "/api/v1/me/events",
      "/api/v1/events",
    ]);
    expect(client.getState()).toBe("live");
  });

  it("stops cleanly: closes the transport, ignores late chunks and schedules no reconnect", async () => {
    const { client, transport, scheduler, events } = setupClient();
    client.start();
    await flush();
    client.stop();
    expect(client.getState()).toBe("closed");
    expect(transport.closes).toHaveLength(1);
    expect(scheduler.timers).toHaveLength(0);
    transport.event(makeEvent({ seq: 11, type: "task.updated" }));
    expect(events).toHaveLength(0);
    client.stop();
    expect(transport.closes).toHaveLength(1);
  });
});

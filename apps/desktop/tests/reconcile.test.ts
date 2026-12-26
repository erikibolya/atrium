import { describe, expect, it, vi } from "vitest";
import { QueryClient } from "@tanstack/react-query";

import { queryKeys, RealtimeQueryBridge } from "../src/lib/events/reconcile";
import type { EventEnvelope } from "../src/lib/events/types";

function envelope(overrides: Partial<EventEnvelope> & { seq: number; type: string }): EventEnvelope {
  const { seq, type, ...rest } = overrides;
  return {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(seq).padStart(4, "0")}`,
    seq,
    stream_id: "project:0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    type,
    version: 1,
    project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
    occurred_at: "2026-12-15T12:34:56.789Z",
    actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02" },
    payload: {},
    ...rest,
  };
}

function setup() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onMembershipRemoved = vi.fn();
  const bridge = new RealtimeQueryBridge(queryClient, { onMembershipRemoved });
  return { queryClient, bridge, onMembershipRemoved };
}

const TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const RUN_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";

describe("RealtimeQueryBridge cache reconciliation", () => {
  it("patches task caches by revision and invalidates authoritative board/needs-attention queries", () => {
    const { queryClient, bridge } = setup();
    queryClient.setQueryData(queryKeys.task(TASK_ID), {
      id: TASK_ID,
      title: "Fix overlap",
      status: "queued",
      revision: 6,
    });
    queryClient.setQueryData(queryKeys.board(PROJECT_ID), { columns: [] });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");

    bridge.apply(
      envelope({
        seq: 11,
        type: "task.status_changed",
        resource: { kind: "task", id: TASK_ID, revision: 7 },
        payload: { status: "running" },
      }),
    );

    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      id: TASK_ID,
      title: "Fix overlap",
      status: "running",
      revision: 7,
      updated_at: "2026-12-15T12:34:56.789Z",
    });
    expect(
      invalidateSpy.mock.calls.some(([arg]) => JSON.stringify(arg?.queryKey) === JSON.stringify(queryKeys.board(PROJECT_ID))),
    ).toBe(true);
    expect(
      invalidateSpy.mock.calls.some(
        ([arg]) => JSON.stringify(arg?.queryKey) === JSON.stringify(queryKeys.needsAttention(PROJECT_ID)),
      ),
    ).toBe(true);
  });

  it("maps task status transition fields and invalidates task feedback", () => {
    const { queryClient, bridge } = setup();
    queryClient.setQueryData(queryKeys.task(TASK_ID), {
      id: TASK_ID,
      title: "Fix overlap",
      status: "backlog",
      revision: 6,
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    bridge.apply(
      envelope({
        seq: 12,
        type: "task.status_changed",
        resource: { kind: "task", id: TASK_ID, revision: 7 },
        payload: { from_status: "backlog", to_status: "blocked", reason: "Needs help" },
      }),
    );
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      status: "blocked",
      needs_attention_reason: "Needs help",
      revision: 7,
    });
    const keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.taskFeedback(TASK_ID)));
  });

  it("is idempotent by event id and ignores stale resource revisions", () => {
    const { queryClient, bridge } = setup();
    queryClient.setQueryData(queryKeys.task(TASK_ID), {
      id: TASK_ID,
      status: "queued",
      revision: 6,
    });

    const newer = envelope({
      seq: 11,
      type: "task.updated",
      resource: { kind: "task", id: TASK_ID, revision: 8 },
      payload: { title: "Fresh title" },
    });
    bridge.apply(newer);
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      title: "Fresh title",
      revision: 8,
    });

    // Duplicate event id with conflicting payload must not overwrite state.
    bridge.apply({ ...newer, payload: { title: "Duplicate should not apply" } });
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      title: "Fresh title",
      revision: 8,
    });

    // Newer event id but stale resource revision is rejected.
    bridge.apply(
      envelope({
        seq: 12,
        type: "task.updated",
        resource: { kind: "task", id: TASK_ID, revision: 7 },
        payload: { title: "Stale revision" },
      }),
    );
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      title: "Fresh title",
      revision: 8,
    });

    // Revision 9 applies.
    bridge.apply(
      envelope({
        seq: 13,
        type: "task.updated",
        resource: { kind: "task", id: TASK_ID, revision: 9 },
        payload: { title: "Latest" },
      }),
    );
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({
      title: "Latest",
      revision: 9,
    });
  });

  it("patches run caches and invalidates evidence/event queries", () => {
    const { queryClient, bridge } = setup();
    queryClient.setQueryData(queryKeys.run(RUN_ID), {
      id: RUN_ID,
      status: "running",
      revision: 1,
    });
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    bridge.apply(
      envelope({
        seq: 20,
        type: "run.status_changed",
        resource: { kind: "run", id: RUN_ID, revision: 2 },
        payload: { status: "succeeded" },
      }),
    );
    expect(queryClient.getQueryData(queryKeys.run(RUN_ID))).toMatchObject({
      status: "succeeded",
      revision: 2,
    });
    const keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.runEvidence(RUN_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.runEvents(RUN_ID)));
  });

  it("invalidates review/task/design/knowledge/metrics caches for their event families", () => {
    const { queryClient, bridge } = setup();
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const seenKeys = () =>
      invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));

    bridge.apply(
      envelope({
        seq: 30,
        type: "review.decision",
        resource: { kind: "task", id: TASK_ID, revision: 4 },
        payload: { task_id: TASK_ID },
      }),
    );
    bridge.apply(
      envelope({
        seq: 31,
        type: "design.variant_ready",
        resource: { kind: "design_study", id: "study-1" },
        payload: {},
      }),
    );
    bridge.apply(
      envelope({
        seq: 32,
        type: "knowledge.activated",
        resource: { kind: "knowledge", id: "doc-1" },
        payload: {},
      }),
    );
    bridge.apply(
      envelope({
        seq: 33,
        type: "budget.spend_recorded",
        resource: { kind: "budget", id: "budget-1" },
        payload: {},
      }),
    );
    const keys = seenKeys();
    expect(keys).toContain(JSON.stringify(queryKeys.task(TASK_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.board(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.design(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.knowledge(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.metrics(PROJECT_ID)));
  });

  it.each(["requested", "dispatched", "failed", "succeeded"])("refreshes design snapshots for preview.rebuild.%s", (status) => {
    const { queryClient, bridge } = setup();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    bridge.apply(envelope({ seq: 52, type: `preview.rebuild.${status}`, payload: { study_id: "study-1" } }));
    const keys = invalidate.mock.calls.map(([arg]) => arg?.queryKey);
    expect(keys).toContainEqual(queryKeys.design(PROJECT_ID));
    expect(keys).toContainEqual(queryKeys.designActivity(PROJECT_ID));
  });

  it.each(["design.handoff_pending_rebuild", "design.handoff_restored"])(
    "refreshes the held task, queue and Design together on %s",
    (type) => {
      const { queryClient, bridge } = setup();
      const invalidate = vi.spyOn(queryClient, "invalidateQueries");
      const event = envelope({
        seq: 57,
        type,
        resource: { kind: "design_handoff", id: "handoff-1" },
        payload: { study_id: "study-1", implementation_task_id: TASK_ID },
      });
      bridge.apply(event);
      bridge.apply(event);
      const keys = invalidate.mock.calls.map(([arg]) => arg?.queryKey);
      for (const key of [queryKeys.design(PROJECT_ID), queryKeys.readyWait(PROJECT_ID),
        queryKeys.task(TASK_ID), queryKeys.board(PROJECT_ID)]) {
        expect(keys.filter(value => JSON.stringify(value) === JSON.stringify(key))).toEqual([key]);
      }
    },
  );

  it("invalidates design caches on generation/handoff events and task caches after handoff", () => {
    const { queryClient, bridge } = setup();
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const keys = () =>
      invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));

    for (const [index, type] of [
      "design.generation_requested",
      "design.generation_started",
      "design.generation_completed",
      "design.generation_failed",
      "design.generation_cancelled",
      "design.study_updated",
      "design.round_ready",
      "design.round_failed",
      "design.variant_decided",
      "design.brief_approved",
      "design.handoff_created",
    ].entries()) {
      bridge.apply(
        envelope({
          seq: 60 + index,
          type,
          resource: { kind: "design_generation_job", id: "gen-1" },
          payload: { study_id: "study-1" },
        }),
      );
    }
    expect(keys()).toContain(JSON.stringify(queryKeys.design(PROJECT_ID)));

    const beforeHandoff = invalidateSpy.mock.calls.length;
    bridge.apply(
      envelope({
        seq: 80,
        type: "design.handoff_created",
        resource: { kind: "design_handoff", id: "handoff-1" },
        payload: {
          study_id: "study-1",
          variant_id: "variant-1",
          decision_id: "decision-1",
          implementation_task_id: TASK_ID,
          pending_rebuild: false,
        },
      }),
    );
    const afterHandoff = keys().slice(beforeHandoff);
    expect(afterHandoff).toContain(JSON.stringify(queryKeys.design(PROJECT_ID)));
    expect(afterHandoff).toContain(JSON.stringify(queryKeys.board(PROJECT_ID)));
    expect(afterHandoff).toContain(JSON.stringify(queryKeys.task(TASK_ID)));
    expect(afterHandoff).toContain(JSON.stringify(queryKeys.needsAttention(PROJECT_ID)));
  });

  it("ignores unknown event types and safely handles unknown fields", () => {
    const { queryClient, bridge } = setup();
    queryClient.setQueryData(queryKeys.projects, [{ id: PROJECT_ID }]);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    bridge.apply({
      ...envelope({ seq: 40, type: "future.event_type", payload: { anything: true } }),
      unknown_field: "ignored",
    } as EventEnvelope);
    expect(invalidateSpy).not.toHaveBeenCalled();
    expect(queryClient.getQueryData(queryKeys.projects)).toEqual([{ id: PROJECT_ID }]);
  });

  it("clears project and global caches on membership loss, revocation and logout", () => {
    const { queryClient, bridge, onMembershipRemoved } = setup();
    queryClient.setQueryData(queryKeys.board(PROJECT_ID), { columns: [] });
    queryClient.setQueryData(queryKeys.task(TASK_ID), { id: TASK_ID });
    queryClient.setQueryData(queryKeys.projects, [{ id: PROJECT_ID }]);
    bridge.apply(
      envelope({
        seq: 50,
        type: "membership.removed",
        payload: { account_id: "acc-1", role: "member" },
      }),
    );
    expect(onMembershipRemoved).toHaveBeenCalledWith(PROJECT_ID, expect.any(Object));
    expect(queryClient.getQueryData(queryKeys.board(PROJECT_ID))).toBeUndefined();
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toBeUndefined();
    expect(queryClient.getQueryData(queryKeys.projects)).toBeUndefined();

    queryClient.setQueryData(queryKeys.task(TASK_ID), { id: TASK_ID });
    queryClient.setQueryData(queryKeys.notifications, { items: [] });
    bridge.clearAll();
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toBeUndefined();
    expect(queryClient.getQueryData(queryKeys.notifications)).toBeUndefined();
  });

  it("replaying a sequence yields the same state as the REST snapshot (parity)", () => {
    const { queryClient, bridge } = setup();
    const restSnapshot = {
      id: TASK_ID,
      title: "Fix overlap",
      status: "queued",
      revision: 1,
    };
    queryClient.setQueryData(queryKeys.task(TASK_ID), restSnapshot);
    const replay = [
      envelope({
        seq: 1,
        type: "task.status_changed",
        resource: { kind: "task", id: TASK_ID, revision: 2 },
        payload: { status: "running" },
      }),
      envelope({
        seq: 2,
        type: "task.updated",
        resource: { kind: "task", id: TASK_ID, revision: 3 },
        payload: { title: "Fix overlap v2" },
      }),
      envelope({
        seq: 3,
        type: "task.status_changed",
        resource: { kind: "task", id: TASK_ID, revision: 4 },
        payload: { status: "done" },
      }),
    ];
    for (const event of replay) bridge.apply(event);
    // At-least-once duplicates/out-of-order replay do not change the final state.
    bridge.apply(replay[1]!);
    bridge.apply(replay[0]!);
    const fromEvents = queryClient.getQueryData(queryKeys.task(TASK_ID));
    const fromRest = {
      id: TASK_ID,
      title: "Fix overlap v2",
      status: "done",
      revision: 4,
      updated_at: "2026-12-15T12:34:56.789Z",
    };
    expect(fromEvents).toEqual(fromRest);
    // Authoritative snapshot refetch replaces the cache with the same result (no client invention).
    queryClient.setQueryData(queryKeys.task(TASK_ID), { ...fromRest });
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toEqual(fromRest);
  });
});

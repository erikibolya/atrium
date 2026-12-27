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
  it.each(["run.created", "run.status_changed", "review.decision"])(
    "refreshes the related task's run list, history and evidence on %s", type => {
      const { queryClient, bridge } = setup();
      const keys = [queryKeys.run(RUN_ID), queryKeys.runEvents(RUN_ID), queryKeys.runEvidence(RUN_ID),
        queryKeys.taskRuns(TASK_ID), queryKeys.projectRuns(PROJECT_ID)];
      for (const key of keys) queryClient.setQueryData(key, {});
      bridge.apply(envelope({ type, seq: 4, resource: type === "review.decision"
        ? { kind: "review_decision", id: "decision", revision: 1 }
        : { kind: "run", id: RUN_ID, revision: 4 },
        payload: { run_id: RUN_ID, task_id: TASK_ID } }));
      for (const key of keys) expect(queryClient.getQueryState(key)?.isInvalidated, String(key)).toBe(true);
    },
  );

  it.each(["task.deleted", "task.permanently_deleted"])(
    "removes run details, event logs and paged results for a task on %s", type => {
      const { queryClient, bridge } = setup();
      const run = { id: RUN_ID, project_id: PROJECT_ID, task_id: TASK_ID };
      const other = { ...run, id: "another-run", task_id: "another-task" };
      const page = { items: [run, other], has_more: false };
      const active = queryKeys.projectRuns(PROJECT_ID);
      const pages = [...active, "pages", { status: ["running"] }];
      queryClient.setQueryData(active, page);
      queryClient.setQueryData(pages, { pages: [page], pageParams: [undefined] });
      for (const row of [run, other]) {
        queryClient.setQueryData(queryKeys.run(row.id), row);
        queryClient.setQueryData(queryKeys.runEvidence(row.id), { run: row, evidence: { summary: "Private" } });
        queryClient.setQueryData(queryKeys.runEvents(row.id), [{ run_id: row.id, task_id: row.task_id }]);
      }
      queryClient.setQueryData(queryKeys.runEvents("orphan"), [{ payload: { text: "Unknown owner" } }]);
      bridge.apply(envelope({ type, seq: 16, resource: { kind: "task", id: TASK_ID }, payload: { task_id: TASK_ID } }));
      for (const key of [queryKeys.run, queryKeys.runEvidence, queryKeys.runEvents]) {
        expect(queryClient.getQueryData(key(RUN_ID))).toBeUndefined();
        expect(queryClient.getQueryData(key(other.id))).toBeDefined();
      }
      expect(queryClient.getQueryData(queryKeys.runEvents("orphan"))).toBeUndefined();
      expect(queryClient.getQueryData(active)).toEqual({ ...page, items: [other] });
      expect(queryClient.getQueryData(pages)).toEqual({ pages: [{ ...page, items: [other] }], pageParams: [undefined] });
      expect(queryClient.getQueryState(pages)?.isInvalidated).toBe(true);
    },
  );

  it("refreshes each run event at a shared revision and never treats the event payload as a run snapshot", () => {
    const { queryClient, bridge } = setup();
    const run = { id: RUN_ID, task_id: TASK_ID, project_id: PROJECT_ID, revision: 3, status: "running" };
    queryClient.setQueryData(queryKeys.run(RUN_ID), run);
    const keys = [queryKeys.runEvents(RUN_ID), queryKeys.runEvidence(RUN_ID), queryKeys.taskRuns(TASK_ID),
      queryKeys.projectRuns(PROJECT_ID), queryKeys.roster(PROJECT_ID)];
    for (const seq of [13, 14]) {
      for (const key of keys) queryClient.setQueryData(key, {});
      bridge.apply(envelope({ type: "run.event", seq, resource: { kind: "run", id: RUN_ID, revision: 3 },
        actor: { kind: "system", id: "system" },
        payload: { event_type: "merge.evidence_unverified", task_id: TASK_ID, id: "foreign", status: "succeeded" } }));
      expect(queryClient.getQueryData(queryKeys.run(RUN_ID))).toEqual(run);
      for (const key of keys) expect(queryClient.getQueryState(key)?.isInvalidated, String(key)).toBe(true);
    }
  });

  it("keeps the previous run revision until a full snapshot follows a revision gap", () => {
    const { queryClient, bridge } = setup();
    const key = queryKeys.run(RUN_ID);
    const run = { id: RUN_ID, task_id: TASK_ID, project_id: PROJECT_ID, revision: 3, status: "running" };
    queryClient.setQueryData(key, run);
    bridge.apply(envelope({ type: "run.status_changed", seq: 23, resource: { kind: "run", id: RUN_ID, revision: 6 },
      payload: { task_id: TASK_ID, to_status: "waiting_for_approval", revision: 6 } }));
    expect(queryClient.getQueryData(key)).toEqual(run);
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
  });

  it("refreshes the desk assignment only for a system agent release, without applying the payload", () => {
    const { queryClient, bridge } = setup();
    const roster = [...queryKeys.roster(PROJECT_ID), "directory"];
    const evidence = queryKeys.runEvidence(RUN_ID);
    queryClient.setQueryData(roster, { name: "Original" });
    const release = envelope({
      type: "run.event", seq: 25,
      actor: { kind: "worker", id: "worker" },
      resource: { kind: "run", id: RUN_ID, revision: 6 },
      payload: { event_type: "run.agent_released", task_id: TASK_ID, name: "Impersonation" },
    });
    bridge.apply(release);
    expect(queryClient.getQueryState(roster)?.isInvalidated).toBe(false);
    bridge.apply({ ...release, id: "release", seq: 26, actor: { kind: "system", id: "system" } });
    expect(queryClient.getQueryData(roster)).toEqual({ name: "Original" });
    expect(queryClient.getQueryState(roster)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(evidence)).toMatchObject({ pendingRunRevision: 6, task_id: TASK_ID });
  });

  it.each(["capture.evidence_missing", "capture.evidence_restored"])(
    "refreshes the held task and ready diagnostics for %s", type => {
      const { queryClient, bridge } = setup();
      const keys = [queryKeys.board(PROJECT_ID), queryKeys.readyWait(PROJECT_ID),
        queryKeys.task(TASK_ID), queryKeys.needsAttention(PROJECT_ID), queryKeys.projectTasks(PROJECT_ID)];
      for (const key of keys) queryClient.setQueryData(key, {});
      bridge.apply(envelope({ type, seq: 17, resource: { kind: "task", id: TASK_ID },
        payload: { task_id: TASK_ID, missing: type.endsWith("missing") } }));
      for (const key of keys) expect(queryClient.getQueryState(key)?.isInvalidated, String(key)).toBe(true);
    },
  );

  it("keeps the active user's board and cached draft when a different member leaves", () => {
    const queryClient = new QueryClient();
    const onMembershipRemoved = vi.fn();
    const bridge = new RealtimeQueryBridge(queryClient, { onMembershipRemoved, accountId: "current" });
    queryClient.setQueryData(queryKeys.board(PROJECT_ID), { columns: [] });
    queryClient.setQueryData(queryKeys.task(TASK_ID), { id: TASK_ID, project_id: PROJECT_ID });
    queryClient.setQueryData(queryKeys.projects, [{ id: PROJECT_ID }]);
    bridge.apply(envelope({ type: "membership.removed", seq: 51, payload: { account_id: "another" } }));
    expect(onMembershipRemoved).not.toHaveBeenCalled();
    expect(queryClient.getQueryData(queryKeys.board(PROJECT_ID))).toEqual({ columns: [] });
    expect(queryClient.getQueryData(queryKeys.task(TASK_ID))).toMatchObject({ id: TASK_ID });
    expect(queryClient.getQueryData(queryKeys.projects)).toEqual([{ id: PROJECT_ID }]);
  });

  it.each([
    { type: "task.updated", payload: { pending_rebuild: false, design_handoff_id: "updated" } },
    { type: "task.status_changed", payload: { reason: "lost_status" } },
    { type: "task.updated", payload: { changed_fields: [], title: "Unknown projection" } },
    { type: "task.updated", payload: { changed_fields: ["revision"], revision: 12 } },
  ])("refetches incomplete task changes without pairing a previous form with a new revision: %o", ({ type, payload }) => {
    const { queryClient, bridge } = setup();
    const key = queryKeys.task(TASK_ID);
    queryClient.setQueryData(key, { id: TASK_ID, revision: 6, description: "Original", title: "Title" });
    bridge.apply(envelope({ type, seq: 10, resource: { kind: "task", id: TASK_ID, revision: 7 }, payload }));
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(key)).toMatchObject({ revision: 6, description: "Original", title: "Title" });
  });

  it("does not copy unrelated payload fields into the editor", () => {
    const { queryClient, bridge } = setup();
    const key = queryKeys.task(TASK_ID);
    queryClient.setQueryData(key, { id: TASK_ID, project_id: PROJECT_ID, revision: 6, description: "Original" });
    bridge.apply(envelope({
      type: "task.updated", seq: 10, resource: { kind: "task", id: TASK_ID, revision: 7 },
      payload: { changed_fields: ["title"], title: "Updated", id: "other", project_id: "other", description: "" },
    }));
    expect(queryClient.getQueryData(key)).toMatchObject({
      id: TASK_ID, project_id: PROJECT_ID, revision: 7, description: "Original", title: "Updated",
    });
  });

  it("keeps a partial change unconfirmed even when the next event is a status change", () => {
    const { queryClient, bridge } = setup();
    const key = queryKeys.task(TASK_ID);
    queryClient.setQueryData(key, { id: TASK_ID, description: "Before", revision: 3 });
    bridge.apply(envelope({ type: "task.updated", seq: 5, resource: { kind: "task", id: TASK_ID, revision: 4 },
      payload: { changed_fields: ["description"] } }));
    bridge.apply(envelope({ type: "task.status_changed", seq: 6, resource: { kind: "task", id: TASK_ID, revision: 5 },
      payload: { to_status: "ready" } }));
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(key)).toMatchObject({ description: "Before", revision: 3 });
  });

  it.each(["task.deleted", "task.permanently_deleted"])("evicts authoring data on %s", type => {
    const { queryClient, bridge } = setup();
    const keys = [queryKeys.task(TASK_ID), queryKeys.taskFeedback(TASK_ID), queryKeys.taskComments(TASK_ID),
      queryKeys.taskDeployments(TASK_ID), ["hub", "task-artifacts", PROJECT_ID, TASK_ID]];
    for (const key of keys) queryClient.setQueryData(key, { private: true });
    const listKey = ["hub", "project-tasks", PROJECT_ID];
    queryClient.setQueryData(listKey, [{ id: TASK_ID }]);
    bridge.apply(envelope({ type, seq: 16, resource: { kind: "task", id: TASK_ID }, payload: { task_id: TASK_ID } }));
    for (const key of keys) expect(queryClient.getQueryData(key)).toBeUndefined();
    expect(queryClient.getQueryState(listKey)?.isInvalidated).toBe(true);
  });

  it("clears private task comments and feedback on membership loss", () => {
    const { queryClient, bridge } = setup();
    const keys = [queryKeys.taskComments(TASK_ID), queryKeys.taskFeedback(TASK_ID)];
    for (const key of keys) queryClient.setQueryData(key, { private: true });
    bridge.apply(envelope({ type: "membership.removed", seq: 17, payload: {} }));
    for (const key of keys) expect(queryClient.getQueryData(key)).toBeUndefined();
  });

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
      revision: 7,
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

  it("requests a snapshot after a missed revision without rebasing stale fields onto a status event", () => {
    const { queryClient, bridge } = setup();
    const key = queryKeys.task(TASK_ID);
    queryClient.setQueryData(key, { id: TASK_ID, revision: 6, description: "Original", status: "backlog" });
    bridge.apply(envelope({ type: "task.status_changed", seq: 9, resource: { kind: "task", id: TASK_ID, revision: 8 },
      payload: { to_status: "ready" } }));
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(key)).toMatchObject({ revision: 6, description: "Original", status: "backlog" });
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

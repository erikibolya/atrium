import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import {
  createWatchedCaptureStorage,
  deriveActivityBadges,
  normalizeDesignActivity,
} from "../src/lib/activity";
import { queryKeys, RealtimeQueryBridge } from "../src/lib/events/reconcile";
import { isKnownEventType } from "../src/lib/events/types";
import type { ProxyRequest, ApiResponse } from "../src/lib/runtime/types";
import type { DesignStudioActivityView } from "../src/modules/studio";
import {
  createMemoryDraftStorage,
  type DesktopCaptureDraft,
} from "../src/modules/capture";
import {
  RUNTIME_PROJECT_ID,
  RUNTIME_PROJECT_ID_2,
  createRuntimeForTest,
  failedCaptureDraft,
  makeRuntimeServer,
} from "./p6_05_runtime_fakes";
import { QueryClient } from "@tanstack/react-query";

function makeActivity(
  projectId: string,
  counts: Partial<DesignStudioActivityView["counts"]> = {},
): DesignStudioActivityView {
  return {
    project_id: projectId,
    generated_at: "2026-12-16T10:00:00.000Z",
    counts: {
      total: 0,
      brief_ready: 0,
      generating: 0,
      rendering: 0,
      awaiting_decision: 0,
      approved: 0,
      rejected: 0,
      failed: 0,
      new_variants_ready: 0,
      ...counts,
    },
    studies: [],
  };
}

function json(body: unknown): ApiResponse {
  return {
    status: 200,
    body: JSON.stringify(body),
    content_type: "application/json",
  };
}

interface ActivityServerOptions {
  attention?: Record<string, number>;
  activity?: Record<string, DesignStudioActivityView>;
  gates?: Record<string, Promise<void>>;
}

function createActivityServer(options: ActivityServerOptions = {}) {
  const base = makeRuntimeServer();
  const state = {
    attention: { ...(options.attention ?? {}) },
    activity: { ...(options.activity ?? {}) },
  };
  const gates = { ...(options.gates ?? {}) };
  const handler = (request: ProxyRequest): ApiResponse | Promise<ApiResponse> => {
    const url = new URL(request.path, "http://localhost");
    const method = request.method.toUpperCase();
    const match = /^\/api\/v1\/projects\/([^/]+)\/(needs-attention|design\/activity)$/.exec(
      url.pathname,
    );
    if (method === "GET" && match) {
      const projectId = decodeURIComponent(match[1]!);
      const resource = match[2];
      if (resource === "needs-attention") {
        const total = state.attention[projectId] ?? 0;
        return json({
          project_id: projectId,
          generated_at: "2026-12-16T10:00:00.000Z",
          total,
          counts: [],
          items: [],
          truncated: false,
        });
      }
      const gate = gates[projectId];
      const response = () => json(state.activity[projectId] ?? makeActivity(projectId));
      return gate ? gate.then(response) : response();
    }
    return base.handler(request);
  };
  return {
    server: { ...base, handler },
    state,
    gates,
    requestIds: base.requestIds,
  };
}

async function renderShell(options: {
  locale?: "en" | "cs";
  withCaptureInvoke?: boolean;
  captureDraft?: DesktopCaptureDraft | null;
  server: ReturnType<typeof createActivityServer>;
}) {
  const { fake, runtime } = createRuntimeForTest({
    server: options.server.server as ReturnType<typeof makeRuntimeServer>,
    locale: options.locale,
    withCaptureInvoke: options.withCaptureInvoke,
    captureDraft: options.captureDraft,
  });
  const result = render(
    <App
      runtime={runtime}
      initialSettings={fake.state.settings}
      initialLabel="hub"
      locale={options.locale}
    />,
  );
  await screen.findByRole("navigation", {
    name: /Workspace modules|Moduly pracovního prostoru/,
  });
  return { fake, runtime, ...result };
}

function projectStream(fake: ReturnType<typeof createRuntimeForTest>["fake"], projectId: string) {
  return fake.calls.eventsOpen.find((request) =>
    request.path.includes(`/projects/${projectId}/events`),
  );
}

function eventFrame(
  seq: number,
  type: string,
  projectId: string,
  payload: Record<string, unknown> = {},
) {
  const event = {
    id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${seq.toString().padStart(4, "0")}`,
    seq,
    stream_id: `project:${projectId}`,
    type,
    version: 1,
    project_id: projectId,
    occurred_at: "2026-12-16T10:05:00.000Z",
    actor: { kind: "system", id: "system" },
    payload,
  };
  return `id: ${seq}\nevent: ${type}\ndata: ${JSON.stringify(event)}\n\n`;
}

afterEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("activity rail projection selectors", () => {
  it("omits badges in zero/inactive states for every module", () => {
    const projection = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID,
      hubNeedsAttention: 0,
      designActivity: makeActivity(RUNTIME_PROJECT_ID),
      captureDrafts: [],
    });
    expect(projection.badges).toEqual({});
  });

  it("prioritizes design failures while exposing all authoritative signals", () => {
    const projection = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID,
      designActivity: makeActivity(RUNTIME_PROJECT_ID, {
        failed: 1,
        new_variants_ready: 2,
        awaiting_decision: 1,
        rendering: 1,
        generating: 1,
      }),
    });
    expect(projection.badges.design).toMatchObject({
      tone: "danger",
      status: "failed",
      count: 1,
    });
    expect(projection.badges.design?.signals.map((signal) => signal.kind)).toEqual([
      "design_failed",
      "design_variants_ready",
      "design_awaiting_decision",
      "design_generating",
    ]);
    expect(projection.badges.brief).toBeUndefined();
    expect(projection.badges.ops).toBeUndefined();
  });

  it("derives design active dots, ready counts and ignores mismatched projects", () => {
    const rendering = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID,
      designActivity: makeActivity(RUNTIME_PROJECT_ID, { rendering: 2 }),
    });
    expect(rendering.badges.design).toMatchObject({
      tone: "info",
      status: "rendering",
      count: 2,
      dot: true,
    });

    const ready = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID,
      designActivity: makeActivity(RUNTIME_PROJECT_ID, { new_variants_ready: 3 }),
    });
    expect(ready.badges.design).toMatchObject({
      tone: "brand",
      status: "ready",
      count: 3,
      dot: false,
    });

    const mismatched = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID_2,
      designActivity: makeActivity(RUNTIME_PROJECT_ID, { failed: 4 }),
    });
    expect(mismatched.badges.design).toBeUndefined();
  });

  it("filters capture drafts to the active project and queued/failed states", () => {
    const drafts: DesktopCaptureDraft[] = [
      failedCaptureDraft({ draft_id: "d1", project_id: RUNTIME_PROJECT_ID }),
      failedCaptureDraft({
        draft_id: "d2",
        project_id: RUNTIME_PROJECT_ID,
        upload_state: "queued",
      }),
      failedCaptureDraft({
        draft_id: "d3",
        project_id: RUNTIME_PROJECT_ID,
        upload_state: "local",
      }),
      failedCaptureDraft({
        draft_id: "d4",
        project_id: RUNTIME_PROJECT_ID,
        upload_state: "uploaded",
      }),
      failedCaptureDraft({ draft_id: "d5", project_id: RUNTIME_PROJECT_ID_2 }),
      failedCaptureDraft({ draft_id: "d6", project_id: null }),
    ];
    const first = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID,
      captureDrafts: drafts,
    });
    expect(first.badges.capture).toMatchObject({
      tone: "danger",
      status: "failed",
      count: 1,
    });
    expect(first.badges.capture?.signals.map((signal) => signal.kind)).toEqual([
      "capture_failed",
      "capture_queued",
    ]);

    const second = deriveActivityBadges({
      projectId: RUNTIME_PROJECT_ID_2,
      captureDrafts: drafts,
    });
    expect(second.badges.capture).toMatchObject({
      tone: "danger",
      status: "failed",
      count: 1,
    });
    expect(second.badges.capture?.signals.map((signal) => signal.kind)).toEqual([
      "capture_failed",
    ]);

    const other = deriveActivityBadges({
      projectId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9fff",
      captureDrafts: drafts,
    });
    expect(other.badges.capture).toBeUndefined();
  });

  it("normalizes the design activity wire projection without inventing counts", () => {
    const normalized = normalizeDesignActivity(
      {
        project_id: RUNTIME_PROJECT_ID,
        generated_at: "2026-12-16T10:00:00.000Z",
        counts: {
          total: 2,
          generating: "bad",
          rendering: 1,
          awaiting_decision: 1,
          failed: -3,
          new_variants_ready: 4,
        },
        studies: [
          {
            study_id: "s1",
            title: "Checkout",
            status: "awaiting_decision",
            state: "variants_ready",
            revision: 2,
            updated_at: "2026-12-16T10:00:00.000Z",
            retryable: false,
            generating: false,
            rendering: false,
            awaiting_decision: true,
            failed: false,
            variant_count: 2,
            new_variants_ready: 2,
            pending_variants: 0,
            approved_variants: 0,
            rejected_variants: 0,
          },
        ],
      },
      RUNTIME_PROJECT_ID,
    );
    expect(normalized?.counts).toEqual({
      total: 2,
      brief_ready: 0,
      generating: 0,
      rendering: 1,
      awaiting_decision: 1,
      approved: 0,
      rejected: 0,
      failed: 0,
      new_variants_ready: 4,
    });
    expect(normalized?.studies).toHaveLength(1);
    expect(normalizeDesignActivity(null, RUNTIME_PROJECT_ID)).toBeNull();
  });

  it("notifies watchers when local capture drafts are saved or deleted", async () => {
    const memory = createMemoryDraftStorage();
    const watched = createWatchedCaptureStorage(memory);
    const listener = vi.fn();
    const unsubscribe = watched.subscribe(listener);
    const draft = failedCaptureDraft({ project_id: RUNTIME_PROJECT_ID });

    const saved = await watched.storage.save(draft, null);
    expect(listener).toHaveBeenCalledTimes(1);
    expect(await watched.storage.list()).toEqual([saved]);
    expect(saved).not.toHaveProperty("media_data_url");
    await expect(watched.storage.delete(draft.draft_id, "stale")).rejects.toMatchObject({ code: "draft_changed" });
    expect(listener).toHaveBeenCalledTimes(1);

    await watched.storage.delete(draft.draft_id, saved.revision);
    expect(listener).toHaveBeenCalledTimes(2);
    unsubscribe();
  });

  it("accepts every authoritative design lifecycle event through the stream filter", () => {
    for (const type of [
      "design.study_created",
      "design.study_updated",
      "design.brief_approved",
      "design.brief_rejected",
      "design.revision_requested",
      "design.variant_decided",
      "design.generation_requested",
      "design.generation_started",
      "design.generation_completed",
      "design.generation_failed",
      "design.generation_cancelled",
      "design.variant_ready",
      "design.decision_recorded",
      "design.round_render_started",
      "design.round_failed",
      "design.render.failed",
      "preview.rebuild.requested",
      "preview.rebuild.dispatched",
      "preview.rebuild.failed",
      "preview.rebuild.succeeded",
    ]) {
      expect(isKnownEventType(type)).toBe(true);
    }
    expect(isKnownEventType("design.future_unknown")).toBe(false);
  });

  it("invalidates the design activity cache on live design events", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const bridge = new RealtimeQueryBridge(queryClient);
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    bridge.apply({
      id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a01",
      seq: 1,
      stream_id: `project:${RUNTIME_PROJECT_ID}`,
      type: "design.generation_completed",
      version: 1,
      project_id: RUNTIME_PROJECT_ID,
      occurred_at: "2026-12-16T10:05:00.000Z",
      actor: { kind: "worker", id: "worker-1" },
      payload: {},
    });
    const keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.designActivity(RUNTIME_PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.design(RUNTIME_PROJECT_ID)));
  });
});

describe("runtime activity rail badges", () => {
  const failedDraft = failedCaptureDraft({ project_id: RUNTIME_PROJECT_ID });

  it("renders authoritative Hub, Design and Capture badges with semantic classes, labels and tooltips", async () => {
    const user = userEvent.setup();
    const server = createActivityServer({
      attention: { [RUNTIME_PROJECT_ID]: 3 },
      activity: {
        [RUNTIME_PROJECT_ID]: makeActivity(RUNTIME_PROJECT_ID, {
          new_variants_ready: 2,
          awaiting_decision: 1,
        }),
      },
    });
    await renderShell({ server, withCaptureInvoke: true, captureDraft: failedDraft });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });

    const hubBadge = await within(rail).findByRole("status", {
      name: "Hub: 3 need attention",
    });
    expect(hubBadge).toHaveTextContent("3");
    expect(hubBadge).toHaveClass("bg-warning-bg", "text-warning", "border-warning-border");
    expect(hubBadge).toHaveAttribute("data-activity-status", "attention");
    expect(hubBadge).toHaveAttribute("data-activity-count", "3");

    const designBadge = await within(rail).findByRole("status", {
      name: "Design: 2 variants ready, 1 awaiting decision",
    });
    expect(designBadge).toHaveTextContent("2");
    expect(designBadge).toHaveClass("bg-selected", "text-primary", "border-brand");
    expect(designBadge).toHaveAttribute("data-activity-status", "ready");
    expect(designBadge).toHaveAttribute("data-activity-tone", "brand");

    const captureBadge = await within(rail).findByRole("status", {
      name: "Capture: 1 failed upload",
    });
    expect(captureBadge).toHaveTextContent("1");
    expect(captureBadge).toHaveClass("bg-danger-bg", "text-danger", "border-danger-border");
    expect(captureBadge).toHaveAttribute("data-activity-status", "failed");

    for (const label of ["Brief", "Ops"]) {
      const button = within(rail).getByRole("button", { name: label });
      expect(button.querySelector('[data-slot="activity-rail-badge"]')).toBeNull();
    }
    const live = rail.querySelector('[data-slot="activity-rail-live"]') as HTMLElement;
    expect(live).toHaveAttribute("aria-live", "polite");
    expect(live).toHaveTextContent("Hub: 3 need attention");
    expect(live).toHaveTextContent("Design: 2 variants ready, 1 awaiting decision");
    expect(live).toHaveTextContent("Capture: 1 failed upload");

    await user.hover(within(rail).getByRole("button", { name: "Design" }));
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("Design");
    expect(tooltip).toHaveTextContent("2 variants ready, 1 awaiting decision");

    // Expanded rail keeps the same badge state and accessible labels.
    await user.click(screen.getByRole("button", { name: "Expand activity rail" }));
    expect(within(rail).getByRole("status", { name: "Hub: 3 need attention" })).toBeInTheDocument();
    expect(within(rail).getByText("Design")).toBeInTheDocument();
  });

  it("localizes badge labels, dots and tooltips into Czech", async () => {
    const user = userEvent.setup();
    const server = createActivityServer({
      attention: { [RUNTIME_PROJECT_ID]: 2 },
      activity: {
        [RUNTIME_PROJECT_ID]: makeActivity(RUNTIME_PROJECT_ID, { rendering: 2 }),
      },
    });
    await renderShell({
      server,
      locale: "cs",
      withCaptureInvoke: true,
      captureDraft: failedDraft,
    });
    const rail = screen.getByRole("navigation", { name: "Moduly pracovního prostoru" });

    expect(
      await within(rail).findByRole("status", { name: "Hub: 2 vyžaduje pozornost" }),
    ).toBeInTheDocument();
    const designBadge = await within(rail).findByRole("status", {
      name: "Design: 2 se vykresluje",
    });
    expect(designBadge).toHaveAttribute("data-activity-status", "rendering");
    expect(designBadge).toHaveAttribute("data-activity-tone", "info");
    const dot = designBadge.querySelector('[data-slot="activity-rail-badge-dot"]') as HTMLElement;
    expect(dot).toHaveClass("bg-info");
    expect(
      await within(rail).findByRole("status", {
        name: "Capture: 1 neúspěšné nahrání",
      }),
    ).toBeInTheDocument();
    const live = rail.querySelector('[data-slot="activity-rail-live"]') as HTMLElement;
    expect(live).toHaveTextContent("Design: 2 se vykresluje");

    await user.hover(within(rail).getByRole("button", { name: "Design" }));
    const tooltip = await screen.findByRole("tooltip");
    expect(tooltip).toHaveTextContent("2 se vykresluje");
  });

  it("updates badges live from SSE events and removes them when activity clears", async () => {
    const server = createActivityServer({
      attention: { [RUNTIME_PROJECT_ID]: 1 },
      activity: {
        [RUNTIME_PROJECT_ID]: makeActivity(RUNTIME_PROJECT_ID, {
          generating: 1,
          rendering: 1,
        }),
      },
    });
    const { fake } = await renderShell({ server });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });

    expect(
      await within(rail).findByRole("status", { name: "Hub: 1 needs attention" }),
    ).toBeInTheDocument();
    const generating = await within(rail).findByRole("status", {
      name: "Design: 1 generating",
    });
    expect(generating).toHaveAttribute("data-activity-tone", "info");
    expect(generating.querySelector('[data-slot="activity-rail-badge-dot"]')).toHaveClass("bg-info");

    await waitFor(() => expect(projectStream(fake, RUNTIME_PROJECT_ID)).toBeDefined());
    const stream = projectStream(fake, RUNTIME_PROJECT_ID)!;

    server.state.attention[RUNTIME_PROJECT_ID] = 0;
    server.state.activity[RUNTIME_PROJECT_ID] = makeActivity(RUNTIME_PROJECT_ID, {
      new_variants_ready: 2,
      awaiting_decision: 2,
    });
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data:
        eventFrame(1, "task.updated", RUNTIME_PROJECT_ID, { needs_attention: false }) +
        eventFrame(2, "design.generation_completed", RUNTIME_PROJECT_ID),
    });

    await waitFor(() => {
      expect(
        within(rail).queryByRole("status", { name: "Hub: 1 needs attention" }),
      ).not.toBeInTheDocument();
    });
    const ready = await within(rail).findByRole("status", {
      name: "Design: 2 variants ready, 2 awaiting decision",
    });
    expect(ready).toHaveAttribute("data-activity-status", "ready");
    expect(ready).toHaveClass("bg-selected", "text-primary");

    server.state.activity[RUNTIME_PROJECT_ID] = makeActivity(RUNTIME_PROJECT_ID, { failed: 1 });
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: eventFrame(3, "design.render.failed", RUNTIME_PROJECT_ID),
    });
    const failed = await within(rail).findByRole("status", { name: "Design: 1 failed" });
    expect(failed).toHaveClass("bg-danger-bg", "text-danger");

    server.state.activity[RUNTIME_PROJECT_ID] = makeActivity(RUNTIME_PROJECT_ID);
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: eventFrame(4, "design.decision_recorded", RUNTIME_PROJECT_ID),
    });
    await waitFor(() => {
      expect(rail.querySelectorAll('[data-slot="activity-rail-badge"]')).toHaveLength(0);
    });
  });

  it("reconciles badges from authoritative snapshots after a stream reset", async () => {
    const server = createActivityServer({
      attention: { [RUNTIME_PROJECT_ID]: 2 },
      activity: {
        [RUNTIME_PROJECT_ID]: makeActivity(RUNTIME_PROJECT_ID, { new_variants_ready: 1 }),
      },
    });
    const { fake } = await renderShell({ server });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });

    expect(
      await within(rail).findByRole("status", { name: "Hub: 2 need attention" }),
    ).toBeInTheDocument();
    expect(
      await within(rail).findByRole("status", { name: "Design: 1 variant ready" }),
    ).toBeInTheDocument();

    await waitFor(() => expect(projectStream(fake, RUNTIME_PROJECT_ID)).toBeDefined());
    const stream = projectStream(fake, RUNTIME_PROJECT_ID)!;
    server.state.attention[RUNTIME_PROJECT_ID] = 0;
    server.state.activity[RUNTIME_PROJECT_ID] = makeActivity(RUNTIME_PROJECT_ID, { failed: 2 });
    fake.emitSse(stream.stream_id, {
      kind: "chunk",
      data: eventFrame(1, "stream.reset", RUNTIME_PROJECT_ID, {
        reason: "stream_reset",
        snapshot_required: true,
      }),
    });

    await waitFor(() => {
      expect(
        within(rail).queryByRole("status", { name: "Hub: 2 need attention" }),
      ).not.toBeInTheDocument();
    });
    const failed = await within(rail).findByRole("status", { name: "Design: 2 failed" });
    expect(failed).toHaveClass("bg-danger-bg", "text-danger");
    expect(failed).toHaveAttribute("data-activity-count", "2");
  });

  it("resets badges on project switch without leaking stale cross-project counts", async () => {
    let releaseSecond!: () => void;
    const secondGate = new Promise<void>((resolve) => {
      releaseSecond = resolve;
    });
    const server = createActivityServer({
      attention: {
        [RUNTIME_PROJECT_ID]: 2,
        [RUNTIME_PROJECT_ID_2]: 0,
      },
      activity: {
        [RUNTIME_PROJECT_ID]: makeActivity(RUNTIME_PROJECT_ID, {
          new_variants_ready: 3,
          awaiting_decision: 1,
        }),
        [RUNTIME_PROJECT_ID_2]: makeActivity(RUNTIME_PROJECT_ID_2, { failed: 1 }),
      },
      gates: { [RUNTIME_PROJECT_ID_2]: secondGate },
    });
    const user = userEvent.setup();
    await renderShell({ server, withCaptureInvoke: true, captureDraft: failedDraft });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(
      await within(rail).findByRole("status", { name: "Hub: 2 need attention" }),
    ).toBeInTheDocument();
    expect(
      await within(rail).findByRole("status", {
        name: "Design: 3 variants ready, 1 awaiting decision",
      }),
    ).toBeInTheDocument();
    expect(
      await within(rail).findByRole("status", { name: "Capture: 1 failed upload" }),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Switch project (current: Checkout Revamp)" }),
    );
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    await screen.findByRole("button", { name: "Switch project (current: Billing Portal)" });

    // Old project's counts clear immediately (including while the new projection is pending).
    await waitFor(() => {
      expect(rail.querySelectorAll('[data-slot="activity-rail-badge"]')).toHaveLength(0);
    });

    releaseSecond();
    const nextDesign = await within(rail).findByRole("status", {
      name: "Design: 1 failed",
    });
    expect(nextDesign).toHaveClass("bg-danger-bg", "text-danger");
    expect(
      within(rail).queryByRole("status", { name: /variant.* ready/ }),
    ).not.toBeInTheDocument();
    // The Capture draft belongs to the first project, so it must not leak into Billing Portal.
    expect(
      within(rail).queryByRole("status", { name: /failed upload/ }),
    ).not.toBeInTheDocument();
  });
});

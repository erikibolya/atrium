import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  StudioModule,
  StudioApiError,
  type StudioRealtimeEvent,
} from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_ROUND1_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeGenerationJob,
  makeJob,
  makeRound,
  makeSecondVariant,
  makeStudy,
  makeVariant,
  type FakeStudioApi,
} from "./p6_04_fakes";

function eventBridge() {
  const listeners = new Set<(event: StudioRealtimeEvent) => void>();
  const subscribeEvents = (listener: (event: StudioRealtimeEvent) => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };
  const emit = (event: StudioRealtimeEvent) => {
    for (const listener of [...listeners]) listener(event);
  };
  return { subscribeEvents, emit };
}

function thirdVariant() {
  return makeSecondVariant({
    id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f23",
    variant_key: "compact",
    name: "Concept C — Compact",
    theme: "compact",
    position: 2,
    metadata: {
      source_ref: "dev",
      source_commit: "abcdef1234567890abcdef1234567890abcdef12",
      isolated_ref: "refs/heads/atrium/design/study/job",
      isolated_commit: "1234567890abcdef1234567890abcdef12345678",
      generation_job_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f32",
    },
  });
}

function renderLive(api: FakeStudioApi, emitBridge: ReturnType<typeof eventBridge>) {
  return render(
    <StudioModule
      api={api}
      locale="en"
      initialStudyId={STUDIO_STUDY_ID}
      runtime={{
        session: api.state.session,
        projects: api.state.projects,
        subscribeEvents: emitBridge.subscribeEvents,
      }}
    />,
  );
}

describe("Studio automatic generation, live updates and human-approved handoff", () => {
  it.each(["requestGeneration", "retryGeneration"] as const)(
    "keeps one key across a lost %s reply and recovers the queued job", async (method) => {
      const user = userEvent.setup();
      const job = makeGenerationJob({ state: "failed", retryable: true, failure_code: "timeout" });
      const api = createFakeStudioApi({
        study: makeStudy({ state: "generation_failed", status: "failed", generation_state: "failed",
          generation_job_id: job.id, generation_retryable: true, generation_failure_code: "timeout" }),
        generationJobs: [job], variants: [], rounds: [makeRound({ state: "failed" })],
      });
      const saved = api[method].bind(api);
      const keys: (string | undefined)[] = [];
      let accepted: Awaited<ReturnType<typeof saved>> | undefined;
      const execute = async (...args: Parameters<typeof saved>) => {
        keys.push(args[4]);
        if (accepted && args[4] && keys[0] === args[4]) return { ...accepted, replayed: true };
        accepted = await (saved as typeof api.requestGeneration)(...args as Parameters<typeof api.requestGeneration>);
        throw new TypeError("fetch interrupted");
      };
      api[method] = execute;
      renderLive(api, eventBridge());
      const action = method === "retryGeneration" ? "Retry generation" : "Generate again";
      await user.click(await screen.findByRole("button", { name: action }));
      expect(keys).toHaveLength(1);
      expect(keys[0]).toBeTruthy();
      await user.click(screen.getByRole("button", { name: action }));
      await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
      expect(keys).toEqual([keys[0], keys[0]]);
      expect(api.state.studies[STUDIO_STUDY_ID]?.revision).toBe(6);
      expect(api.state.generationJobs[STUDIO_STUDY_ID]?.filter(j => j.state === "queued")).toHaveLength(1);
      expect(document.querySelector("[data-studio-notice='studio.generation.replayed']")).toBeVisible();
    },
  );
  it("keeps a completed generation when its older queued response arrives during an outage", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({ study: makeStudy({ state: "brief_approved", status: "brief_ready" }),
      rounds: [makeRound({ state: "brief_ready" })], variants: [] });
    const bridge = eventBridge();
    const submit = api.requestGeneration.bind(api);
    let release!: () => void;
    api.requestGeneration = async (...args) => {
      const response = await submit(...args);
      await new Promise<void>(resolve => { release = resolve; });
      return response;
    };
    renderLive(api, bridge);
    await user.click(await screen.findByRole("button", { name: "Generate variants" }));
    Object.assign(api.state.studies[STUDIO_STUDY_ID]!, { state: "variants_ready", revision: 7,
      generation_state: "succeeded", status: "awaiting_decision" });
    api.state.generationJobs[STUDIO_STUDY_ID]![0]!.state = "succeeded";
    api.state.variants[STUDIO_STUDY_ID] = [makeVariant()];
    await act(async () => bridge.emit({ type: "design.generation_completed", project_id: STUDIO_PROJECT_ID,
      payload: { study_id: STUDIO_STUDY_ID } }));
    expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible();
    api.failNext.getStudy = new TypeError("network disconnected");
    await act(async () => release());
    expect(document.querySelector("[data-study-state=variants_ready]")).toBeVisible();
    expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible();
    expect(document.querySelector("[data-studio-notice='studio.generation.requested']")).toBeNull();
    expect(document.querySelector("[data-variant-id]")).toBeVisible();
  });
  it("does not start a new round while a preview rebuild owns this study", async () => {
    const api = createFakeStudioApi({ study: makeStudy({ generation_state: "succeeded" }),
      generationJobs: [makeGenerationJob({ state: "succeeded" })], jobs: [makeJob({ state: "running" })] });
    renderLive(api, eventBridge());
    await waitFor(() => expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible());
    expect(screen.queryByRole("button", { name: "Generate again" })).toBeNull();
    api.state.jobs[STUDIO_STUDY_ID]![0]!.state = "succeeded";
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await user.click(await screen.findByRole("button", { name: "Generate again" }));
    await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
    expect(api.state.rounds[STUDIO_STUDY_ID]).toHaveLength(2);
  });
  it("runs just the reviewed preview after confirmation and preserves the queued study across reopen", async () => {
    const user = userEvent.setup();
    const job = makeGenerationJob({ state: "queued", metadata: {
      availability: { generation: "loop_paused", loop_revision: 23 },
    } });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", generation_state: "queued", generation_job_id: job.id }),
      generationJobs: [job], variants: [],
    });
    api.state.session.available_projects[0]!.role = "manager";
    const props = { api, locale: "cs" as const, initialStudyId: STUDIO_STUDY_ID,
      runtime: { session: api.state.session, projects: api.state.projects } };
    const mount = render(<StudioModule {...props} />);
    const run = await screen.findByRole("button", { name: "Spustit jen tento návrh" });
    await user.click(run);
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByText(/Ostatní úkoly/)).toBeVisible();
    expect(dialog.getByText(/15 minut/)).toBeVisible();
    await user.click(dialog.getByRole("button", { name: "Zrušit" }));
    expect(api.calls.some(c => c.method === "runOnlyGeneration")).toBe(false);
    await user.click(run);
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Spustit návrh" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.calls.filter(c => c.method === "runOnlyGeneration").map(c => c.args)).toEqual([
      [STUDIO_PROJECT_ID, job.id, 5, 23],
    ]);
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(1);
    mount.unmount();
    render(<StudioModule {...props} />);
    expect(await screen.findByText(/Spustí se jen tento návrh/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Spustit jen tento návrh" })).toBeNull();
  });

  it.each(["member", "pat", "stale", "old-server", "restricted"])("keeps isolated preview authority scoped: %s", async (mode) => {
    const user = userEvent.setup();
    const job = makeGenerationJob({ state: "queued", metadata: { availability: {
      generation: mode === "restricted" ? "task_only" : "loop_paused",
      ...(mode === "old-server" ? {} : { loop_revision: 23 }),
    } } });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", generation_state: "queued", generation_job_id: job.id }),
      generationJobs: [job], variants: [],
    });
    if (mode !== "member") api.state.session.available_projects[0]!.role = "manager";
    if (mode === "pat") Object.assign(api.state.session.principal, {
      project_ids: [STUDIO_PROJECT_ID],
      kind: "pat", scopes: ["design:*", "project:*", "task:*", "capture:*", "artifact:*"],
    });
    const bridge = eventBridge();
    renderLive(api, bridge);
    await screen.findByRole("progressbar");
    const name = "Run this preview only";
    if (mode === "stale") {
      await user.click(await screen.findByRole("button", { name }));
      const dialog = within(await screen.findByRole("dialog"));
      job.metadata = { availability: { generation: "loop_paused", loop_revision: 25 } };
      await act(async () => bridge.emit({ type: "design.generation_requested", project_id: STUDIO_PROJECT_ID,
        payload: { study_id: STUDIO_STUDY_ID, job_id: job.id } }));
      await waitFor(() => expect(dialog.getByRole("button", { name: "Run preview" })).toBeDisabled());
    } else {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    expect(api.calls.some(c => c.method === "runOnlyGeneration")).toBe(false);
  });

  it.each([
    ["draft", "en", "Generate variants", "Candidate variants"],
    ["brief_approved", "cs", "Vygenerovat varianty", "Kandidátní varianty"],
  ] as const)("starts the first generation from an existing %s study", async (state, locale, label, count) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state, status: state === "draft" ? "draft" : "brief_ready", revision: 1 }),
      generationJobs: [], variants: [], rounds: [makeRound({ state: "draft" })],
    });
    const props = { api, locale, initialStudyId: STUDIO_STUDY_ID,
      runtime: { session: api.state.session, projects: api.state.projects } };
    const mounted = render(<StudioModule {...props} />);
    const button = await screen.findByRole("button", { name: label });
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.queryByRole("button", { name: "Request render" })).toBeNull();
    await user.selectOptions(screen.getByLabelText(count), "2");
    await user.click(button);
    await waitFor(() => expect(document.querySelector('[data-generation-state="queued"]')).toBeVisible());
    expect(api.state.studies[STUDIO_STUDY_ID]).toMatchObject({ state: "generating", revision: 2 });
    const jobs = api.state.generationJobs[STUDIO_STUDY_ID];
    expect(jobs).toHaveLength(1);
    expect(jobs?.[0]?.variants).toHaveLength(2);
    expect(api.calls.filter(c => c.method === "requestGeneration").map(c => c.args)).toEqual([
      [STUDIO_PROJECT_ID, STUDIO_STUDY_ID, { variant_count: 2 }, 1],
    ]);
    mounted.unmount();
    render(<StudioModule {...props} />);
    await waitFor(() => expect(document.querySelector('[data-generation-state="queued"]')).toBeVisible());
    expect(screen.queryByRole("button", { name: label })).toBeNull();
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(1);
  });

  it.each(["empty", "read-only"])("does not offer generation for a %s draft", async (condition) => {
    const api = createFakeStudioApi({
      study: makeStudy({ state: "draft", status: "draft", brief: condition === "empty" ? "  " : "A checkout" }),
      generationJobs: [], variants: [],
    });
    if (condition === "read-only") api.state.session.principal.read_only = true;
    renderLive(api, eventBridge());
    await waitFor(() => expect(document.querySelector("[data-variant-stage=empty]")).toBeVisible());
    expect(screen.queryByRole("button", { name: "Generate variants" })).toBeNull();
    expect(api.calls.some(c => c.method === "requestGeneration")).toBe(false);
  });

  it("recovers a temporary server error when opening a newly generated study", async () => {
    const api = createFakeStudioApi();
    const read = vi.fn(api.listVariants.bind(api));
    api.listVariants = read;
    api.failNext.listVariants = new StudioApiError(503, { code: "dependency_unavailable" });
    renderLive(api, eventBridge());
    await waitFor(() => expect(document.querySelector("[data-variant-id]")).toBeVisible());
    expect(read).toHaveBeenCalledTimes(2);
    expect(document.body).toHaveTextContent("Checkout redesign");
  });

  it.each([403, 404, 503])("limits retries and keeps a failed initial read closed on %i", async (status) => {
    const api = createFakeStudioApi();
    const read = vi.fn(api.listVariants.bind(api)).mockRejectedValue(new StudioApiError(status, null));
    api.listVariants = read;
    renderLive(api, eventBridge());
    expect(await screen.findByRole("button", { name: "Retry" })).toBeVisible();
    expect(read).toHaveBeenCalledTimes(status === 503 ? 2 : 1);
    expect(document.querySelector("[data-variant-id]")).toBeNull();
    expect(document.body).not.toHaveTextContent("Checkout redesign");
  });

  it("rereads variants when a successful generation commits between concurrent detail requests", async () => {
    const job = makeGenerationJob({ state: "succeeded" });
    const api = createFakeStudioApi({
      study: makeStudy({ generation_state: "succeeded", generation_job_id: job.id }),
      generationJobs: [job], variants: [makeVariant()],
    });
    const read = vi.fn(api.listVariants.bind(api)).mockResolvedValueOnce([]);
    api.listVariants = read;
    renderLive(api, eventBridge());
    await waitFor(() => expect(document.querySelector("[data-variant-id]")).toBeVisible());
    expect(read).toHaveBeenCalledTimes(2);
    expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible();
  });

  it.each([403, 404])("drops all study data and revokes the Blob after a silent %i", async (status) => {
    const api = createFakeStudioApi({ study: makeStudy({ title: "Restricted project draft" }) });
    const bridge = eventBridge();
    const revoke = vi.fn();
    vi.stubGlobal("URL", class extends URL {
      static override createObjectURL = () => "blob:restricted";
      static override revokeObjectURL = revoke;
    });
    api.loadPreview = async () => new Blob(["private"], { type: "text/html" });
    const refresh = () => bridge.emit({ type: "design.study_updated", project_id: STUDIO_PROJECT_ID,
      payload: { study_id: STUDIO_STUDY_ID } });
    try {
      renderLive(api, bridge);
      await waitFor(() => expect(document.querySelector("iframe")).toHaveAttribute("src", "blob:restricted"));
      expect(document.body).toHaveTextContent("Restricted project draft");
      api.failNext.getStudy = new StudioApiError(503, { code: "unavailable", message: "offline" });
      await act(async () => refresh());
      expect(screen.getByText(/Study data may be out of date/)).toBeVisible();
      expect(document.querySelector("iframe")).toHaveAttribute("src", "blob:restricted");
      revoke.mockClear();
      // A failure on another route must not hide a later denial from getStudy.
      api.failNext.listGenerationJobs = new StudioApiError(503, { code: "unavailable", message: "offline" });
      const read = api.getStudy.bind(api);
      api.getStudy = async (...args) => { await Promise.resolve(); return read(...args); };
      api.failNext.getStudy = new StudioApiError(status, { code: status === 403 ? "forbidden" : "not_found", message: "hidden" });
      await act(async () => refresh());
      expect(document.querySelector("iframe")).toBeNull();
      expect(revoke).toHaveBeenCalledWith("blob:restricted");
      expect(document.body).not.toHaveTextContent("Restricted project draft");
      expect(document.querySelector("[data-variant-id]")).toBeNull();
      expect(screen.queryByText(/Study data may be out of date/)).toBeNull();
    } finally { vi.unstubAllGlobals(); }
  });

  it("finishes a 20s poll at 15s cadence, then stops on variants", async () => {
    const job = makeGenerationJob({ state: "queued" });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", generation_state: "queued", generation_job_id: job.id }),
      generationJobs: [job], variants: [],
    });
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "clearTimeout"] });
    try {
      await act(async () => { renderLive(api, eventBridge()); });
      expect(document.querySelector("[data-generation-state=queued]")).toBeVisible();
      const read = api.getStudy.bind(api);
      const slow = vi.fn(async (...args: Parameters<typeof read>) => {
        await new Promise((resolve) => setTimeout(resolve, 20_000));
        return read(...args);
      });
      api.getStudy = slow;
      api.state.generationJobs[STUDIO_STUDY_ID]![0]!.state = "succeeded";
      Object.assign(api.state.studies[STUDIO_STUDY_ID]!, { generation_state: "succeeded", state: "variants_ready" });
      api.state.variants[STUDIO_STUDY_ID] = [makeVariant()];
      await act(async () => vi.advanceTimersByTimeAsync(35_000));
      expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible();
      expect(document.querySelector("[data-variant-id]")).toBeVisible();
      await act(async () => vi.advanceTimersByTimeAsync(60_000));
      expect(slow).toHaveBeenCalledTimes(1);
    } finally { vi.useRealTimers(); }
  });

  it("coalesces invalidations during refresh and isolates late results after changing study", async () => {
    const api = createFakeStudioApi();
    const bridge = eventBridge();
    const mounted = renderLive(api, bridge);
    await waitFor(() => expect(document.querySelector("[data-study-refresh]")).toBeVisible());
    const read = api.getStudy.bind(api);
    let release!: () => void;
    const delayed = async (...args: Parameters<typeof read>) => {
      const result = await read(...args);
      await new Promise<void>((resolve) => { release = resolve; });
      return result;
    };
    const calls = vi.fn(read).mockImplementationOnce(delayed);
    api.getStudy = calls;
    const emit = () => bridge.emit({ type: "design.study_updated", project_id: STUDIO_PROJECT_ID,
      payload: { study_id: STUDIO_STUDY_ID } });
    await act(async () => { emit(); emit(); emit(); });
    expect(calls).toHaveBeenCalledTimes(1);
    api.state.studies[STUDIO_STUDY_ID]!.title = "Latest snapshot";
    await act(async () => release());
    expect(calls).toHaveBeenCalledTimes(2);
    expect(document.body).toHaveTextContent("Latest snapshot");
    calls.mockImplementationOnce(delayed);
    await act(async () => { emit(); emit(); });
    const other = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9eee";
    api.state.studies[other] = makeStudy({ id: other, title: "Other study" });
    mounted.rerender(<StudioModule api={api} initialStudyId={other}
      runtime={{ session: api.state.session, projects: api.state.projects, subscribeEvents: bridge.subscribeEvents }} />);
    await waitFor(() => expect(document.body).toHaveTextContent("Other study"));
    await act(async () => release());
    expect(document.body).not.toHaveTextContent("Latest snapshot");
    expect(calls).toHaveBeenCalledTimes(4);
  });
  it("recovers a missed completion event while generation is active", async () => {
    const job = makeGenerationJob({ state: "queued" });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", generation_state: "queued", generation_job_id: job.id }),
      generationJobs: [job],
    });
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    try {
      const mounted = renderLive(api, eventBridge());
      await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
      api.state.generationJobs[STUDIO_STUDY_ID]![0]!.state = "succeeded";
      Object.assign(api.state.studies[STUDIO_STUDY_ID]!, { generation_state: "succeeded", state: "variants_ready" });
      await act(async () => vi.advanceTimersByTimeAsync(15_000));
      expect(document.querySelector("[data-generation-state=succeeded]")).toBeVisible();
      mounted.unmount();
    } finally {
      vi.useRealTimers();
    }
  });
  it("reports failed background refresh and clears the warning after a manual refresh", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const bridge = eventBridge();
    renderLive(api, bridge);
    await waitFor(() => expect(document.querySelector("[data-study-refresh]")).toBeVisible());
    api.failNext.listGenerationJobs = new Error("offline");
    bridge.emit({
      type: "design.generation_completed",
      project_id: STUDIO_PROJECT_ID,
      resource: { kind: "design_study", id: STUDIO_STUDY_ID },
      payload: { study_id: STUDIO_STUDY_ID },
    });
    expect(await screen.findByText(/Study data may be out of date/)).toBeVisible();
    await user.click(document.querySelector("[data-study-refresh]")!);
    await waitFor(() => expect(document.querySelector("[data-study-detail=loaded]")).toBeVisible());
    expect(screen.queryByText(/Study data may be out of date/)).toBeNull();
  });

  it.each([
    ["loop_paused", "en", "The project loop is paused"],
    ["task_only", "cs", "Projekt teď zpracovává jen vybraný úkol"],
    ["outside_schedule", "en", "The project is outside its scheduled hours"],
    ["outside_schedule", "cs", "Projekt je mimo naplánovaný čas"],
    ["project_inactive", "cs", "Projekt je neaktivní"],
    ["budget_wait", "en", "The project or daily budget cannot cover this preview"],
    ["budget_wait", "cs", "Rozpočet projektu nebo denní limit na tento náhled nestačí"],
    ["task_budget_exhausted", "en", "The linked task’s budget cannot cover this preview"],
    ["task_budget_exhausted", "cs", "Rozpočet propojeného úkolu na tento náhled nestačí"],
    ["designer_model_unavailable", "en", "No connected worker offers the selected Designer model"],
    ["designer_model_unavailable", "cs", "Vybraný model pro návrhy není dostupný"],
  ] as const)("shows why generation is waiting on %s and leaves the queue alone", async (generation, locale, text) => {
    const job = makeGenerationJob({ state: "queued", metadata: { availability: { generation } } });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", generation_state: "queued", generation_job_id: job.id }),
      generationJobs: [job], variants: [],
    });
    render(<StudioModule api={api} locale={locale} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toHaveTextContent(text));
    expect(screen.queryByText(/Waiting for supervisor dispatch|Čeká na předání úlohy/)).toBeNull();
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(1);
    expect(api.calls.some(c => c.method === "requestGeneration")).toBe(false);
  });

  it("shows auto-approved generating state, updates live to 2-3 variants with previews and source refs", async () => {
    const user = userEvent.setup();
    const job = makeGenerationJob({
      state: "queued",
      metadata: { availability: { generation: "opencode_offline", static_html_renderer: false } },
      source_ref: "dev",
      source_commit: "abcdef1234567890abcdef1234567890abcdef12",
      isolated_ref: undefined,
      isolated_commit: undefined,
    });
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "generating",
        status: "brief_ready",
        generation_job_id: job.id,
        generation_state: "queued",
        generation_failure_class: undefined,
        generation_failure_code: undefined,
        generation_failure_message: undefined,
        generation_retryable: false,
        selected_variant_id: undefined,
      }),
      rounds: [makeRound({ state: "render_requested", source_ref: "dev" })],
      variants: [],
      generationJobs: [job],
    });
    const bridge = eventBridge();
    renderLive(api, bridge);

    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(screen.queryByText(/A human approves the study brief here/)).toBeNull();
    expect(screen.getByText(/Project Brief approval is separate/)).toBeVisible();
    // Auto-approved brief: no manual Approve brief step; generating progress is announced.
    expect(screen.queryByRole("button", { name: "Approve brief" })).toBeNull();
    expect(document.querySelector('[data-brief-auto-approved="true"]')).not.toBeNull();
    expect(document.querySelector('[data-brief-approved="true"]')?.textContent).toContain(
      "Auto-approved for generation",
    );
    const panel = document.querySelector("[data-generation-panel]") as HTMLElement;
    expect(panel).toHaveTextContent("OpenCode offline");
    expect(panel).toHaveTextContent("design.render");
    expect(panel).toHaveTextContent("Waiting for supervisor dispatch");
    expect(panel.getAttribute("data-generation-state")).toBe("queued");
    expect(panel.textContent).toContain("3 candidate variants");
    expect(
      panel.querySelector('[role="progressbar"]')?.getAttribute("aria-valuetext"),
    ).toBe("Waiting to start");
    expect(
      panel.querySelector('[role="status"]')?.textContent,
    ).toContain("Waiting to start");
    expect(document.querySelector('[data-variant-generating="true"]')).not.toBeNull();

    // Simulate the shell SSE/reconciliation event after generation completed with 3 variants.
    const completedJob = makeGenerationJob({
      ...job,
      state: "succeeded",
      isolated_ref: "refs/heads/atrium/design/study/job",
      isolated_commit: "1234567890abcdef1234567890abcdef12345678",
      updated_at: "2026-12-15T12:30:00.000Z",
      finished_at: "2026-12-15T12:30:00.000Z",
    });
    const variants = [
      makeVariant({
        state: "ready",
        status: "ready",
        metadata: {
          source_ref: "dev",
          source_commit: "abcdef1234567890abcdef1234567890abcdef12",
          isolated_ref: "refs/heads/atrium/design/study/job",
          isolated_commit: "1234567890abcdef1234567890abcdef12345678",
          generation_job_id: completedJob.id,
        },
      }),
      makeSecondVariant({
        state: "ready",
        status: "ready",
        metadata: {
          source_ref: "dev",
          source_commit: "abcdef1234567890abcdef1234567890abcdef12",
          generation_job_id: completedJob.id,
        },
      }),
      thirdVariant(),
    ];
    const study = api.state.studies[STUDIO_STUDY_ID]!;
    study.state = "variants_ready";
    study.status = "awaiting_decision";
    study.generation_state = "succeeded";
    study.generation_job_id = completedJob.id;
    study.revision += 1;
    api.state.generationJobs[STUDIO_STUDY_ID] = [completedJob];
    api.state.rounds[STUDIO_STUDY_ID] = [makeRound({ state: "ready", source_ref: "dev" })];
    api.state.variants[STUDIO_STUDY_ID] = variants;

    bridge.emit({
      type: "design.generation_completed",
      project_id: STUDIO_PROJECT_ID,
      resource: { kind: "design_generation_job", id: completedJob.id },
      payload: {
        study_id: STUDIO_STUDY_ID,
        job_id: completedJob.id,
        round_id: STUDIO_ROUND1_ID,
        state: "succeeded",
        variant_count: 3,
      },
    });

    await waitFor(() =>
      expect(document.querySelector('[data-generation-panel]')).toHaveAttribute(
        "data-generation-state",
        "succeeded",
      ),
    );
    await waitFor(() =>
      expect(document.querySelectorAll('[data-variant-strip] [role="option"]')).toHaveLength(3),
    );
    const updatedPanel = document.querySelector("[data-generation-panel]") as HTMLElement;
    expect(updatedPanel.textContent).toContain("3 generated variants ready");
    expect(updatedPanel.textContent).toContain("Source ref");
    expect(updatedPanel.textContent).toContain("dev");
    expect(updatedPanel.textContent).toContain("Isolated ref");
    expect(updatedPanel.textContent).toContain("refs/heads/atrium/design/study/job");
    expect(
      updatedPanel.querySelector('[role="progressbar"]')?.getAttribute("aria-valuetext"),
    ).toBe("Generated variants ready for human review");
    expect(updatedPanel.textContent).toContain(
      "Review 2–3 generated variants below; only a human can approve one and hand it off.",
    );

    // Selected variant renders preview metadata incl. source ref/commit and isolated provenance.
    const metadata = document.querySelector("[data-variant-metadata]") as HTMLElement;
    expect(metadata.querySelector('[data-meta="source-ref"]')?.textContent).toContain("dev");
    expect(metadata.querySelector('[data-meta="source-commit"]')?.textContent).toContain(
      "abcdef123456",
    );
    expect(metadata.querySelector('[data-meta="isolated-ref"]')?.textContent).toContain(
      "refs/heads/atrium/design/study/job",
    );
    expect(document.querySelector("[data-variant-metadata]")).toBeInTheDocument();

    // Grid shows all 3 generated variants with sandboxed previews and per-card source refs.
    await user.click(screen.getByRole("button", { name: "Compare grid" }));
    expect(document.querySelectorAll("[data-compare-card]")).toHaveLength(3);
    expect(document.querySelectorAll("[data-compare-grid] iframe")).toHaveLength(3);
    const cards = Array.from(document.querySelectorAll("[data-compare-card]"));
    for (const card of cards) {
      expect(card.getAttribute("data-card-source-ref")).toBe("dev");
    }
    expect(
      within(document.querySelector(`[data-compare-card="${STUDIO_VARIANT_A_ID}"]`) as HTMLElement)
        .getByRole("button", { name: "Select variant Desktop 1440" }),
    ).toBeInTheDocument();
    expect(
      within(document.querySelector(`[data-compare-card="${STUDIO_VARIANT_B_ID}"]`) as HTMLElement)
        .getByRole("button", { name: "Select variant Tablet 768" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Decision" }));
    expect(
      screen.getByText(
        "Human selection and approval are required before implementation handoff.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve variant" })).toBeEnabled();
  });

  it("renders retryable generation failures and retries through the generation API", async () => {
    const user = userEvent.setup();
    const failedJob = makeGenerationJob({
      state: "failed",
      attempt: 1,
      infrastructure_attempts: 1,
      retryable: true,
      failure_class: "infrastructure",
      failure_code: "timeout",
      failure_message: "Generation timed out after 120s",
    });
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "generation_failed",
        status: "failed",
        generation_job_id: failedJob.id,
        generation_state: "failed",
        generation_failure_class: "infrastructure",
        generation_failure_code: "timeout",
        generation_failure_message: "Generation timed out after 120s",
        generation_retryable: true,
        selected_variant_id: undefined,
      }),
      rounds: [makeRound({ state: "failed" })],
      variants: [],
      generationJobs: [failedJob],
    });
    const bridge = eventBridge();
    const mounted = renderLive(api, bridge);

    await waitFor(() =>
      expect(document.querySelector('[data-generation-panel]')).toHaveAttribute(
        "data-generation-state",
        "failed",
      ),
    );
    const panel = document.querySelector("[data-generation-panel]") as HTMLElement;
    expect(panel.getAttribute("role")).toBe("region");
    const failure = panel.querySelector('[data-generation-failure="true"]') as HTMLElement;
    expect(failure).toHaveAttribute("role", "alert");
    expect(failure.textContent).toContain("Generation failure");
    expect(failure.textContent).toContain("infrastructure");
    expect(failure.textContent).toContain("timeout");
    expect(failure.textContent).toContain("Generation timed out after 120s");
    expect(failure.textContent).toContain(
      "Infrastructure failure — retry does not consume task attempts.",
    );
    expect(failure.textContent).not.toContain("automerge");
    expect(document.querySelector('[data-variant-stage="empty"] button')).toBeNull();
    api.failNext.listGenerationJobs = new Error("offline after retry");
    await user.click(within(failure).getByRole("button", { name: "Retry generation" }));
    expect(await screen.findByText(/Study data may be out of date/)).toBeVisible();

    await waitFor(() =>
      expect(api.state.generationJobs[STUDIO_STUDY_ID]?.[0]?.state).toBe("queued"),
    );
    expect(api.calls.some((call) => call.method === "retryGeneration")).toBe(true);
    await waitFor(() =>
      expect(document.querySelector('[data-generation-panel]')).toHaveAttribute(
        "data-generation-state",
        "queued",
      ),
    );
    expect(
      document.querySelector('[data-studio-notice="studio.generation.retried"]')?.textContent,
    ).toBe("Generation retried");
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("generating");
    mounted.unmount();
    renderLive(api, bridge);
    await waitFor(() => expect(document.querySelector("[data-generation-panel]"))
      .toHaveAttribute("data-generation-state", "queued"));
    expect(api.calls.filter((call) => call.method === "retryGeneration")).toHaveLength(1);
    expect(api.state.generationJobs[STUDIO_STUDY_ID]?.[0]?.id).toBe(failedJob.id);
  });

  it.each([
    ["timeout", "en", 180_000, "Designer time limit: 3 min", "Retry keeps this limit", "Generate again"],
    ["opencode_timeout", "cs", 90_125, "Limit Designéra: 90,125 s", "Opakování zachová tento limit", "Vygenerovat znovu"],
  ] as const)("distinguishes the saved %s from a new Designer plan (%s)", async (code, locale, time, limit, hint, action) => {
    const user = userEvent.setup();
    const job = makeGenerationJob({
      state: "failed", failure_class: "infrastructure", failure_code: code, retryable: true,
      limits: { ...makeGenerationJob().limits!, wall_timeout_ms: time },
    });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generation_failed", status: "failed", generation_state: "failed",
        generation_job_id: job.id, selected_variant_id: undefined }),
      generationJobs: [job], variants: [],
    });
    render(<StudioModule api={api} locale={locale} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    const failure = await screen.findByText(limit);
    expect(failure).toBeVisible();
    const alert = failure.closest("[role=alert]");
    expect(alert).toHaveTextContent(hint);
    expect(alert).toHaveTextContent(action);
    await user.click(screen.getByRole("button", { name: action }));
    await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
    expect(screen.queryByText(limit)).toBeNull();
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(2);
    expect(api.state.generationJobs[STUDIO_STUDY_ID]?.[1]?.limits?.wall_timeout_ms).toBe(time);
    expect(api.calls.some(c => c.method === "retryGeneration")).toBe(false);
  });

  it("does not retry a different job when the current snapshot is missing", async () => {
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "generation_failed", generation_job_id: "new-job", generation_state: "failed",
        generation_retryable: true, generation_failure_message: "Current failure",
      }),
      generationJobs: [makeGenerationJob({ state: "failed", retryable: true, failure_message: "Old failure" })],
    });
    renderLive(api, eventBridge());
    expect(await screen.findByText("Current failure")).toBeVisible();
    expect(screen.queryByText("Old failure")).toBeNull();
    expect(screen.queryByRole("button", { name: "Retry generation" })).toBeNull();
  });

  it.each([
    ["designer_model_required", "en", "Project settings → Roles & Agents", "Generate again"],
    ["opencode_config_invalid", "cs", "Nastavení projektu → Role a agenti", "Vygenerovat znovu"],
  ] as const)("explains %s without blaming the brief or retrying a misconfigured designer", async (code, locale, step, action) => {
    const user = userEvent.setup();
    const job = makeGenerationJob({
      state: "failed", failure_class: "configuration", failure_code: code, retryable: false,
      failure_message: "Managed sign-in requires an explicit provider/model.",
    });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generation_failed", status: "failed", generation_state: "failed",
        generation_job_id: job.id, selected_variant_id: undefined }),
      generationJobs: [job], variants: [],
    });
    render(<StudioModule api={api} locale={locale} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    const alert = await waitFor(() => {
      const el = document.querySelector("[data-generation-failure]");
      expect(el).toBeVisible();
      return el!;
    });
    expect(alert).toHaveTextContent(step);
    expect(alert).not.toHaveTextContent(/Task-attributable failure|Selhání úkolu/);
    expect(alert.querySelector("[data-generation-retry]")).toBeNull();
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: action }));
    await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
    expect(api.calls.filter(c => c.method === "requestGeneration")).toHaveLength(1);
  });

  it.each([
    ["generation_payload_too_large", "en", "Shorten the brief", "Generate again"],
    ["generation_plan_invalid", "cs", "Zkontrolujte zadání", "Vygenerovat znovu"],
  ] as const)("gives a way out of %s without retrying an earlier generation", async (code, locale, step, action) => {
    const user = userEvent.setup();
    const noPlan = code === "generation_plan_invalid";
    const job = makeGenerationJob({
      state: "failed", failure_class: noPlan ? "infrastructure" : "configuration",
      failure_code: noPlan ? "timeout" : code, retryable: noPlan,
      failure_message: noPlan ? "Earlier timeout" : "Generation payload is too large.",
    });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generation_failed", status: "failed", generation_state: "failed",
        generation_job_id: noPlan ? undefined : job.id, generation_failure_code: code,
        generation_failure_class: "configuration", generation_retryable: false, selected_variant_id: undefined }),
      generationJobs: [job], variants: [],
    });
    render(<StudioModule api={api} locale={locale} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    await waitFor(() => expect(document.querySelector("[data-generation-failure]")).toHaveTextContent(step));
    expect(screen.queryByText("Earlier timeout")).toBeNull();
    expect(document.querySelector("[data-generation-retry]")).toBeNull();
    await user.click(screen.getByRole("button", { name: action }));
    await waitFor(() => expect(document.querySelector("[data-generation-state=queued]")).toBeVisible());
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(2);
    expect(api.calls.some(c => c.method === "retryGeneration")).toBe(false);
  });

  it.each([
    ["en", "The source screenshot changed or expired", "New study", "Technical details"],
    ["cs", "Zdrojový snímek se změnil nebo vypršela jeho platnost", "Nová studie", "Technické podrobnosti"],
  ] as const)("explains how to replace lost Capture evidence in %s", async (locale, explanation, action, details) => {
    const user = userEvent.setup();
    const job = makeGenerationJob({ state: "failed", failure_class: "configuration",
      failure_code: "capture_unavailable", failure_message: "Original server diagnostic", retryable: false });
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generation_failed", status: "failed", generation_state: "failed",
        generation_job_id: job.id, generation_retryable: false, selected_variant_id: undefined }),
      generationJobs: [job], variants: [],
    });
    render(<StudioModule api={api} locale={locale} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    const hint = await screen.findByText(explanation, { exact: false });
    expect(hint).toBeVisible();
    expect(hint).toHaveTextContent(action);
    expect(screen.getByText("Original server diagnostic")).not.toBeVisible();
    await user.click(screen.getByText(details));
    expect(screen.getByText("Original server diagnostic")).toBeVisible();
    expect(document.querySelector("[data-generation-retry]")).toBeNull();
    expect(api.state.generationJobs[STUDIO_STUDY_ID]).toHaveLength(1);
    expect(api.calls.some(c => c.method === "requestGeneration")).toBe(false);
  });

  it("shows non-retryable failure messaging and starts a fresh 2-variant generation", async () => {
    const user = userEvent.setup();
    const failedJob = makeGenerationJob({
      state: "failed",
      retryable: false,
      failure_class: "task_attributable",
      failure_code: "manifest_invalid",
      failure_message: "Generated manifest failed validation.",
    });
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "generation_failed",
        status: "failed",
        generation_job_id: failedJob.id,
        generation_state: "failed",
        generation_failure_class: "task_attributable",
        generation_failure_code: "manifest_invalid",
        generation_failure_message: "Generated manifest failed validation.",
        generation_retryable: false,
        selected_variant_id: undefined,
      }),
      rounds: [makeRound({ state: "failed" })],
      variants: [],
      generationJobs: [failedJob],
    });
    const bridge = eventBridge();
    renderLive(api, bridge);
    await waitFor(() =>
      expect(document.querySelector('[data-generation-panel]')).toHaveAttribute(
        "data-generation-state",
        "failed",
      ),
    );
    const panel = document.querySelector("[data-generation-panel]") as HTMLElement;
    expect(panel.textContent).toContain("Task-attributable failure");
    expect(panel.textContent).toContain(
      "This generation cannot be retried. Start a new generation instead.",
    );
    expect(panel.querySelector("[data-generation-retry]")).toBeNull();

    await user.selectOptions(
      screen.getByLabelText("Candidate variants"),
      "2",
    );
    await user.click(screen.getByRole("button", { name: "Generate again" }));
    await waitFor(() => expect(api.calls.some((call) => call.method === "requestGeneration")).toBe(true));
    const requestCall = api.calls.find((call) => call.method === "requestGeneration");
    expect(requestCall?.args[2]).toEqual({ variant_count: 2 });
    await waitFor(() =>
      expect(document.querySelector('[data-generation-panel]')).toHaveAttribute(
        "data-generation-state",
        "queued",
      ),
    );
    expect(
      document.querySelector('[data-studio-notice="studio.generation.requested"]')?.textContent,
    ).toBe("Generation started");
    expect(api.state.generationJobs[STUDIO_STUDY_ID]?.[0]?.variants).toHaveLength(2);
  });

  it("updates the studies list live on design study events", async () => {
    const api = createFakeStudioApi();
    const bridge = eventBridge();
    render(
      <StudioModule
        api={api}
        locale="en"
        runtime={{
          session: api.state.session,
          projects: api.state.projects,
          subscribeEvents: bridge.subscribeEvents,
        }}
      />,
    );
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    const listCallsBefore = api.calls.filter((call) => call.method === "listStudies").length;
    bridge.emit({
      type: "design.study_created",
      project_id: STUDIO_PROJECT_ID,
      payload: { study_id: STUDIO_STUDY_ID },
    });
    await waitFor(() =>
      expect(api.calls.filter((call) => call.method === "listStudies").length).toBeGreaterThan(
        listCallsBefore,
      ),
    );
    vi.restoreAllMocks();
  });
});

import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  StudioApiError,
  StudioModule,
  catalogs,
  createStudioI18n,
  formatDateTime,
  type StudioSessionView,
} from "../src/modules/studio";
import { composeBrief, splitBriefConstraints } from "../src/modules/studio/BriefPanel";
import {
  STUDIO_PROJECT_ID,
  STUDIO_ROUND1_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeComment,
  makeDecision,
  makeHandoff,
  makeGenerationJob,
  makeJob,
  makeRound,
  makeStudioProject,
  makeStudioSession,
  makeStudy,
  makeVariant,
  makeSecondVariant,
  type FakeStudioApi,
} from "./p6_04_fakes";

function runtimeFor(api: FakeStudioApi, extra: Record<string, unknown> = {}) {
  return {
    session: api.state.session,
    projects: api.state.projects,
    ...extra,
  };
}

async function renderLoadedStudy(
  api: FakeStudioApi,
  extraRuntime: Record<string, unknown> = {},
  options: { locale?: "en" | "cs" } = {},
) {
  const result = render(
    <StudioModule
      api={api}
      locale={options.locale ?? "en"}
      initialStudyId={STUDIO_STUDY_ID}
      runtime={runtimeFor(api, extraRuntime)}
    />,
  );
  await waitFor(() =>
    expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
  );
  return result;
}

describe("Studio studies list, brief editor and render jobs", () => {
  it.each(["draft", "generating", "variants_ready", "brief_approved", "approved"] as const)(
    "keeps render history but hides a superseded retry in %s", async (state) => {
      const user = userEvent.setup();
      const api = createFakeStudioApi({
        study: makeStudy({ state, brief: "Edited brief" }),
        jobs: [makeJob({ state: "failed", retryable: true, failure_class: "infrastructure",
          failure_code: "timeout", failure_message: "Old attempt failed" })],
        rounds: [makeRound({ state: "failed", brief_snapshot: "Original brief" })],
      });
      await renderLoadedStudy(api);
      await user.click(screen.getByRole("tab", { name: "Render" }));
      expect(screen.getByText("Old attempt failed")).toBeVisible();
      expect(screen.queryByRole("button", { name: "Retry job" })).toBeNull();
      const request = screen.getByRole("button", { name: "Request render" });
      if (state === "generating" || state === "brief_approved") expect(request).toBeEnabled();
      else expect(request).toBeDisabled();
      expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.attempt).toBe(1);
    },
  );
  it("reuses the manual request key for a lost reply and changes it for a different source", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({ study: makeStudy({ state: "brief_approved", status: "brief_ready" }),
      rounds: [makeRound({ state: "brief_ready" })], variants: [] });
    const post = vi.fn(api.requestRender.bind(api))
      .mockRejectedValueOnce(new TypeError("Network error"))
      .mockRejectedValueOnce(new TypeError("Network error"));
    api.requestRender = post;
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Render" }));
    await user.click(screen.getByRole("button", { name: "Request render" }));
    const dialog = within(screen.getByRole("dialog"));
    const submit = dialog.getByRole("button", { name: "Queue render" });
    await user.click(submit);
    expect(dialog.getByRole("alert")).toBeVisible();
    await user.click(submit);
    expect(post).toHaveBeenCalledTimes(2);
    const branch = dialog.getByLabelText("Source ref");
    await user.clear(branch);
    await user.type(branch, "feature");
    await user.click(submit);
    await waitFor(() => expect(document.querySelector("[data-render-progress=queued]")).toBeVisible());
    const keys = post.mock.calls.map(args => args[4]);
    expect(keys[0]).toBeTruthy();
    expect(keys[1]).toBe(keys[0]);
    expect(keys[2]).toBeTruthy();
    expect(keys[2]).not.toBe(keys[0]);
    expect(api.state.jobs[STUDIO_STUDY_ID]).toHaveLength(1);
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.source_ref).toBe("feature");
  });
  it("retains a single manual retry action after a lost response", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "brief_approved", status: "brief_ready" }),
      rounds: [makeRound({ state: "failed" })],
      jobs: [makeJob({ state: "failed", retryable: true, failure_class: "infrastructure",
        failure_code: "sandbox_unavailable", infrastructure_attempts: 1 })], variants: [],
    });
    const retry = vi.fn(api.retryRender.bind(api)).mockRejectedValueOnce(new TypeError("Network error"));
    api.retryRender = retry;
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Render" }));
    await user.click(screen.getByRole("button", { name: "Retry job" }));
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.state).toBe("failed");
    await user.click(screen.getByRole("button", { name: "Retry job" }));
    await waitFor(() => expect(document.querySelector("[data-render-progress=queued]")).toBeVisible());
    expect(retry).toHaveBeenCalledTimes(2);
    expect(retry.mock.calls[0]?.[4]).toBeTruthy();
    expect(retry.mock.calls[0]?.[4]).toBe(retry.mock.calls[1]?.[4]);
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.attempt).toBe(2);
  });
  it.each([
    ["en", "Render", "The worker could not start its sandbox", "No connected worker can render", "Retry job"],
    ["cs", "Vykreslení", "Worker nemohl spustit izolované prostředí", "Žádný připojený worker neumí vykreslit", "Zopakovat úlohu"],
  ] as const)("explains a missing sandbox and checks the requested adapter before retrying in %s", async (locale, tab, reason, missing, retry) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "brief_approved", status: "brief_ready", selected_variant_id: undefined,
        render_availability: { adapters: ["static-html"] } }),
      rounds: [makeRound({ state: "failed" })],
      jobs: [makeJob({ state: "failed", adapter: "playwright-web", retryable: true, failure_class: "infrastructure",
        failure_code: "sandbox_unavailable", failure_message: "Renderer sandbox is unavailable.", infrastructure_attempts: 1 })],
      variants: [],
    });
    await renderLoadedStudy(api, {}, { locale });
    await user.click(screen.getByRole("tab", { name: tab }));
    const failure = within(document.querySelector("[data-render-failure]") as HTMLElement);
    expect(failure.getByText(reason, { exact: false })).toBeVisible();
    expect(failure.getByText(missing, { exact: false })).toHaveTextContent("playwright-web");
    const disabled = failure.getByRole("button", { name: retry });
    expect(disabled).toBeDisabled();
    await user.click(disabled);
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.attempt).toBe(1);
    api.state.studies[STUDIO_STUDY_ID]!.render_availability = { adapters: ["playwright-web"] };
    await user.click(document.querySelector("[data-study-refresh]") as HTMLElement);
    await waitFor(() => expect(screen.getByRole("button", { name: retry })).toBeEnabled());
    expect(screen.queryByText(missing, { exact: false })).toBeNull();
    await user.click(screen.getByRole("button", { name: retry }));
    await waitFor(() => expect(document.querySelector("[data-render-progress=queued]")).toBeVisible());
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      state: "queued", attempt: 2, infrastructure_attempts: 1, task_attempts: 0, adapter: "playwright-web",
    });
    expect(api.calls.filter(c => c.method === "retryRender")).toHaveLength(1);
  });

  it.each([
    ["en", "Render", "config_invalid", "Check the render settings", "Task-attributable failure"],
    ["cs", "Vykreslení", "capture_unavailable", "Zdrojový snímek se změnil nebo vypršela jeho platnost", "Selhání úkolu"],
  ] as const)("distinguishes a server configuration rejection from a task failure in %s", async (locale, tab, code, step, wrong) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "brief_approved", status: "brief_ready", selected_variant_id: undefined }),
      rounds: [makeRound({ state: "failed" })],
      jobs: [makeJob({ state: "failed", failure_class: "configuration", failure_code: code,
        retryable: false, task_attempts: 0 })], variants: [],
    });
    await renderLoadedStudy(api, {}, { locale });
    await user.click(screen.getByRole("tab", { name: tab }));
    const failure = within(document.querySelector("[data-render-failure]") as HTMLElement);
    expect(failure.getByText(step, { exact: false })).toBeVisible();
    expect(failure.queryByText(wrong, { exact: false })).toBeNull();
    expect(document.querySelector("[data-render-retry]")).toBeNull();
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.task_attempts).toBe(0);
  });

  it("explains an unavailable adapter before replacing a generation and shows a paused render queue", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "generating", status: "brief_ready", selected_variant_id: undefined,
        generation_state: "queued", render_availability: { adapters: ["playwright-web"] } }),
      rounds: [makeRound({ state: "brief_ready" })], variants: [],
      generationJobs: [makeGenerationJob({ state: "queued" })],
    });
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Render" }));
    await user.click(screen.getByRole("button", { name: "Request render" }));
    const dialog = within(await screen.findByRole("dialog"));
    const select = dialog.getByLabelText("Renderer adapter");
    expect(select).toHaveValue("static-html");
    expect(dialog.getByText(/No connected worker can render/)).toHaveTextContent("static-html");
    expect(dialog.getByText(/will cancel the current generation/)).toBeVisible();
    const submit = dialog.getByRole("button", { name: "Queue render" });
    expect(submit).toBeDisabled();
    await user.click(submit);
    expect(api.state.jobs[STUDIO_STUDY_ID]).toHaveLength(0);
    await user.selectOptions(select, "playwright-web");
    expect(dialog.queryByText(/No connected worker can render/)).toBeNull();
    expect(submit).toBeEnabled();
    await user.click(submit);
    await waitFor(() => expect(document.querySelector("[data-render-progress=queued]")).toBeVisible());
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]).toMatchObject({ adapter: "playwright-web", state: "queued" });
    api.state.studies[STUDIO_STUDY_ID]!.render_availability = { adapters: ["playwright-web"], gate: "loop_paused" };
    await user.click(document.querySelector("[data-study-refresh]") as HTMLElement);
    const panel = within(document.querySelector("[data-render-panel]") as HTMLElement);
    await waitFor(() => expect(panel.getByRole("progressbar")).toHaveAttribute("aria-valuetext", expect.stringContaining("project queue is paused")));
    expect(panel.getByText(/project queue is paused/)).toBeVisible();
    expect(panel.queryByText("Waiting for a worker")).toBeNull();
    api.state.studies[STUDIO_STUDY_ID]!.render_availability = { adapters: [] };
    await user.click(document.querySelector("[data-study-refresh]") as HTMLElement);
    expect(await panel.findByText(/No connected worker can render/)).toHaveTextContent("playwright-web");
    expect(api.calls.filter(c => c.method === "requestRender")).toHaveLength(1);
    expect(api.state.jobs[STUDIO_STUDY_ID]?.[0]?.state).toBe("queued");
  });

  it("retries the same study after a lost response and starts a different request for edited input", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const create = api.createStudy;
    const keys: (string | undefined)[] = [];
    api.createStudy = async (project, input, key) => {
      keys.push(key);
      if (keys.length <= 2) throw new Error("Connection interrupted");
      return create(project, input, key);
    };
    render(<StudioModule api={api} runtime={runtimeFor(api)} />);
    await user.click(await screen.findByRole("button", { name: "New study" }));
    const dialog = within(screen.getByRole("dialog"));
    await user.type(dialog.getByLabelText("Study title"), "Cart");
    await user.type(dialog.getByLabelText("Brief"), "Checkout");
    for (let i = 0; i < 2; i++) {
      await user.click(dialog.getByRole("button", { name: "Create study" }));
      expect(await dialog.findByRole("alert")).toBeVisible();
      expect(dialog.getByLabelText("Brief")).toHaveValue("Checkout");
    }
    await user.type(dialog.getByLabelText("Brief"), " page");
    await user.click(dialog.getByRole("button", { name: "Create study" }));
    await waitFor(() => expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible());
    const created = Object.values(api.state.studies).filter(study => study.title === "Cart");
    expect(created).toHaveLength(1);
    expect(created[0]?.brief).toBe("Checkout page");
    expect(keys).toEqual([expect.any(String), keys[0], expect.any(String)]);
    expect(keys[2]).not.toBe(keys[0]);
  });

  it("keeps a draft visible and protected while writes are temporarily disabled", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeStudioApi();
    const session = makeStudioSession();
    const dirty = vi.fn();
    const view = (readOnly: boolean) => <StudioModule api={api} runtime={{
      ...runtimeFor(api), onDraftDirtyChange: dirty,
      session: { ...session, principal: { ...session.principal, read_only: readOnly } },
    }} />;
    const page = render(view(false));
    await user.click(await screen.findByRole("button", { name: "New study" }));
    await user.type(screen.getByLabelText("Study title"), "Draft");
    await user.type(screen.getByLabelText("Brief"), "Pending review");
    page.rerender(view(true));
    expect(dirty).toHaveBeenLastCalledWith(true);
    expect(screen.getByLabelText("Brief")).toHaveValue("Pending review");
    expect(screen.getByRole("button", {name: "Create study"})).toBeDisabled();
    expect(api.calls.some(c => c.method === "createStudy")).toBe(false);
    page.rerender(view(false));
    await user.click(screen.getByRole("button", {name: "Create study"}));
    await waitFor(() => expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible());
    expect(Object.values(api.state.studies).find(s => s.title === "Draft")?.brief).toBe("Pending review");
    expect(dirty).toHaveBeenLastCalledWith(false);
  });

  it("explains a missing project grant to a human owner and never opens the restricted study", async () => {
    const session = makeStudioSession();
    session.account.global_role = "owner";
    session.principal = { ...session.principal, kind: "pat", scopes: ["project:read", "design:read"],
      project_ids: [] };
    const api = createFakeStudioApi({session});
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} runtime={runtimeFor(api)} />);
    const forbidden = await screen.findByRole("alert");
    expect(forbidden).toHaveTextContent("You no longer have access to this project.");
    expect(forbidden).not.toHaveTextContent("Agent and worker tokens");
    expect(api.calls.some(c => c.method === "getStudy" || c.method === "listStudies")).toBe(false);
  });

  it("never opens the previous project's study under a replacement project", async () => {
    const user = userEvent.setup({delay: null});
    const other = makeStudioProject({ id: "project-b", name: "Other project" });
    const session = makeStudioSession({ available_projects: [
      ...makeStudioSession().available_projects, { ...other, role: "member" },
    ] });
    const api = createFakeStudioApi({projects: [makeStudioProject(), other], session});
    api.state.studies.other = makeStudy({ project_id: other.id, id: "other", title: "Shipping" });
    const page = render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} runtime={runtimeFor(api)} />);
    await waitFor(() => expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible());
    page.rerender(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ ...runtimeFor(api), projects: [other], session: {...session, available_projects: [{...other,role:"member"}]} }} />);
    expect(await screen.findByText("Shipping")).toBeVisible();
    expect(api.calls.filter(c => c.method === "getStudy" && c.args[0] === other.id)).toHaveLength(0);
    await user.click(screen.getByText("Shipping"));
    await waitFor(() => expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible());
    expect(screen.queryByText("Checkout redesign")).toBeNull();
  });

  it("keeps a dismissed draft in its project across study navigation until explicitly cancelled", async () => {
    const user = userEvent.setup();
    const other = makeStudioProject({ id: "project-b", name: "Other project" });
    const api = createFakeStudioApi({
      projects: [makeStudioProject(), other],
      session: makeStudioSession({ available_projects: [
        ...makeStudioSession().available_projects, { ...other, role: "member" },
      ] }),
    });
    render(<StudioModule api={api} runtime={runtimeFor(api)} />);
    const open = async () => {
      await user.click(within(screen.getByRole("toolbar")).getByRole("button", { name: "New study" }));
      return within(await screen.findByRole("dialog"));
    };
    const initial = await open();
    await user.type(initial.getByLabelText("Study title"), "Cart");
    await user.type(initial.getByLabelText("Brief"), "Private draft");
    await user.keyboard("{Escape}");
    await user.click(await screen.findByText("Checkout redesign"));
    await user.click(await screen.findByRole("button", { name: catalogs.en["studio.study.back"] }));
    await user.selectOptions(screen.getByLabelText("Switch project"), other.id);
    const empty = await open();
    expect(empty.getByLabelText("Brief")).toHaveValue("");
    await user.click(empty.getByRole("button", { name: "Cancel" }));
    await user.selectOptions(screen.getByLabelText("Switch project"), STUDIO_PROJECT_ID);
    const restored = await open();
    expect(restored.getByLabelText("Study title")).toHaveValue("Cart");
    expect(restored.getByLabelText("Brief")).toHaveValue("Private draft");
    await user.click(restored.getByRole("button", { name: "Cancel" }));
    expect((await open()).getByLabelText("Brief")).toHaveValue("");
    expect(api.calls.some(c => c.method === "createStudy")).toBe(false);
  });

  it("ignores a late study creation after switching projects while a request is in flight", async () => {
    const user = userEvent.setup();
    const other = makeStudioProject({ id: "project-b", name: "Other project" });
    const api = createFakeStudioApi({
      projects: [makeStudioProject(), other],
      session: makeStudioSession({ available_projects: [
        ...makeStudioSession().available_projects, { ...other, role: "member" },
      ] }),
    });
    api.state.studies.other = makeStudy({ project_id: other.id, id: "other", title: "Shipping" });
    let finish!: () => void;
    const wait = new Promise<void>(resolve => { finish = resolve; });
    const create = api.createStudy;
    api.createStudy = async (...args) => { await wait; return create(...args); };
    render(<StudioModule api={api} runtime={runtimeFor(api)} />);
    const select = await screen.findByLabelText("Switch project");
    await user.click(await screen.findByRole("button", { name: "New study" }));
    const dialog = within(screen.getByRole("dialog"));
    await user.type(dialog.getByLabelText("Study title"), "Old project");
    await user.type(dialog.getByLabelText("Brief"), "Private draft");
    await user.click(dialog.getByRole("button", { name: "Create study" }));
    // Shell navigation can change project even with a modal in front of this select.
    fireEvent.change(select, { target: { value: other.id } });
    expect(await screen.findByText("Shipping")).toBeVisible();
    await act(async () => { finish(); await wait; });
    expect(Object.values(api.state.studies).find(s => s.title === "Old project")?.project_id)
      .toBe(STUDIO_PROJECT_ID);
    expect(api.calls.filter(c => c.method === "getStudy")).toHaveLength(0);
    expect(screen.getByText("Shipping")).toBeVisible();
    expect(screen.queryByText("Old project")).toBeNull();
  });

  it.each(["en", "cs"] as const)("finds and retries a failed study from the status filter (%s)", async (locale) => {
    const user = userEvent.setup();
    const job = makeGenerationJob({ state: "failed", retryable: true, failure_code: "timeout" });
    const api = createFakeStudioApi({
      study: makeStudy({
        status: "failed", state: "generation_failed", generation_job_id: job.id,
        generation_state: "failed", generation_retryable: true, generation_failure_code: "timeout",
      }),
      generationJobs: [job], rounds: [makeRound({ state: "failed" })], variants: [],
    });
    api.state.studies.other = makeStudy({ id: "other", title: "Checkout summary" });
    const copy = catalogs[locale];
    render(<StudioModule api={api} locale={locale} runtime={runtimeFor(api)} />);
    expect(await screen.findByText("Checkout summary")).toBeVisible();
    await user.type(screen.getByLabelText(copy["studio.studies.searchLabel"]), "Checkout");
    const filter = () => screen.getByLabelText(copy["studio.studies.statusFilter"]);
    await user.selectOptions(filter(), "failed");
    expect(filter()).toHaveDisplayValue(copy["studio.state.generation_failed"]);
    const match = await screen.findByText("Checkout redesign");
    expect(match.closest("button")).toHaveAttribute("data-study-state", "generation_failed");
    expect(screen.queryByText("Checkout summary")).toBeNull();
    expect(api.calls.filter(c => c.method === "listStudies").at(-1)?.args[1])
      .toMatchObject({ status: "failed", q: "Checkout" });
    await user.click(match);
    await user.click(await screen.findByRole("button", { name: copy["studio.generation.retry"] }));
    await waitFor(() => expect(api.state.studies[STUDIO_STUDY_ID]).toMatchObject({
      state: "generating", generation_state: "queued", generation_job_id: job.id,
    }));
    await user.click(screen.getByRole("button", { name: copy["studio.study.back"] }));
    await user.selectOptions(filter(), "failed");
    expect(await screen.findByText(copy["studio.studies.emptyFiltered"])).toBeVisible();
    expect(api.calls.filter(c => c.method === "retryGeneration")).toHaveLength(1);
  });

  it.each(["success", "failure"])("ignores an old cursor %s after changing the study filter", async (outcome) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    let finish!: () => void;
    const wait = new Promise<void>(resolve => { finish = resolve; });
    api.listStudies = async (_project, query) => {
      if (query?.cursor) {
        await wait;
        if (outcome === "failure") throw new Error("Old page timed out");
        return { items: [makeStudy({ id: "old", title: "Previous result" })], has_more: false };
      }
      if (query?.status === "draft") {
        return { items: [makeStudy({ state: "draft", status: "draft", title: "Draft only" })], has_more: false };
      }
      return { items: [makeStudy()], next_cursor: "old-filter", has_more: true };
    };
    render(<StudioModule api={api} runtime={runtimeFor(api)} />);
    await user.click(await screen.findByRole("button", { name: "Load more" }));
    await user.selectOptions(screen.getByLabelText("Filter by status"), "draft");
    expect(await screen.findByText("Draft only")).toBeVisible();
    await act(async () => { finish(); await wait; });
    expect(screen.queryByText("Previous result")).toBeNull();
    expect(document.querySelector("[data-studies-state='error']")).toBeNull();
    expect(screen.getByText("Draft only")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull();
  });

  it("does not send the previous project's title search or display its page in the next project", async () => {
    const user = userEvent.setup();
    const other = makeStudioProject({ id: "project-b", name: "Other project" });
    const api = createFakeStudioApi({
      projects: [makeStudioProject(), other],
      session: makeStudioSession({ available_projects: [
        ...makeStudioSession().available_projects, { ...other, role: "member" },
      ] }),
    });
    api.state.studies.other = makeStudy({ project_id: other.id, id: "other", title: "Shipping" });
    render(<StudioModule api={api} runtime={runtimeFor(api)} />);
    expect(await screen.findByText("Checkout redesign")).toBeVisible();
    await user.type(screen.getByLabelText("Search studies"), "Checkout");
    await user.selectOptions(screen.getByLabelText("Switch project"), other.id);
    await waitFor(() => expect(api.calls.filter(c => c.method === "listStudies" && c.args[0] === other.id)
      .map(c => c.args[1])).toEqual([{ limit: 50 }]));
    expect(screen.getByLabelText("Search studies")).toHaveValue("");
    expect(await screen.findByText("Shipping")).toBeVisible();
    expect(screen.queryByText("Checkout redesign")).toBeNull();
  });

  it("opens only the current study's Brief source and keeps approval separate", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const onOpenBrief = vi.fn();
    const props = { api, runtime: runtimeFor(api), onOpenBrief };
    const source = { projectId: STUDIO_PROJECT_ID, studyId: STUDIO_STUDY_ID, briefId: "doc" };
    const { rerender } = render(<StudioModule {...props} briefSource={source} />);
    const row = await screen.findByRole("button", { name: "Open study Checkout redesign" });
    expect(within(row).getByText(/^Updated /)).toHaveClass("text-xs");
    await user.click(row);
    expect(await screen.findByRole("heading", { name: "Study brief" })).toHaveClass("text-sm");
    expect(screen.getByText(/Project Brief approval is separate/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Open source document in Brief" }));
    expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID, "doc");
    rerender(<StudioModule {...props} briefSource={{ ...source, screenId: "checkout" }} />);
    expect(screen.getByText(/design variants for a screen in Brief/)).toBeVisible();
    screen.getByRole("button", { name: "Open source screen in Brief" }).focus();
    await user.keyboard("{Enter}");
    expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID, "doc", "checkout");
    for (const mismatch of [{ projectId: "other" }, { studyId: "other" }]) {
      rerender(<StudioModule {...props} briefSource={{ ...source, ...mismatch }} />);
      expect(screen.queryByText(/based on a document in Brief/)).toBeNull();
      await user.click(screen.getByRole("button", { name: "Open project Brief" }));
      expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID);
    }
    expect(onOpenBrief).toHaveBeenCalledTimes(4);
    expect(api.calls.some(({ method }) => method === "createDecision")).toBe(false);
  });

  it("supports studies search/filter/create, brief edit with constraints/viewports, approval and render recovery", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "draft",
        status: "draft",
        revision: 2,
        brief: "Initial pricing brief.",
        brief_approved_by: undefined,
        brief_approved_at: undefined,
      }),
      rounds: [makeRound({ state: "draft", brief_snapshot: "Initial pricing brief." })],
      variants: [],
      jobs: [],
    });
    const { unmount } = render(
      <StudioModule api={api} runtime={runtimeFor(api)} />,
    );
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByLabelText("Switch project")).toBeInTheDocument();

    // Studies list renders from the API and filters through the server query params.
    const studyButton = await screen.findByRole("button", {
      name: "Open study Checkout redesign",
    });
    expect(api.calls.some((call) => call.method === "listStudies")).toBe(true);
    const search = screen.getByLabelText("Search studies");
    await user.type(search, "missing");
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "listStudies" && (call.args[1] as { q?: string })?.q === "missing")).toBe(true),
    );
    expect(await screen.findByText("No matching design studies.")).toBeInTheDocument();
    await user.clear(search);
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Filter by status"), "draft");
    await waitFor(() =>
      expect(
        api.calls.some(
          (call) =>
            call.method === "listStudies" &&
            (call.args[1] as { status?: string })?.status === "draft",
        ),
      ).toBe(true),
    );

    // Create study dialog requires title + brief and auto-starts generation (no Approve brief click).
    await user.click(screen.getByRole("button", { name: "New study" }));
    let dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Create study" }));
    expect(await within(dialog).findByText("Enter a study title.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Study title"), "Pricing page");
    await user.click(within(dialog).getByRole("button", { name: "Create study" }));
    expect(
      await within(dialog).findByText("Enter a brief so AI can generate variants."),
    ).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Brief"), "Make pricing clear");
    await user.click(within(dialog).getByRole("button", { name: "Create study" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(document.querySelector("[data-study-title]")?.textContent).toBe("Pricing page");
    expect(
      document.querySelector('[data-studio-notice="studio.studies.created"]')?.textContent,
    ).toContain("generating design variants");
    const createdStudy = Object.values(api.state.studies).find(
      (item) => item.title === "Pricing page",
    );
    expect(createdStudy).toBeDefined();
    const createdId = createdStudy!.id;
    expect(createdStudy).toMatchObject({
      state: "generating",
      status: "brief_ready",
      brief_approved_by: api.state.session.account.id,
      generation_state: "queued",
    });
    expect(createdStudy?.task_id).toBeUndefined();
    expect(createdStudy?.brief_approved_by).toBe(api.state.session.account.id);
    expect(api.state.rounds[createdId]).toHaveLength(1);
    const createCall = api.calls.find((call) => call.method === "createStudy");
    expect(createCall?.args[1]).toEqual({ title: "Pricing page", brief: "Make pricing clear" });
    const createdGeneration = api.state.generationJobs[createdId] ?? [];
    expect(createdGeneration).toHaveLength(1);
    expect(createdGeneration[0]).toMatchObject({ state: "queued" });
    expect(createdGeneration[0]?.variants).toHaveLength(3);
    expect(screen.queryByRole("button", { name: "Approve brief" })).toBeNull();
    const generationPanel = document.querySelector("[data-generation-panel]") as HTMLElement;
    expect(generationPanel).toHaveAttribute("data-generation-state", "queued");
    expect(
      generationPanel.querySelector('[role="progressbar"]')?.getAttribute("aria-valuetext"),
    ).toBe("Waiting to start");
    expect(
      document.querySelector('[data-variant-stage="empty"]'),
    ).toHaveAttribute("data-variant-generating", "true");
    expect(document.querySelector('[data-brief-auto-approved="true"]')).not.toBeNull();

    // Brief panel default viewports and editing constraints.
    expect(document.querySelector('[data-brief-text="true"]')?.textContent).toBe(
      "Make pricing clear",
    );
    const phonCheckbox = screen.getByRole("checkbox", { name: "Phone 390×844" });
    expect(phonCheckbox).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Edit brief" }));
    dialog = await screen.findByRole("dialog");
    const titleInput = within(dialog).getByLabelText("Title") as HTMLInputElement;
    expect(titleInput.value).toBe("Pricing page");
    await user.clear(titleInput);
    await user.type(titleInput, "Pricing page v2");
    const briefInput = within(dialog).getByLabelText("Brief");
    expect((briefInput as HTMLTextAreaElement).value).toBe("Make pricing clear");
    await user.type(
      within(dialog).getByLabelText("Constraints"),
      "Keep contrast AA\nUse brand teal",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save brief" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(api.state.studies[createdId]?.title).toBe("Pricing page v2"),
    );
    expect(api.state.studies[createdId]?.state).toBe("draft");
    expect(api.state.studies[createdId]?.revision).toBe(2);
    expect(api.state.studies[createdId]?.brief).toBe(
      "Make pricing clear\n\nConstraints:\nKeep contrast AA\nUse brand teal",
    );
    expect(api.state.rounds[createdId]?.[0]?.brief_snapshot).toContain("Constraints:");
    expect(document.querySelector("[data-brief-constraints]")?.textContent).toContain(
      "Keep contrast AA",
    );
    expect(screen.getByText("Brief saved")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Phone 390×844" }));
    expect(screen.getByRole("checkbox", { name: "Phone 390×844" })).not.toBeChecked();

    // Render panel is gated until a human approves the brief.
    await user.click(screen.getByRole("tab", { name: "Render" }));
    let renderPanel = document.querySelector("[data-render-panel]") as HTMLElement;
    expect(within(renderPanel).getByRole("button", { name: "Request render" })).toBeDisabled();
    expect(
      within(renderPanel).getByText("Approve the brief before requesting a render."),
    ).toBeInTheDocument();

    // Brief approval with typed consequences.
    await user.click(screen.getByRole("tab", { name: "Brief" }));
    await user.click(screen.getByRole("button", { name: "Approve brief" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Approve this design brief?")).toBeInTheDocument();
    expect(within(dialog).getByText(/does not approve the project Brief/)).toBeVisible();
    expect(
      within(dialog).getByText("Enables render requests for the selected viewports."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Approve brief" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(api.state.studies[createdId]?.state).toBe("brief_approved"));
    expect(api.state.studies[createdId]?.brief_approved_by).toBe(api.state.session.account.id);
    expect(api.state.studies[createdId]?.revision).toBe(3);

    // Request render uses selected viewports (phone unchecked) and persists the job.
    await user.click(screen.getByRole("tab", { name: "Render" }));
    renderPanel = document.querySelector("[data-render-panel]") as HTMLElement;
    const requestButton = within(renderPanel).getByRole("button", { name: "Request render" });
    expect(requestButton).toBeEnabled();
    await user.click(requestButton);
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Request render")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Renderer adapter")).toHaveValue("static-html");
    expect(within(dialog).getByLabelText("Source ref")).toHaveValue("dev");
    expect(within(dialog).getByRole("checkbox", { name: "Desktop 1440×900" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Tablet 768×1024" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Phone 390×844" })).not.toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "Queue render" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const requestCall = api.calls.find((call) => call.method === "requestRender");
    expect(requestCall).toBeDefined();
    const requestInput = requestCall?.args[2] as {
      adapter: string;
      source_ref?: string;
      variants: Array<{ id: string; viewport: { width: number; height: number } }>;
    };
    expect(requestInput.adapter).toBe("static-html");
    expect(requestInput.source_ref).toBe("dev");
    expect(requestInput.variants.map((variant) => variant.id)).toEqual(["desktop", "tablet"]);
    expect(requestInput.variants[0]?.viewport).toMatchObject({ width: 1440, height: 900 });
    expect(requestInput.variants[1]?.viewport).toMatchObject({ width: 768, height: 1024 });
    expect(requestCall?.args[3]).toBe(3);
    expect(api.state.jobs[createdId]).toHaveLength(1);
    expect(api.state.jobs[createdId]?.[0]?.state).toBe("queued");
    await waitFor(() =>
      expect(document.querySelector('[data-render-job][data-job-state="queued"]')).not.toBeNull(),
    );
    expect(
      document.querySelector('[data-render-panel] [role="progressbar"]')?.getAttribute("aria-valuetext"),
    ).toBe("Waiting for a worker");
    expect(
      document.querySelector('[data-studio-notice="studio.render.requested"]')?.textContent,
    ).toBe("Render job queued");

    // Simulated infrastructure failure exposes typed error state and retry.
    const job = api.state.jobs[createdId]![0]!;
    const renderedStudy = api.state.studies[createdId]!;
    Object.assign(renderedStudy, { state: "brief_approved", status: "brief_ready", revision: renderedStudy.revision + 1 });
    Object.assign(api.state.rounds[createdId]!.find(r => r.id === job.round_id)!, {
      state: "failed", brief_snapshot: renderedStudy.brief,
    });
    api.state.jobs[createdId] = [
      {
        ...job,
        state: "failed",
        attempt: 1,
        infrastructure_attempts: 1,
        retryable: true,
        failure_class: "infrastructure",
        failure_code: "timeout",
        failure_message: "Render timed out after 180s",
      },
    ];
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(document.querySelector('[data-render-job][data-job-state="failed"]')).not.toBeNull(),
    );
    const failure = document.querySelector('[data-render-failure="true"]') as HTMLElement;
    expect(failure).not.toBeNull();
    expect(failure.textContent).toContain("infrastructure");
    expect(failure.textContent).toContain("timeout");
    expect(failure.textContent).toContain("Render timed out after 180s");
    expect(failure.textContent).toContain(
      "Infrastructure failure — does not consume task attempts.",
    );
    await user.click(within(failure).getByRole("button", { name: "Retry job" }));
    await waitFor(() =>
      expect(api.state.jobs[createdId]?.[0]?.state).toBe("queued"),
    );
    expect(api.state.jobs[createdId]?.[0]?.attempt).toBe(2);
    expect(
      api.calls.some((call) => call.method === "retryRender"),
    ).toBe(true);
    await waitFor(() =>
      expect(
        document.querySelector('[data-render-job][data-job-state="queued"]'),
      ).not.toBeNull(),
    );
    expect(
      document.querySelector('[data-studio-notice="studio.render.retried"]')?.textContent,
    ).toBe("Render job re-queued");

    // Non-retryable failure shows the honest terminal state without a retry action.
    api.state.jobs[createdId] = [
      {
        ...api.state.jobs[createdId]![0]!,
        state: "failed",
        retryable: false,
        failure_class: "task_attributable",
        failure_code: "build_failed",
        failure_message: "Build failed.",
      },
    ];
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(document.querySelector("[data-render-failure]")).not.toBeNull(),
    );
    const terminal = document.querySelector("[data-render-failure]") as HTMLElement;
    expect(within(terminal).getByText("This job cannot be retried.")).toBeInTheDocument();
    expect(within(terminal).queryByRole("button", { name: "Retry job" })).toBeNull();
    expect(terminal.textContent).toContain(
      "Task-attributable failure — check the project build or config.",
    );
    unmount();

    // Brief helpers round-trip plain-text constraints.
    const composed = composeBrief("Main brief", "One\ntwo");
    expect(composed).toBe("Main brief\n\nConstraints:\nOne\ntwo");
    expect(splitBriefConstraints(composed)).toEqual({
      brief: "Main brief",
      constraints: "One\ntwo",
    });
    expect(composeBrief("", "")).toBeNull();
  });
});

describe("Studio variant strip, viewport controls, compare grid and fullscreen", () => {
  it.each(["en", "cs"] as const)("accepts a custom preview width digit by digit (%s)", async (locale) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    await renderLoadedStudy(api, {}, { locale });
    const copy = catalogs[locale];
    const width = screen.getByRole("spinbutton", { name: copy["studio.viewport.widthLabel"] });
    const resize = screen.getByRole("separator", { name: copy["studio.viewport.resize"] });
    await user.clear(width);
    await user.keyboard("10");
    expect(width).toHaveFocus();
    expect(width).toHaveValue(10);
    expect(resize).toHaveAttribute("aria-valuenow", "1440");
    await user.keyboard("24");
    expect(width).toHaveValue(1024);
    expect(width).toBeValid();
    expect(screen.getByText("1024 × 900 px")).toBeVisible();
    await user.tab();
    expect(document.querySelector("[data-preview-viewport]")).toHaveStyle({ width: "1024px" });
    await user.clear(width);
    await user.tab();
    expect(width).toHaveValue(1024);
    await user.clear(width);
    await user.keyboard("99{Enter}");
    expect(width).toHaveFocus();
    expect(width).toHaveValue(240);
    expect(resize).toHaveAttribute("aria-valuenow", "240");
    await user.clear(width);
    await user.keyboard("9999{Tab}");
    expect(width).toHaveValue(7680);
    expect(resize).toHaveAttribute("aria-valuenow", "7680");
    expect(api.state.variants[STUDIO_STUDY_ID]?.[0]?.viewport.width).toBe(1440);
  });

  it("switches variants/previews/viewports with keyboard and geometry, opens fullscreen and restores focus on Esc", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const { unmount } = await renderLoadedStudy(api);

    // Variant strip rendered from server variants.
    const strip = document.querySelector("[data-variant-strip]") as HTMLElement;
    const options = within(strip).getAllByRole("option");
    expect(options).toHaveLength(2);
    const desktopOption = screen.getByRole("option", {
      name: "Select variant Desktop 1440",
    });
    const tabletOption = screen.getByRole("option", { name: "Select variant Tablet 768" });
    expect(desktopOption).toHaveAttribute("aria-selected", "true");
    expect(desktopOption).toHaveClass("focus-visible:ring-focus-ring");
    expect(desktopOption).toHaveClass("motion-reduce:transition-none");
    expect(desktopOption).toHaveAttribute("data-variant-state", "ready");

    const iframe = document.querySelector("iframe") as HTMLIFrameElement;
    expect(iframe).not.toBeNull();
    expect(iframe.getAttribute("title")).toBe("Preview of Desktop 1440");
    expect(iframe.getAttribute("src")).toBe(
      api.variantPreviewUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_A_ID,
      }),
    );
    const metadata = document.querySelector("[data-variant-metadata]") as HTMLElement;
    expect(metadata.textContent).toContain("playwright-web");
    expect(metadata.textContent).toContain("1.2.0");
    expect(metadata.textContent).toContain("abcdef123456");

    // Initial viewport uses the variant viewport with visible dimensions/geometry.
    let viewport = document.querySelector("[data-preview-viewport]") as HTMLElement;
    expect(viewport).toHaveAttribute("data-preview-width", "1440");
    expect(viewport).toHaveAttribute("data-preview-height", "900");
    expect(viewport).toHaveAttribute("data-viewport-preset", "variant");
    expect(viewport.style.width).toBe("1440px");
    expect(viewport.style.height).toBe("900px");
    expect(screen.getByText("1440 × 900 px")).toBeInTheDocument();

    // Arrow key variant navigation updates selection and preview URL.
    desktopOption.focus();
    await user.keyboard("{ArrowRight}");
    await waitFor(() =>
      expect(tabletOption).toHaveAttribute("aria-selected", "true"),
    );
    expect(desktopOption).toHaveAttribute("aria-selected", "false");
    await waitFor(() =>
      expect(document.querySelector("iframe")?.getAttribute("title")).toBe(
        "Preview of Tablet 768",
      ),
    );
    expect(document.querySelector("iframe")?.getAttribute("src")).toBe(
      api.variantPreviewUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_B_ID,
      }),
    );
    // Variant preset follows the selected variant's viewport.
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-preview-width",
        "768",
      ),
    );
    // Enter/Space select through the same handler.
    desktopOption.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(desktopOption).toHaveAttribute("aria-selected", "true"));

    // Viewport presets (radiogroup) + keyboard arrow selection.
    const desktopPreset = screen.getByRole("radio", { name: "Desktop" });
    const tabletPreset = screen.getByRole("radio", { name: "Tablet" });
    const phonePreset = screen.getByRole("radio", { name: "Phone" });
    const variantPreset = screen.getByRole("radio", { name: "Variant" });
    await user.click(phonePreset);
    viewport = document.querySelector("[data-preview-viewport]") as HTMLElement;
    expect(phonePreset).toHaveAttribute("aria-checked", "true");
    expect(viewport).toHaveAttribute("data-viewport-preset", "phone");
    expect(viewport.style.width).toBe("390px");
    expect(viewport.style.height).toBe("844px");
    expect(screen.getByText("390 × 844 px")).toBeInTheDocument();
    desktopPreset.focus();
    await user.keyboard("{ArrowRight}");
    await waitFor(() => expect(tabletPreset).toHaveAttribute("aria-checked", "true"));
    expect(screen.getByText("768 × 1024 px")).toBeInTheDocument();
    await user.click(variantPreset);
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-viewport-preset",
        "variant",
      ),
    );
    expect(screen.getByText("1440 × 900 px")).toBeInTheDocument();

    // Custom width input and keyboard resizer geometry.
    const widthInput = screen.getByLabelText("Custom width") as HTMLInputElement;
    fireEvent.change(widthInput, { target: { value: "1024" } });
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-preview-width",
        "1024",
      ),
    );
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
      "data-viewport-preset",
      "custom",
    );
    expect(screen.getByText("1024 × 900 px")).toBeInTheDocument();
    const resizer = screen.getByRole("separator", { name: "Resize preview width" });
    expect(resizer).toHaveAttribute("aria-valuenow", "1024");
    expect(resizer).toHaveAttribute("aria-valuemin", "240");
    expect(resizer).toHaveAttribute("aria-valuemax", "7680");
    expect(resizer).toHaveClass("focus-visible:ring-focus-ring");
    resizer.focus();
    expect(resizer).toHaveFocus();
    await user.keyboard("{ArrowRight}");
    expect(resizer).toHaveAttribute("aria-valuenow", "1044");
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(resizer).toHaveAttribute("aria-valuenow", "944");
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
      "data-preview-width",
      "944",
    );

    // Zoom select scales the preview viewport wrapper geometry.
    await user.selectOptions(screen.getByLabelText("Zoom"), "50");
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute("data-zoom", "50");
    const wrap = document.querySelector("[data-preview-frame-wrap]") as HTMLElement;
    expect(wrap.style.width).toBe("472px");
    expect(
      (document.querySelector("[data-preview-viewport]") as HTMLElement).style.transform,
    ).toContain("scale(0.5)");
    await user.selectOptions(screen.getByLabelText("Zoom"), "fit");

    // Compare grid shows all variants and clicking a card selects it.
    await user.click(screen.getByRole("button", { name: "Compare grid" }));
    const grid = document.querySelector("[data-compare-grid]") as HTMLElement;
    expect(grid).not.toBeNull();
    expect(document.querySelectorAll("[data-compare-card]")).toHaveLength(2);
    const tabletCardButton = within(
      document.querySelector(`[data-compare-card="${STUDIO_VARIANT_B_ID}"]`) as HTMLElement,
    ).getByRole("button", { name: "Select variant Tablet 768" });
    await user.click(tabletCardButton);
    expect(
      document.querySelector(`[data-compare-card="${STUDIO_VARIANT_B_ID}"]`),
    ).toHaveAttribute("data-selected", "true");
    expect(screen.getByRole("option", { name: "Select variant Tablet 768" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await user.click(screen.getByRole("button", { name: "Single" }));

    // Fullscreen compare dialog opens, traps modal content, closes on Esc and restores focus.
    const fullscreenTrigger = document.querySelector(
      "[data-fullscreen-trigger]",
    ) as HTMLButtonElement;
    await user.click(fullscreenTrigger);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-studio-fullscreen", "true");
    expect(within(dialog).getAllByText("Fullscreen preview — Tablet 768").length).toBeGreaterThan(0);
    expect(
      within(dialog.querySelector("[data-variant-strip]") as HTMLElement).getAllByRole("option"),
    ).toHaveLength(2);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(fullscreenTrigger).toHaveFocus());

    // Explicit exit button also closes the fullscreen dialog.
    await user.click(fullscreenTrigger);
    const reopened = await screen.findByRole("dialog");
    await user.click(within(reopened).getByRole("button", { name: "Exit fullscreen (Esc)" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    unmount();
  });
});

describe("Studio comments and history timeline", () => {
  it("adds plain-text comments attached to the selected round/variant, escapes XSS and shows decision history", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      comments: [makeComment({ body: "Existing <b>plain</b> note" })],
      decisions: [
        makeDecision({ decision: "approve_brief", feedback: "Good brief <script>alert(1)</script>" }),
      ],
    });
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Comments" }));

    // Existing comment is rendered as literal text, never HTML.
    const existingComment = document.querySelector("[data-comment-id]") as HTMLElement;
    expect(within(existingComment).getByText("Existing <b>plain</b> note")).toBeInTheDocument();
    expect(document.querySelector("[data-comment-id] b")).toBeNull();
    // History timeline contains the brief decision and existing comment.
    const timeline = document.querySelector("[data-history-timeline]") as HTMLElement;
    expect(timeline.querySelectorAll("[data-timeline-item]")).toHaveLength(2);
    expect(timeline.textContent).toContain("Good brief <script>alert(1)</script>");
    expect(timeline.querySelector("script")).toBeNull();
    expect(timeline.textContent).toContain("Human session");

    const textarea = screen.getByLabelText("Write a plain-text comment…");
    await user.type(textarea, 'Check totals <img src=x onerror="alert(1)">');
    await user.click(screen.getByRole("button", { name: "Add comment" }));
    await waitFor(() => expect(api.state.comments[STUDIO_STUDY_ID]).toHaveLength(2));
    const created = api.state.comments[STUDIO_STUDY_ID]![0]!;
    expect(created.body).toBe('Check totals <img src=x onerror="alert(1)">');
    expect(created.round_id).toBe(STUDIO_ROUND1_ID);
    expect(created.variant_id).toBe(STUDIO_VARIANT_A_ID);
    expect(created.author_account_id).toBe(api.state.session.account.id);
    const commentItems = document.querySelectorAll("[data-comment-id]");
    expect(
      Array.from(commentItems).some((item) =>
        item.textContent?.includes('Check totals <img src=x onerror="alert(1)">'),
      ),
    ).toBe(true);
    await waitFor(() =>
      expect(document.querySelector("[data-timeline-item]")?.textContent).toContain(
        'Check totals <img src=x onerror="alert(1)">',
      ),
    );
    expect(document.querySelector('img[src="x"]')).toBeNull();
    expect(document.querySelectorAll("script")).toHaveLength(0);
    expect(document.querySelector('[data-studio-notice="studio.comments.added"]')).not.toBeNull();
  });

  it("shows an optimistic pending comment and rolls back with a draft restore on failure", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    let rejectRequest: ((error: unknown) => void) | undefined;
    api.createComment = vi.fn(
      () =>
        new Promise<never>((_resolve, reject) => {
          rejectRequest = reject;
        }),
    );
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Comments" }));
    const textarea = screen.getByLabelText("Write a plain-text comment…") as HTMLTextAreaElement;
    await user.type(textarea, "Will fail to save");
    await user.click(screen.getByRole("button", { name: "Add comment" }));
    const pending = document.querySelector('[data-comment-pending="true"]') as HTMLElement;
    expect(pending).not.toBeNull();
    expect(pending.textContent).toContain("Sending…");
    expect(pending.textContent).toContain("Will fail to save");
    expect(textarea.value).toBe("");
    rejectRequest?.(new StudioApiError(500, { code: "internal_error", message: "boom" }));
    await waitFor(() =>
      expect(document.querySelector('[data-comment-pending="true"]')).toBeNull(),
    );
    expect(textarea.value).toBe("Will fail to save");
    expect(
      await screen.findByText(/Could not add the comment\. The draft was restored\./),
    ).toBeInTheDocument();
    expect(api.state.comments[STUDIO_STUDY_ID]).toHaveLength(0);
  });
});

describe("Studio visual proof slot seam", () => {
  it("shows the clean P5-06 handoff seam with the linked task link when no compare component is passed", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const openTask = vi.fn();
    await renderLoadedStudy(api, { openTask });
    await user.click(screen.getByRole("tab", { name: "Proof" }));
    const seam = document.querySelector('[data-proof-compare="handoff-seam"]') as HTMLElement;
    expect(seam).not.toBeNull();
    expect(seam.getAttribute("data-proof-task")).toBe("");
    expect(seam.textContent).toContain(
      "Visual proof comparison (P5-06) is not mounted in this build.",
    );
    expect(seam.textContent).toContain("No task is linked to this study yet.");
    expect(within(seam).queryByRole("button", { name: "Open task" })).toBeNull();
    expect(openTask).not.toHaveBeenCalled();
  });

  it("mounts an injected P5-06 VisualProofCompare component with project/task/variant/handoff context", async () => {
    const user = userEvent.setup();
    const handoff = makeHandoff();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "approved",
        status: "approved",
        selected_variant_id: STUDIO_VARIANT_A_ID,
      }),
      variants: [
        makeVariant({ state: "approved", status: "approved" }),
        makeSecondVariant({ state: "superseded", status: "rejected" }),
      ],
      handoff,
    });
    const FakeCompare = (ctx: {
      projectId: string;
      studyId: string;
      taskId?: string;
      variantId?: string;
      implementationTaskId?: string;
      locale: string;
    }) => (
      <div data-fake-proof="true">{`${ctx.projectId}|${ctx.studyId}|${ctx.taskId}|${ctx.variantId}|${ctx.implementationTaskId}|${ctx.locale}`}</div>
    );
    render(
      <StudioModule
        api={api}
        locale="cs"
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(api)}
        visualProofCompare={FakeCompare}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await user.click(screen.getByRole("tab", { name: "Důkaz" }));
    const injected = document.querySelector('[data-proof-compare="injected"]') as HTMLElement;
    expect(injected).not.toBeNull();
    expect(document.querySelector("[data-fake-proof]")?.textContent).toBe(
      `${STUDIO_PROJECT_ID}|${STUDIO_STUDY_ID}|${handoff.handoff.implementation_task_id}|${STUDIO_VARIANT_A_ID}|${handoff.handoff.implementation_task_id}|cs`,
    );
  });

  it("supports a render-function visual proof slot", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    render(
      <StudioModule
        api={api}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(api)}
        visualProofSlot={(ctx) => <div data-slot-proof="true">{ctx.studyId}</div>}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await user.click(screen.getByRole("tab", { name: "Proof" }));
    expect(document.querySelector('[data-proof-compare="slot"]')).not.toBeNull();
    expect(document.querySelector("[data-slot-proof]")?.textContent).toBe(STUDIO_STUDY_ID);
  });
});

describe("Studio EN/CS catalogs, locale formatting and bootstrap states", () => {
  it("keeps EN/CS catalogs complete and renders Czech labels", async () => {
    const enKeys = Object.keys(catalogs.en).sort();
    const csKeys = Object.keys(catalogs.cs).sort();
    expect(csKeys).toEqual(enKeys);
    for (const key of enKeys) {
      expect(catalogs.en[key as keyof typeof catalogs.en].trim().length).toBeGreaterThan(0);
      expect(catalogs.cs[key as keyof typeof catalogs.cs].trim().length).toBeGreaterThan(0);
    }
    expect(catalogs.cs["studio.tabs.brief"]).toBe("Zadání");
    expect(catalogs.en["studio.tabs.brief"]).toBe("Brief");
    const cs = createStudioI18n("cs");
    const en = createStudioI18n("en");
    expect(cs.t("studio.studies.new")).toBe("Nová studie");
    expect(en.t("studio.studies.new")).toBe("New study");
    expect(cs.formatDate("2026-12-15T12:30:00.000Z")).not.toBe(
      en.formatDate("2026-12-15T12:30:00.000Z"),
    );
    expect(formatDateTime("en", undefined)).toBe("—");

    const user = userEvent.setup();
    const api = createFakeStudioApi();
    render(
      <StudioModule
        api={api}
        locale="cs"
        runtime={runtimeFor(api)}
        initialStudyId={STUDIO_STUDY_ID}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zpět na studie" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Zadání" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Vykreslení" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Komentáře" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Rozhodnutí" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Důkaz" })).toBeInTheDocument();
    expect(screen.getByText("Zpět na studie")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Rozhodnutí" }));
    expect(screen.getByText("Pouze lidé")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Schválit variantu" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zamítnout variantu" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve variant" })).toBeNull();
    // Czech labels fit in compact controls without raw colors.
    expect(screen.getByRole("button", { name: "Schválit variantu" })).toHaveClass(
      "focus-visible:ring-focus-ring",
    );
  });

  it("handles bootstrap loading, offline/revoked errors, empty projects/studies and detail retry", async () => {
    const user = userEvent.setup();

    // Bootstrap loading then success (no injected runtime).
    const api = createFakeStudioApi();
    let resolveSession: ((value: StudioSessionView) => void) | undefined;
    const originalGetSession = api.getSession.bind(api);
    api.getSession = vi.fn(
      () =>
        new Promise<StudioSessionView>((resolve) => {
          resolveSession = resolve;
        }),
    );
    const first = render(<StudioModule api={api} />);
    expect(await screen.findByText("Loading Atrium Design…")).toBeInTheDocument();
    resolveSession?.(await originalGetSession());
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    first.unmount();

    // Bootstrap offline error with retry recovery.
    const offlineApi = createFakeStudioApi();
    offlineApi.sessionError = new StudioApiError(0, { code: "network_error", message: "down" });
    const second = render(<StudioModule api={offlineApi} />);
    const offline = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(offline.textContent).toContain("Offline");
    expect(offline.textContent).toContain("The Atrium server is unreachable.");
    offlineApi.sessionError = null;
    await user.click(within(offline).getByRole("button", { name: "Retry" }));
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    second.unmount();

    // Revoked session.
    const revokedApi = createFakeStudioApi();
    revokedApi.sessionError = new StudioApiError(401, {
      code: "session_expired",
      message: "Session expired.",
    });
    const third = render(<StudioModule api={revokedApi} />);
    const revoked = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="revoked"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(revoked.textContent).toContain("Access revoked");
    third.unmount();

    // Empty projects state.
    const emptyApi = createFakeStudioApi();
    const fourth = render(
      <StudioModule
        api={emptyApi}
        runtime={{ session: emptyApi.state.session, projects: [] }}
      />,
    );
    const emptyProjects = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="empty"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(emptyProjects.textContent).toContain("No projects available yet.");
    fourth.unmount();

    // Empty studies list.
    const emptyStudies = createFakeStudioApi();
    for (const id of Object.keys(emptyStudies.state.studies)) {
      delete emptyStudies.state.studies[id];
    }
    const fifth = render(
      <StudioModule api={emptyStudies} runtime={runtimeFor(emptyStudies)} />,
    );
    expect(await screen.findByText("No design studies yet.")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "New study" }).length).toBeGreaterThan(0);
    fifth.unmount();

    // Studies list offline error and retry.
    const listError = createFakeStudioApi();
    listError.failNext.listStudies = new StudioApiError(0, {
      code: "network_error",
      message: "offline",
    });
    const sixth = render(<StudioModule api={listError} runtime={runtimeFor(listError)} />);
    const listOffline = await waitFor(() => {
      const node = document.querySelector('[data-studies-state="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    await user.click(within(listOffline).getByRole("button", { name: "Retry" }));
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    sixth.unmount();

    // Detail load failure panel with retry.
    const detailError = createFakeStudioApi();
    detailError.failNext.getStudy = new StudioApiError(0, {
      code: "network_error",
      message: "offline",
    });
    render(
      <StudioModule
        api={detailError}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(detailError)}
      />,
    );
    const detailOffline = await waitFor(() => {
      const node = document.querySelector('[data-study-detail="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    await user.click(within(detailOffline).getByRole("button", { name: "Retry" }));
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
  });
});

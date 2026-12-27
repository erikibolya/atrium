import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  StudioApiError,
  StudioModule,
  deriveStudioPermissions,
  type StudioProjectView,
  type StudioRealtimeEvent,
  type StudioSessionView,
} from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeHandoff,
  makeJob,
  makeRound,
  makeSecondVariant,
  makeStudioProject,
  makeStudioSession,
  makeStudy,
  makeVariant,
  type FakeStudioApi,
} from "./p6_04_fakes";

function renderStudy(
  api: FakeStudioApi,
  options: {
    runtime?: Record<string, unknown>;
    locale?: "en" | "cs";
  } = {},
) {
  const result = render(
    <StudioModule
      api={api}
      initialStudyId={STUDIO_STUDY_ID}
      locale={options.locale ?? "en"}
      runtime={{
        session: api.state.session,
        projects: api.state.projects,
        ...(options.runtime ?? {}),
      }}
    />,
  );
  return result;
}

async function openDecisionTab(user: ReturnType<typeof userEvent.setup>) {
  await waitFor(() =>
    expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
  );
  await user.click(screen.getByRole("tab", { name: "Decision" }));
  expect(document.querySelector('[data-decision-panel="true"]')).not.toBeNull();
}

function renderWithEvents(api: FakeStudioApi) {
  const listeners = new Set<(event: StudioRealtimeEvent) => void>();
  const subscribeEvents = (listener: (event: StudioRealtimeEvent) => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };
  renderStudy(api, { runtime: { subscribeEvents } });
  return async (type: string, taskId?: string) => {
    await act(async () => {
      for (const listener of listeners) {
        listener({ type, project_id: STUDIO_PROJECT_ID, ...(taskId
          ? { resource: { kind: "task", id: taskId }, payload: { to_status: "ready" } }
          : { payload: { study_id: STUDIO_STUDY_ID } }) });
      }
    });
  };
}

describe("Studio decisions, handoff and human-only gating", () => {
  it("keeps the active study and unsent feedback across permission and project refreshes", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeStudioApi();
    const session = makeStudioSession();
    const view = (readOnly: boolean) => <StudioModule api={api} locale="en" runtime={{
      session: { ...session, principal: { ...session.principal, read_only: readOnly } },
      projects: api.state.projects.map(project => ({ ...project })),
    }} />;
    const page = render(view(false));
    await user.click(await screen.findByText("Checkout redesign"));
    await openDecisionTab(user);
    await user.click(screen.getByRole("button", { name: "Reject variant" }));
    await user.type(await screen.findByLabelText("Feedback"), "Keep the totals visible");
    page.rerender(view(true));
    expect(screen.getByLabelText("Feedback")).toHaveValue("Keep the totals visible");
    expect(screen.getByRole("button", { name: "Confirm decision" })).toBeDisabled();
    expect(api.state.decisions[STUDIO_STUDY_ID] ?? []).toHaveLength(0);
    page.rerender(view(false));
    expect(screen.getByLabelText("Feedback")).toHaveValue("Keep the totals visible");
    await user.click(screen.getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]?.feedback).toBe("Keep the totals visible"));
    expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible();
  });

  it.each([
    ["en", "Decision", "Implementation handoff", "Approve variant", "Confirm decision",
      "It waits in Backlog if references or approvals are missing.", "Implementation task status: Queued"],
    ["cs", "Rozhodnutí", "Předání implementace", "Schválit variantu", "Potvrdit rozhodnutí",
      "Pokud chybí podklady nebo souhlas, úkol počká v Backlogu.", "Stav implementačního úkolu: Ve frontě"],
  ] as const)("explains when a handoff stays in Backlog before confirming a ready task (%s)",
    async (locale, tab, section, approve, confirm, condition, queued) => {
      const user = userEvent.setup({ delay: null });
      const api = createFakeStudioApi();
      renderStudy(api, { locale });
      await user.click(await screen.findByRole("tab", { name: tab }));
      const handoff = screen.getByRole("region", { name: section });
      expect(handoff).toHaveTextContent(condition);
      await user.click(screen.getByRole("button", { name: approve }));
      await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: confirm }));
      expect(await screen.findByText(queued)).toBeVisible();
      expect(handoff).not.toHaveTextContent(condition);
      expect(api.state.handoffs[STUDIO_STUDY_ID]?.implementation_task.status).toBe("ready");
    });

  it.each([
    ["Edit brief", "Save brief"],
    ["Approve brief", "Approve brief"],
    ["Request revision", "Confirm decision"],
  ])("holds %s open without submitting against someone else's new brief", async (action, submit) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "draft", status: "draft", revision: 2, brief: "Original text",
        brief_approved_at: undefined, brief_approved_by: undefined }),
      rounds: [makeRound({ state: "draft" })], variants: [],
    });
    const emit = renderWithEvents(api);
    await user.click(await screen.findByRole("button", { name: action }));
    const dialog = within(await screen.findByRole("dialog"));
    if (action === "Edit brief") await user.type(dialog.getByLabelText("Brief"), " plus notes");
    if (action === "Request revision") await user.type(dialog.getByLabelText("Feedback"), "Keep my feedback");
    Object.assign(api.state.studies[STUDIO_STUDY_ID]!, { revision: 3, brief: "Edited elsewhere" });
    await emit("design.study_updated");
    const confirm = dialog.getByRole("button", { name: submit });
    await user.click(confirm);
    expect(api.state.studies[STUDIO_STUDY_ID]).toMatchObject({
      state: "draft", revision: 3, brief: "Edited elsewhere",
    });
    expect(api.state.decisions[STUDIO_STUDY_ID]).toHaveLength(0);
    expect(confirm).toBeDisabled();
    expect(dialog.getByRole("alert")).toHaveTextContent(/changed/i);
    if (action === "Edit brief") expect(dialog.getByLabelText("Brief")).toHaveValue("Original text plus notes");
    if (action === "Request revision") expect(dialog.getByLabelText("Feedback")).toHaveValue("Keep my feedback");
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByText("Edited elsewhere")).toBeVisible();
  });

  it.each(["study", "variant", "rebuild"])("requires a fresh decision after a %s change", async (change) => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({ variants: [makeVariant({ revision: 1 })] });
    const emit = renderWithEvents(api);
    await openDecisionTab(user);
    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    const dialog = within(await screen.findByRole("dialog"));
    if (change === "study") api.state.studies[STUDIO_STUDY_ID]!.revision++;
    if (change === "variant") api.state.variants[STUDIO_STUDY_ID]![0]!.revision = 2;
    if (change === "rebuild") api.state.jobs[STUDIO_STUDY_ID] = [makeJob({ state: "running" })];
    await emit(change === "study" ? "design.study_updated" :
      change === "variant" ? "preview.rebuild.succeeded" : "preview.rebuild.dispatched");
    const confirm = dialog.getByRole("button", { name: "Confirm decision" });
    await user.click(confirm);
    expect(api.state.handoffs[STUDIO_STUDY_ID]).toBeNull();
    expect(api.state.decisions[STUDIO_STUDY_ID]).toHaveLength(0);
    expect(confirm).toBeDisabled();
    expect(dialog.getByRole("alert")).toHaveTextContent(/changed|rebuild/i);
    await user.click(dialog.getByRole("button", { name: "Cancel" }));
    if (change === "rebuild") {
      expect(screen.getByRole("button", { name: "Approve variant" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "Reject variant" })).toBeDisabled();
      await user.click(screen.getByRole("tab", { name: "Brief" }));
      expect(screen.getByRole("button", { name: "Request revision" })).toBeDisabled();
      return;
    }
    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Confirm decision" }));
    expect(await within(document.querySelector<HTMLElement>("[data-handoff-result]")!)
      .findByText("Implementation task created")).toBeVisible();
    const call = api.calls.find(item => item.method === "createVariantDecision")!;
    expect(call.args[3]).toMatchObject({ expected_variant_revision: change === "variant" ? 2 : 1 });
    expect(call.args[4]).toBe(change === "study" ? 6 : 5);
    expect(api.state.decisions[STUDIO_STUDY_ID]).toHaveLength(1);
  });

  it("only offers decisions in the active round", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({ active_round_id: "next" }),
      rounds: [makeRound(), makeRound({ id: "next", round_number: 2 })],
      variants: [makeVariant(), makeSecondVariant({ round_id: "next" })],
    });
    renderStudy(api);
    await user.selectOptions(await screen.findByLabelText("Round"), makeRound().id);
    await openDecisionTab(user);
    expect(within(document.querySelector<HTMLElement>("[data-decision-panel]")!).getByText("Desktop 1440")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Approve variant" })).toBeNull();
    expect(api.state.handoffs[STUDIO_STUDY_ID]).toBeNull();
  });

  it("approves a variant with typed confirmation, creates an implementation task and shows its link", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const openTask = vi.fn();
    renderStudy(api, { runtime: { openTask } });
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );

    // Select the tablet variant in the variant strip (keyboard/click selection).
    await user.click(screen.getByRole("option", { name: "Select variant Tablet 768" }));
    await openDecisionTab(user);
    expect(within(document.querySelector("[data-decision-panel]") as HTMLElement).getByText("Tablet 768")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Approve variant “Tablet 768”?")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "No merge is triggered; design branches and tasks never automerge.",
      ),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(/Work starts only when the references are available and any required task approval is recorded/),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox")).toBeNull();
    // Nothing is handed off before the explicit human confirmation.
    expect(api.state.handoffs[STUDIO_STUDY_ID]).toBeNull();

    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    // Persisted state: approval, superseded sibling, decision record and handoff task.
    const study = api.state.studies[STUDIO_STUDY_ID]!;
    expect(study.state).toBe("approved");
    expect(study.selected_variant_id).toBe(STUDIO_VARIANT_B_ID);
    const variants = api.state.variants[STUDIO_STUDY_ID]!;
    expect(variants.find((item) => item.id === STUDIO_VARIANT_B_ID)?.state).toBe("approved");
    expect(variants.find((item) => item.id === STUDIO_VARIANT_A_ID)?.state).toBe("superseded");
    expect(api.state.decisions[STUDIO_STUDY_ID]).toHaveLength(1);
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "approve_variant",
      variant_id: STUDIO_VARIANT_B_ID,
      decided_via: "session",
    });
    const handoff = api.state.handoffs[STUDIO_STUDY_ID];
    expect(handoff).not.toBeNull();
    expect(handoff?.implementation_task.title).toContain("Tablet 768");
    expect(handoff?.implementation_task.status).toBe("ready");

    // Rendered link to the created/queued Implementation task and notice.
    const result = await waitFor(() => {
      const node = document.querySelector('[data-handoff-result="true"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(within(result).getByText("Implementation task created")).toBeInTheDocument();
    expect(
      within(result).getByText(`Task: ${handoff?.implementation_task.title}`),
    ).toBeInTheDocument();
    expect(result.querySelector("[data-handoff-task-id]")?.getAttribute("data-handoff-task-id")).toBe(
      handoff?.implementation_task.id,
    );
    expect(
      result.querySelector("[data-handoff-task-status]")?.getAttribute("data-handoff-task-status"),
    ).toBe("ready");
    expect(within(result).getByText("Implementation task status: Queued")).toBeInTheDocument();
    expect(
      result.querySelector("[data-handoff-open-task]")?.getAttribute("data-deep-link"),
    ).toContain(`window=hub`);
    expect(
      result.querySelector("[data-handoff-open-task]")?.getAttribute("data-deep-link"),
    ).toContain(`task_id=${handoff?.implementation_task.id}`);
    const deepLink = within(result).getByRole("link", { name: "Task link" });
    expect(deepLink).toHaveAttribute(
      "href",
      `atrium://open?window=hub&project_id=${STUDIO_PROJECT_ID}&task_id=${handoff?.implementation_task.id}`,
    );
    expect(
      document.querySelector('[data-studio-notice="studio.decision.handoffCreated"]'),
    ).not.toBeNull();
    const openTaskButton = within(result).getByRole("button", { name: "Open task" });
    await user.click(openTaskButton);
    expect(openTask).toHaveBeenCalledWith(
      handoff?.implementation_task.id,
      STUDIO_PROJECT_ID,
    );
    // No automerge path is ever exposed as an action.
    expect(screen.queryByRole("button", { name: /merge/i })).toBeNull();
    expect(
      document.querySelector('[data-decision-history="true"]')?.textContent,
    ).toContain("Variant approved");
  });

  it("requires explicit human confirmation before approval creates and queues the implementation task", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    renderStudy(api);
    await openDecisionTab(user);

    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    const dialog = await screen.findByRole("dialog");
    expect(api.state.handoffs[STUDIO_STUDY_ID]).toBeNull();
    // Cancelling the confirmation leaves the study unapproved with no handoff task.
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("variants_ready");
    expect(api.state.handoffs[STUDIO_STUDY_ID]).toBeNull();
    expect(api.calls.some((call) => call.method === "createVariantDecision")).toBe(false);

    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    const confirmed = await screen.findByRole("dialog");
    await user.click(within(confirmed).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("approved");
    const handoff = api.state.handoffs[STUDIO_STUDY_ID];
    expect(handoff).not.toBeNull();
    expect(handoff?.implementation_task.status).toBe("ready");
    const result = await waitFor(() => {
      const node = document.querySelector('[data-handoff-result="true"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(within(result).getByText("Implementation task created")).toBeInTheDocument();
    expect(within(result).queryByRole("button", { name: /merge/i })).toBeNull();
  });

  it("requires feedback for reject and request-revision before calling the API", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    renderStudy(api);
    await openDecisionTab(user);

    // Reject requires a reason.
    await user.click(screen.getByRole("button", { name: "Reject variant" }));
    let dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Reject variant “Desktop 1440”?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    expect(await within(dialog).findByText("Feedback is required.")).toBeInTheDocument();
    expect(api.calls.filter((call) => call.method === "createVariantDecision")).toHaveLength(0);
    await user.type(within(dialog).getByLabelText("Feedback"), "Totals still overlap on mobile.");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(api.state.variants[STUDIO_STUDY_ID]?.find((v) => v.id === STUDIO_VARIANT_A_ID)?.state).toBe(
      "rejected",
    );
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "reject_variant",
      variant_id: STUDIO_VARIANT_A_ID,
      feedback: "Totals still overlap on mobile.",
    });
    expect(
      document.querySelector('[data-studio-notice="studio.decision.rejected"]'),
    ).not.toBeNull();
    // Other ready variant keeps the study open for a decision.
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("variants_ready");

    // Request revision requires feedback and creates the next round.
    await user.click(screen.getByRole("button", { name: "Request revision" }));
    dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    expect(await within(dialog).findByText("Feedback is required.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Feedback"), "Try a denser totals table.");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    const study = api.state.studies[STUDIO_STUDY_ID]!;
    expect(study.state).toBe("revision_requested");
    const rounds = api.state.rounds[STUDIO_STUDY_ID]!;
    expect(rounds).toHaveLength(2);
    expect(rounds[0]?.state).toBe("superseded");
    expect(rounds[1]?.round_number).toBe(2);
    expect(study.active_round_id).toBe(rounds[1]?.id);
    expect(
      api.state.variants[STUDIO_STUDY_ID]?.every(
        (variant) => variant.state === "superseded" || variant.state === "rejected",
      ),
    ).toBe(true);
    expect(
      api.state.variants[STUDIO_STUDY_ID]?.find((v) => v.id === STUDIO_VARIANT_B_ID)?.state,
    ).toBe("superseded");
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "request_revision",
      feedback: "Try a denser totals table.",
    });
    // Round selector follows the new active round and the empty variant stage is honest.
    const roundSelect = screen.getByLabelText("Round") as HTMLSelectElement;
    expect(roundSelect.value).toBe(rounds[1]?.id);
    await waitFor(() =>
      expect(document.querySelector('[data-variant-stage="empty"]')).not.toBeNull(),
    );
  });

  it("surfaces a handoff load failure after approval and lets the human retry", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    renderStudy(api);
    await openDecisionTab(user);
    api.failNext.getHandoff = new StudioApiError(0, {
      code: "network_error",
      message: "Network request failed.",
      retryable: true,
    });
    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    // Decision persisted and the server created the handoff; the UI shows a retryable error.
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("approved");
    expect(api.state.decisions[STUDIO_STUDY_ID]).toHaveLength(1);
    const handoffError = await waitFor(() => {
      const node = document.querySelector('[data-handoff-error="true"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(within(handoffError).getByText(/Could not create the implementation task/)).toBeInTheDocument();

    await user.click(within(handoffError).getByRole("button", { name: "Retry handoff" }));
    await waitFor(() =>
      expect(document.querySelector('[data-handoff-result="true"]')).not.toBeNull(),
    );
    expect(api.state.handoffs[STUDIO_STUDY_ID]).not.toBeNull();
  });

  it("keeps task approval separate from design approval and refreshes the linked task status", async () => {
    const user = userEvent.setup();
    const handoff = makeHandoff();
    handoff.implementation_task.status = "backlog";
    handoff.implementation_task.pending_approver_id = "approver";
    const api = createFakeStudioApi({
      study: makeStudy({ state: "approved", status: "approved", selected_variant_id: STUDIO_VARIANT_A_ID }),
      variants: [makeVariant({ state: "approved", status: "approved" })],
      handoff,
    });
    const emit = renderWithEvents(api);
    await openDecisionTab(user);
    const result = within(document.querySelector<HTMLElement>("[data-handoff-result]")!);
    expect(result.getByText("Implementation task status: Backlog")).toBeVisible();
    expect(result.getByText(/waiting for the designated approver/i)).toBeVisible();
    const task = api.state.handoffs[STUDIO_STUDY_ID]!.implementation_task;
    delete task.pending_approver_id;
    task.status = "ready";
    task.revision++;
    await emit("task.status_changed", "another-task");
    expect(result.getByText("Implementation task status: Backlog")).toBeVisible();
    await emit("task.status_changed", task.id);
    expect(await result.findByText("Implementation task status: Queued")).toBeVisible();
    expect(result.queryByText(/waiting for the designated approver/i)).toBeNull();
    expect(api.state.handoffs[STUDIO_STUDY_ID]!.handoff.id).toBe(handoff.handoff.id);
    expect(api.calls.some(call => call.method === "createHandoff")).toBe(false);
  });

  it("tracks lost and restored files without changing the decision, study revision or linked task", async () => {
    const user = userEvent.setup();
    const handoff = makeHandoff();
    const api = createFakeStudioApi({
      study: makeStudy({ state: "approved", status: "approved", selected_variant_id: STUDIO_VARIANT_A_ID }),
      variants: [makeVariant({ state: "approved", status: "approved" })],
      handoff,
    });
    const emit = renderWithEvents(api);
    await openDecisionTab(user);
    const entry = api.state.handoffs[STUDIO_STUDY_ID]!;
    const revision = api.state.studies[STUDIO_STUDY_ID]!.revision;
    for (const pending of [true, false]) {
      entry.handoff.pending_rebuild = pending;
      await emit(pending ? "design.handoff_pending_rebuild" : "design.handoff_restored");
      await waitFor(() => expect(document.querySelector("[data-handoff-result]"))
        .toHaveAttribute("data-handoff-pending-rebuild", String(pending)));
      const warning = screen.queryByText(/need a rebuild\/recovery/);
      if (pending) expect(warning).toBeVisible();
      else expect(warning).toBeNull();
    }
    expect(api.state.studies[STUDIO_STUDY_ID]!.revision).toBe(revision);
    expect(entry.implementation_task.id).toBe(handoff.implementation_task.id);
    expect(api.calls.some(call => call.method === "createHandoff")).toBe(false);
  });

  it("shows an existing handoff with its task link and pending-rebuild warning", async () => {
    const user = userEvent.setup();
    const handoff = makeHandoff({}, { pending_rebuild: true });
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
    const openTask = vi.fn();
    renderStudy(api, { runtime: { openTask } });
    await openDecisionTab(user);
    const result = document.querySelector('[data-handoff-result="true"]') as HTMLElement;
    expect(result).not.toBeNull();
    expect(result).toHaveAttribute("data-handoff-pending-rebuild", "true");
    expect(within(result).getByText(/need a rebuild\/recovery/)).toBeInTheDocument();
    await user.click(within(result).getByRole("button", { name: "Open task" }));
    expect(openTask).toHaveBeenCalledWith(handoff.implementation_task.id, STUDIO_PROJECT_ID);
  });

  it("approves a design brief with typed consequences and persists the human approval", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "draft",
        status: "draft",
        revision: 2,
        brief: "Clarify order totals and simplify the payment step.",
        brief_approved_by: undefined,
        brief_approved_at: undefined,
      }),
      rounds: [makeRound({ state: "draft" })],
      variants: [],
    });
    renderStudy(api);
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(screen.queryByRole("button", { name: "Render variants" })).toBeNull();
    const approveButton = screen.getByRole("button", { name: "Approve brief" });
    await user.click(approveButton);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Approve this design brief?")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Enables render requests for the selected viewports."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("Does not merge anything or create tasks.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Approve brief" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    const study = api.state.studies[STUDIO_STUDY_ID]!;
    expect(study.state).toBe("brief_approved");
    expect(study.brief_approved_by).toBe(api.state.session.account.id);
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "approve_brief",
      decided_via: "session",
    });
    expect(
      document.querySelector('[data-studio-notice="studio.decision.briefApproved"]'),
    ).not.toBeNull();
    await user.click(screen.getByRole("tab", { name: "Render" }));
    const renderPanel = document.querySelector("[data-render-panel]") as HTMLElement;
    expect(within(renderPanel).getByRole("button", { name: "Request render" })).toBeEnabled();
  });

  it("gates brief revision feedback and persists the request-revision decision", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "draft",
        status: "draft",
        revision: 2,
        brief: "Initial brief.",
        brief_approved_by: undefined,
        brief_approved_at: undefined,
      }),
      rounds: [makeRound({ state: "draft" })],
      variants: [],
    });
    renderStudy(api);
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await user.click(screen.getByRole("button", { name: "Request revision" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    expect(await within(dialog).findByText("Feedback is required.")).toBeInTheDocument();
    expect(api.calls.filter((call) => call.method === "createDecision")).toHaveLength(0);
    await user.type(within(dialog).getByLabelText("Feedback"), "Clarify the checkout scope.");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "request_revision",
      feedback: "Clarify the checkout scope.",
    });
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("draft");
  });

  it("hides all decision controls and design API calls for agent tokens", () => {
    const api = createFakeStudioApi({
      session: makeStudioSession({
        principal: {
          kind: "agent_token",
          scopes: ["worker:execute"],
          project_ids: [],
          read_only: false,
        },
      }),
    });
    renderStudy(api);
    const alert = document.querySelector('[data-studio-state="human-only"]') as HTMLElement;
    expect(alert).not.toBeNull();
    expect(alert).toHaveAttribute("role", "alert");
    expect(alert.textContent).toContain("Human-only workspace");
    expect(alert.textContent).toContain("Agent and worker tokens cannot open design studies.");
    expect(screen.queryByRole("button", { name: "Approve variant" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Approve brief" })).toBeNull();
    expect(api.calls).toHaveLength(0);
  });

  it("gates decisions for read-only PATs, PATs without design:decide and viewer roles", async () => {
    const user = userEvent.setup();

    // Read-only human PAT even with all design scopes.
    const readOnlyApi = createFakeStudioApi({
      session: makeStudioSession({
        principal: {
          kind: "pat",
          account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          scopes: ["design:read", "design:write", "design:decide"],
          project_ids: [STUDIO_PROJECT_ID],
          read_only: true,
        },
      }),
    });
    const first = renderStudy(readOnlyApi);
    await openDecisionTab(user);
    expect(
      document.querySelector('[data-decision-gated="true"]')?.textContent,
    ).toBe("Read-only tokens cannot decide or hand off.");
    const readOnlyApprove = screen.getByRole("button", { name: "Approve variant" });
    expect(readOnlyApprove).toBeDisabled();
    expect(screen.getByRole("button", { name: "Reject variant" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Request revision" })).toBeDisabled();
    await user.click(readOnlyApprove);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(readOnlyApi.calls.filter((call) => call.method === "createVariantDecision")).toHaveLength(0);
    await user.click(screen.getByRole("tab", { name: "Comments" }));
    expect(document.querySelector("[data-comments-gated]")).not.toBeNull();
    expect(screen.queryByLabelText("Write a plain-text comment…")).toBeNull();
    first.unmount();

    // PAT without design:decide scope (write allowed but decision forbidden).
    const noDecideApi = createFakeStudioApi({
      session: makeStudioSession({
        principal: {
          kind: "pat",
          account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          scopes: ["design:read", "design:write"],
          project_ids: [STUDIO_PROJECT_ID],
          read_only: false,
        },
      }),
    });
    const second = renderStudy(noDecideApi);
    await openDecisionTab(user);
    expect(document.querySelector('[data-decision-gated="true"]')?.textContent).toBe(
      "This token lacks the design:decide scope.",
    );
    expect(screen.getByRole("button", { name: "Approve variant" })).toBeDisabled();
    await user.click(screen.getByRole("tab", { name: "Brief" }));
    expect(screen.queryByRole("button", { name: "Approve brief" })).toBeNull();
    expect(
      document.querySelector('[data-brief-decide-gated="true"]')?.textContent,
    ).toContain("design:decide");
    second.unmount();

    // Viewer session role: read/comment allowed, decisions forbidden, create hidden.
    const viewerSession = makeStudioSession();
    viewerSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "viewer",
      },
    ];
    const viewerApi = createFakeStudioApi({
      session: viewerSession,
      projects: [makeStudioProject()],
    });
    const third = render(
      <StudioModule
        api={viewerApi}
        runtime={{ session: viewerApi.state.session, projects: viewerApi.state.projects }}
      />,
    );
    expect(await screen.findByRole("button", { name: "Open study Checkout redesign" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "New study" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Open study Checkout redesign" }));
    await openDecisionTab(user);
    expect(document.querySelector('[data-decision-gated="true"]')?.textContent).toBe(
      "Your project role cannot decide design studies.",
    );
    expect(screen.getByRole("button", { name: "Approve variant" })).toBeDisabled();
    await user.click(screen.getByRole("tab", { name: "Comments" }));
    expect(screen.getByLabelText("Write a plain-text comment…")).toBeInTheDocument();
    third.unmount();
  });

  it("allows a human PAT with design:decide to decide and records decided_via=pat", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      session: makeStudioSession({
        principal: {
          kind: "pat",
          account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
          scopes: ["design:read", "design:decide", "design:write"],
          project_ids: [STUDIO_PROJECT_ID],
          read_only: false,
        },
      }),
    });
    renderStudy(api);
    await openDecisionTab(user);
    const approve = screen.getByRole("button", { name: "Approve variant" });
    expect(approve).toBeEnabled();
    await user.click(approve);
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.state.decisions[STUDIO_STUDY_ID]?.[0]).toMatchObject({
      decision: "approve_variant",
      decided_via: "pat",
    });
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("approved");
    expect(
      within(document.querySelector('[data-decision-history="true"]') as HTMLElement).getByText(
        "Human PAT",
      ),
    ).toBeInTheDocument();
    expect(api.state.handoffs[STUDIO_STUDY_ID]?.implementation_task.id).toBeTruthy();
    expect(api.calls.filter((call) => call.method === "getHandoff" || call.method === "createHandoff")).toHaveLength(0);
    expect(screen.getByText(/task:read/)).toBeVisible();
    expect(document.querySelector("[data-handoff-result], [data-handoff-create], [data-handoff-error]")).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Proof" }));
    expect(screen.getByText(/task:read/)).toBeVisible();
    expect(document.querySelector("[data-proof-open-task]")).toBeNull();
  });

  it("discards a late task read when its token loses task access", async () => {
    const user = userEvent.setup();
    const session = makeStudioSession({
      principal: { kind: "pat", project_ids: [STUDIO_PROJECT_ID], read_only: false,
        scopes: ["design:read", "design:decide", "task:read"] },
    });
    const api = createFakeStudioApi({ session });
    const created = vi.fn();
    const renderSession = (current: StudioSessionView) => (
      <StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} locale="en"
        runtime={{ session: current, projects: api.state.projects }} onHandoffCreated={created} />
    );
    const page = render(renderSession(session));
    await openDecisionTab(user);
    let finish!: () => void;
    const waiting = new Promise<void>((resolve) => { finish = resolve; });
    const original = api.getHandoff;
    const read = vi.spyOn(api, "getHandoff").mockImplementationOnce(async (...args) => {
      const task = await original(...args);
      await waiting;
      return task;
    });
    await user.click(screen.getByRole("button", { name: "Approve variant" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Confirm decision" }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    page.rerender(renderSession({ ...session, principal: { ...session.principal, scopes: ["design:read"] } }));
    await act(async () => { finish(); });
    expect(created).not.toHaveBeenCalled();
    expect(api.state.studies[STUDIO_STUDY_ID]?.state).toBe("approved");
    expect(api.state.handoffs[STUDIO_STUDY_ID]?.implementation_task.id).toBeTruthy();
    await openDecisionTab(user);
    expect(read).toHaveBeenCalledTimes(1);
    expect(document.querySelector("[data-handoff-result], [data-handoff-create]")).toBeNull();
    expect(screen.getByText(/task:read/)).toBeVisible();
  });

  it("only loads the approved implementation for a PAT with task read access", async () => {
    const user = userEvent.setup();
    const session = makeStudioSession({
      principal: { kind: "pat", project_ids: [STUDIO_PROJECT_ID], read_only: true, scopes: ["design:read", "task:read"] },
    });
    const api = createFakeStudioApi({
      session,
      study: makeStudy({ state: "approved", status: "approved", selected_variant_id: STUDIO_VARIANT_A_ID }),
      variants: [makeVariant({ state: "approved" })],
      handoff: makeHandoff(),
    });
    const page = renderStudy(api);
    await openDecisionTab(user);
    const task = api.state.handoffs[STUDIO_STUDY_ID]!.implementation_task;
    expect(document.querySelector("[data-handoff-task-title]")).toHaveTextContent(task.title);
    const reads = api.calls.filter((call) => call.method === "getHandoff").length;
    expect(reads).toBeGreaterThan(0);
    const limited = { ...session, principal: { ...session.principal, scopes: ["design:read"] } };
    page.rerender(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} locale="en"
      runtime={{ session: limited, projects: api.state.projects }} />);
    await openDecisionTab(user);
    expect(screen.getByText(/task:read/)).toBeVisible();
    expect(api.calls.filter((call) => call.method === "getHandoff")).toHaveLength(reads);
    expect(document.querySelector("[data-handoff-result], [data-handoff-create]")).toBeNull();
    expect(document.body.textContent).not.toContain(task.title);
  });

  it.each(["project grant", "active account"])("hides private studies immediately on loss of %s", async change => {
    const session = makeStudioSession({
      principal: { kind: "pat", project_ids: [STUDIO_PROJECT_ID], read_only: false,
        scopes: ["design:read", "design:decide", "task:read"] },
    });
    const api = createFakeStudioApi({session});
    const view = (current: StudioSessionView) => (
      <StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} locale="en"
        runtime={{session: current, projects: api.state.projects}} />
    );
    const page = render(view(session));
    await openDecisionTab(userEvent.setup({delay: null}));
    expect(screen.getByRole("button", { name: "Approve variant" })).toBeEnabled();
    const limited: StudioSessionView = change === "project grant" ?
      {...session, principal: {...session.principal, project_ids: []}} :
      {...session, account: {...session.account, status: "disabled"}};
    page.rerender(view(limited));
    expect(screen.queryByRole("button", { name: "Approve variant" })).toBeNull();
    expect(document.body.textContent).not.toContain(api.state.studies[STUDIO_STUDY_ID]!.title);
    expect(api.calls.some(call => call.method === "decide")).toBe(false);
  });

  it("blocks design views for PATs without design:read and archived projects", async () => {
    const user = userEvent.setup();
    const noReadSession = makeStudioSession({
      principal: {
        kind: "pat",
        account_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
        scopes: ["project:read"],
        project_ids: [STUDIO_PROJECT_ID],
        read_only: false,
      },
    });
    const noReadApi = createFakeStudioApi({ session: noReadSession });
    const first = renderStudy(noReadApi);
    const forbidden = document.querySelector('[data-studio-state="forbidden"]') as HTMLElement;
    expect(forbidden).not.toBeNull();
    expect(forbidden.textContent).toContain("This token is not allowed to perform that action.");
    expect(noReadApi.calls.filter((call) => call.method === "getStudy")).toHaveLength(0);
    first.unmount();

    const archivedProject: StudioProjectView = makeStudioProject({ status: "archived" });
    const archivedSession = makeStudioSession();
    archivedSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "archived",
        role: "member",
      },
    ];
    const archivedApi = createFakeStudioApi({
      session: archivedSession,
      projects: [archivedProject],
    });
    renderStudy(archivedApi);
    await waitFor(() =>
      expect(document.querySelector('[data-studio-readonly="true"]')).not.toBeNull(),
    );
    await openDecisionTab(user);
    expect(document.querySelector('[data-decision-gated="true"]')?.textContent).toBe(
      "Archived project is read-only.",
    );
    expect(screen.getByRole("button", { name: "Approve variant" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Approve brief" })).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Render" }));
    expect(screen.queryByRole("button", { name: "Request render" })).toBeNull();
  });

  it("computes human-only permissions from session/principal and project role", () => {
    const project = makeStudioProject();
    const session = makeStudioSession();
    const perms = deriveStudioPermissions(session, project);
    expect(perms).toMatchObject({
      authenticated: true,
      humanPrincipal: true,
      designRead: true,
      canWriteDesign: true,
      canDecideDesign: true,
      canComment: true,
      canRebuild: false,
    });
    const managerSession = makeStudioSession();
    managerSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ];
    expect(deriveStudioPermissions(managerSession, project).canRebuild).toBe(true);
    const agent = makeStudioSession({
      principal: { kind: "agent_token", scopes: ["worker:execute"], project_ids: [], read_only: false },
    });
    expect(deriveStudioPermissions(agent, project)).toMatchObject({
      humanPrincipal: false,
      designRead: false,
      canDecideDesign: false,
      decideDeniedReason: "agent_token",
    });
    const patReader = makeStudioSession({
      principal: {
        kind: "pat",
        scopes: ["design:read"],
        project_ids: [STUDIO_PROJECT_ID],
        read_only: false,
      },
    });
    const readerPerms = deriveStudioPermissions(patReader, project);
    expect(readerPerms.designRead).toBe(true);
    expect(readerPerms.canDecideDesign).toBe(false);
    expect(readerPerms.decideDeniedReason).toBe("missing_scope");
  });
});

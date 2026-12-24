import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  StudioApiError,
  StudioModule,
  deriveStudioPermissions,
  type StudioProjectView,
  type StudioSessionView,
} from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeHandoff,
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

describe("Studio decisions, handoff and human-only gating", () => {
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
      within(dialog).getByText(/Approving a variant creates and queues one linked Implementation task/),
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

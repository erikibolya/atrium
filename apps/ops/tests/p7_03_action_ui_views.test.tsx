import { describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import { renderOpsApp } from "./render-ops-app";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { opsActionRenderer } from "../src/features/actions";
import { OpsApiError } from "../src/lib/api";
import type {
  AccountPreferencesView,
  OpsActionOptions,
  OpsActionReasonedRequest,
  OpsLoopActionRequest,
  OpsRunActionRequest,
} from "../src/lib/types";
import {
  ACCOUNT_ID,
  AGENT_TOKEN_ID,
  PAT_ID,
  PROJECT_ID,
  RUN_ID,
  SESSION_ID,
  WORKER_ID,
  actionCall,
  createActionApi,
  fixtureAccountSessionsRevokeResponse,
  fixtureAgentTokenRevokeResponse,
  fixtureBackupVerifyResponse,
  fixtureLoopActionResponse,
  fixturePatRevokeResponse,
  fixtureRestoreDrillPlanResponse,
  fixtureRunActionResponse,
  fixtureSessionRevokeResponse,
  fixtureWorkerRevokeResponse,
} from "./p7_03_action_ui_helpers";
import {
  NOW,
  createPreferencesCache,
  customThemeDocument,
  emptyPreferences,
  fixtureQueue,
  fixtureRuns,
  fixtureStorage,
  fixtureWorkers,
  makeAdminSession,
  makeMemberSession,
  makePatSession,
  type FakeOpsApi,
} from "./fakes";

function renderOps(
  api: FakeOpsApi,
  initialView: Parameters<typeof OpsApp>[0]["initialView"],
  options: {
    preferences?: AccountPreferencesView;
    withActions?: boolean;
  } = {},
) {
  return renderOpsApp(
    <OpsApp
      api={api}
      initialView={initialView}
      preferencesCache={createPreferencesCache(options.preferences ?? null)}
      {...(options.withActions === false ? {} : { renderAction: opsActionRenderer })}
    />,
  );
}

function actionSlots(kind: string): HTMLElement[] {
  return Array.from(
    document.querySelectorAll<HTMLElement>(
      `[data-slot='ops-action-slot'][data-action-kind='${kind}']`,
    ),
  );
}

async function findActionSlot(kind: string, index = 0): Promise<HTMLElement> {
  await waitFor(() => {
    expect(actionSlots(kind).length).toBeGreaterThan(index);
  });
  return actionSlots(kind)[index]!;
}

function callCount(api: FakeOpsApi, method: string): number {
  return api.calls.filter((call) => call.method === method).length;
}

describe("P7-03 Ops action UI wiring", () => {
  it("revokes a worker from the worker detail slot with reason validation, cancel, receipt and refresh", async () => {
    const user = userEvent.setup();
    const revokeWorker = vi.fn(
      async (
        workerId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureWorkerRevokeResponse(workerId)),
    );
    const api = createActionApi({ revokeWorker });
    await renderOps(api, "workers");
    await screen.findByText("wsl-worker-1");

    const listSlots = actionSlots("worker");
    expect(listSlots.length).toBe(2);
    expect(listSlots[0]).toHaveAttribute("data-can-mutate", "true");
    expect(
      within(listSlots[0]!).getByRole("button", { name: "Revoke worker" }),
    ).toHaveClass("bg-danger");

    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detail = await screen.findByTestId("worker-detail");
    const detailSlot = detail.querySelector<HTMLElement>(
      "[data-slot='ops-action-slot'][data-action-kind='worker']",
    );
    expect(detailSlot).not.toBeNull();
    expect(detailSlot).toHaveAttribute("data-action-id", WORKER_ID);
    const trigger = within(detailSlot!).getByRole("button", { name: "Revoke worker" });
    await user.click(trigger);

    let dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke worker?")).toBeInTheDocument();
    expect(within(dialog).getByText(/wsl-worker-1/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Bound agent tokens are revoked/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Active leases expire and recover/)).toBeInTheDocument();
    expect(dialog).toHaveAttribute("data-destructive", "true");
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("worker_compromised");

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull());
    expect(revokeWorker).not.toHaveBeenCalled();

    await user.click(trigger);
    dialog = await screen.findByTestId("reasoned-action-dialog");
    await user.selectOptions(within(dialog).getByLabelText("Reason"), "incident");
    await user.type(within(dialog).getByLabelText("Note (optional)"), "host compromised");
    await user.click(within(dialog).getByRole("button", { name: "Revoke worker" }));

    await waitFor(() => expect(revokeWorker).toHaveBeenCalledTimes(1));
    const [workerId, body, options] = revokeWorker.mock.calls[0]!;
    expect(workerId).toBe(WORKER_ID);
    expect(body).toEqual({ reason_code: "incident", note: "host compromised" });
    expect(options?.idempotencyKey).toBeTruthy();
    expect(options?.idempotencyKey?.length).toBeLessThanOrEqual(200);

    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "false");
    expect(receipt).toHaveTextContent("Worker revoked");
    expect(receipt).toHaveTextContent("Agent tokens revoked: 2");
    expect(receipt).toHaveTextContent("Active leases recovering: 1");
    expect(within(dialog).queryByLabelText("Reason")).toBeNull();

    const workersCallsBeforeClose = callCount(api, "getWorkers");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull());
    await waitFor(() =>
      expect(callCount(api, "getWorkers")).toBeGreaterThan(workersCallsBeforeClose),
    );
  });

  it("shows locked/revoked worker state and replay receipts", async () => {
    const user = userEvent.setup();
    const workers = fixtureWorkers();
    workers.workers[1] = {
      ...workers.workers[1]!,
      status: "revoked",
      revoked_at: NOW,
    };
    const revokeWorker = vi.fn(
      async (
        workerId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) =>
        actionCall(fixtureWorkerRevokeResponse(workerId, { replayed: true }), {
          idempotentReplay: true,
        }),
    );
    const api = createActionApi({
      getWorkers: vi.fn().mockResolvedValue(workers),
      revokeWorker,
    });
    await renderOps(api, "workers");
    await screen.findByText("wsl-worker-1");
    const slots = actionSlots("worker");
    expect(slots).toHaveLength(2);

    const revokedSlot = slots[1]!;
    const disabledButton = within(revokedSlot).getByRole("button", {
      name: "Revoke worker",
    });
    expect(disabledButton).toBeDisabled();
    const lock = revokedSlot.querySelector<HTMLElement>("[data-slot='ops-action-locked']");
    expect(lock).toHaveAttribute("data-locked-reason", "already_revoked");
    expect(lock).toHaveAttribute("title", "Worker is already revoked.");
    expect(within(revokedSlot).getByText("Revoked")).toBeInTheDocument();
    await user.click(disabledButton);
    expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull();
    expect(revokeWorker).not.toHaveBeenCalled();

    await user.click(within(slots[0]!).getByRole("button", { name: "Revoke worker" }));
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("worker_compromised");
    await user.click(within(dialog).getByRole("button", { name: "Revoke worker" }));
    await waitFor(() => expect(revokeWorker).toHaveBeenCalledTimes(1));
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "true");
    expect(receipt).toHaveTextContent("Worker already revoked");
    expect(receipt).toHaveTextContent(
      "Idempotent replay: the original response was returned.",
    );
  });

  it("shows disabled active-lease recovery, retries a failed run and refreshes runs", async () => {
    const user = userEvent.setup();
    const retryRun = vi.fn(
      async (
        runId: string,
        _body: OpsRunActionRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureRunActionResponse(runId, "retry")),
    );
    const api = createActionApi({ retryRun });
    await renderOps(api, "queue");
    await screen.findByTestId("queue-health");
    await screen.findByRole("button", { name: `Inspect run: ${RUN_ID}` });

    await user.click(
      screen.getByRole("button", { name: `Inspect run: ${RUN_ID}` }),
    );
    const runningDetail = await screen.findByTestId("run-detail");
    const runningSlot = runningDetail
      .closest("aside")
      ?.querySelector<HTMLElement>("[data-slot='ops-action-slot'][data-action-kind='run']");
    expect(runningSlot).not.toBeNull();
    const recoverButton = within(runningSlot!).getByRole("button", {
      name: "Recover run",
    });
    expect(recoverButton).toBeDisabled();
    const lock = runningSlot!.querySelector<HTMLElement>("[data-slot='ops-action-locked']");
    expect(lock).toHaveAttribute("data-locked-reason", "active_lease");
    expect(lock).toHaveAttribute(
      "title",
      "The run has an active lease; recovery is refused until the lease expires.",
    );
    expect(within(runningSlot!).getByText("Active lease")).toBeInTheDocument();
    expect(retryRun).not.toHaveBeenCalled();

    const failedRunId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e51";
    await user.click(
      screen.getByRole("button", { name: `Inspect run: ${failedRunId}` }),
    );
    await waitFor(() =>
      expect(screen.getByTestId("run-detail")).toHaveTextContent("timeout"),
    );
    const failedSlot = await findActionSlot("run");
    const retryButton = within(failedSlot).getByRole("button", { name: "Retry run" });
    await user.click(retryButton);
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Retry failed run?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("incident");
    expect(within(dialog).getByText(/attempt budgets are not reset/)).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Note (optional)"), "requeue failed run");
    await user.click(within(dialog).getByRole("button", { name: "Retry run" }));
    await waitFor(() => expect(retryRun).toHaveBeenCalledTimes(1));
    const [runId, body, options] = retryRun.mock.calls[0]!;
    expect(runId).toBe(failedRunId);
    expect(body).toEqual({ reason_code: "incident", note: "requeue failed run" });
    expect(options?.idempotencyKey).toBeTruthy();
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Run requeued");
    expect(receipt).toHaveTextContent("Run status: Failed");
    expect(receipt).toHaveTextContent("Task status: Ready");
    expect(receipt).toHaveTextContent(
      "Agent attempts: 1 · Infrastructure attempts: 1",
    );
    expect(receipt).toHaveTextContent("New command: 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99");

    const runsCallsBeforeClose = callCount(api, "getRuns");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(callCount(api, "getRuns")).toBeGreaterThan(runsCallsBeforeClose),
    );
  });

  it("surfaces active-lease conflicts, keeps the idempotency key on retry and shows replay receipts", async () => {
    const user = userEvent.setup();
    const runs = fixtureRuns();
    runs.items[0] = {
      ...runs.items[0]!,
      stuck: true,
      lease_id: undefined,
      lease_expired: true,
      status: "running",
    };
    const recoverRun = vi
      .fn()
      .mockRejectedValueOnce(
        new OpsApiError(409, {
          code: "conflict",
          message: "Run has an active lease and cannot be recovered without force.",
          request_id: "req-active-lease",
          retryable: false,
          details: { reason_code: "active_lease" },
        }),
      )
      .mockResolvedValueOnce(
        actionCall(fixtureRunActionResponse(RUN_ID, "recover"), {
          idempotentReplay: true,
        }),
      );
    const api = createActionApi({
      getRuns: vi.fn().mockResolvedValue(runs),
      recoverRun,
    });
    await renderOps(api, "queue");
    await screen.findByTestId("queue-health");
    await user.click(
      screen.getByRole("button", { name: `Inspect run: ${RUN_ID}` }),
    );
    await screen.findByTestId("run-detail");
    const slot = await findActionSlot("run");
    await user.click(within(slot).getByRole("button", { name: "Recover run" }));
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Recover stuck run?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("stuck_lease");
    expect(within(dialog).getByText(/valid active lease is refused/)).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Recover run" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(
      "The run still has an active lease; recovery is refused until it expires.",
    );
    expect(within(dialog).getByText("Request ID: req-active-lease")).toBeInTheDocument();
    expect(within(dialog).queryByRole("status")).toBeNull();
    expect(recoverRun).toHaveBeenCalledTimes(1);

    await user.click(within(dialog).getByRole("button", { name: "Recover run" }));
    await waitFor(() => expect(recoverRun).toHaveBeenCalledTimes(2));
    const firstKey = recoverRun.mock.calls[0]?.[2]?.idempotencyKey;
    const secondKey = recoverRun.mock.calls[1]?.[2]?.idempotencyKey;
    expect(firstKey).toBeTruthy();
    expect(secondKey).toBe(firstKey);
    expect(recoverRun.mock.calls[0]?.[1]).toEqual({ reason_code: "stuck_lease" });
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "true");
    expect(receipt).toHaveTextContent("Run action already applied");
    expect(receipt).toHaveTextContent("Run status: Failed");
    expect(receipt).toHaveTextContent("Failure reason: lease_expired");
  });

  it("renders no run action for terminal non-failed runs", async () => {
    const user = userEvent.setup();
    const runs = fixtureRuns();
    runs.items = [
      {
        ...runs.items[0]!,
        run_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e59",
        status: "succeeded",
        lease_id: undefined,
        lease_expired: false,
        stuck: false,
      },
    ];
    const api = createActionApi({ getRuns: vi.fn().mockResolvedValue(runs) });
    await renderOps(api, "queue");
    await screen.findByTestId("queue-health");
    await user.click(
      screen.getByRole("button", {
        name: "Inspect run: 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e59",
      }),
    );
    await screen.findByTestId("run-detail");
    const slot = await findActionSlot("run");
    expect(within(slot).getByText("No actions for this run status.")).toBeInTheDocument();
    expect(within(slot).queryByRole("button")).toBeNull();
  });

  it("controls project loops pause/resume/drain with revision, replay receipt and refresh", async () => {
    const user = userEvent.setup();
    const pauseLoop = vi.fn(
      async (
        projectId: string,
        _body: OpsLoopActionRequest,
        _options?: OpsActionOptions,
      ) =>
        actionCall(fixtureLoopActionResponse(projectId, "pause", { replayed: true })),
    );
    const resumeLoop = vi.fn(
      async (
        projectId: string,
        _body: OpsLoopActionRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureLoopActionResponse(projectId, "resume")),
    );
    const drainLoop = vi.fn(
      async (
        projectId: string,
        _body: OpsLoopActionRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureLoopActionResponse(projectId, "drain")),
    );
    const api = createActionApi({ pauseLoop, resumeLoop, drainLoop });
    await renderOps(api, "queue");
    await screen.findByTestId("queue-health");
    const loopSlot = await findActionSlot("loop");
    expect(within(loopSlot).getByRole("button", { name: "Pause loop" })).toBeInTheDocument();
    expect(within(loopSlot).getByRole("button", { name: "Resume loop" })).toBeInTheDocument();
    expect(within(loopSlot).getByRole("button", { name: "Drain loop" })).toBeInTheDocument();

    await user.click(within(loopSlot).getByRole("button", { name: "Pause loop" }));
    let dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Pause project loop?")).toBeInTheDocument();
    expect(within(dialog).getByText(/P702 Project/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Stops new claims for this project immediately/)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("maintenance");
    await user.click(within(dialog).getByRole("button", { name: "Pause loop" }));
    await waitFor(() => expect(pauseLoop).toHaveBeenCalledTimes(1));
    expect(pauseLoop.mock.calls[0]?.[0]).toBe(PROJECT_ID);
    expect(pauseLoop.mock.calls[0]?.[1]).toEqual({
      reason_code: "maintenance",
      expected_revision: 3,
    });
    expect(pauseLoop.mock.calls[0]?.[2]?.idempotencyKey).toBeTruthy();
    let receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "true");
    expect(receipt).toHaveTextContent("Project loop already in requested state");
    expect(receipt).toHaveTextContent("Loop state: Paused");
    expect(receipt).toHaveTextContent("Revision: 4");
    expect(receipt).toHaveTextContent("Queued 3 · Ready 2 · Running 1 · Blocked 1");

    const queueCallsBeforeClose = callCount(api, "getQueue");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(callCount(api, "getQueue")).toBeGreaterThan(queueCallsBeforeClose),
    );

    await screen.findByTestId("queue-health");
    const nextSlot = await findActionSlot("loop");
    await user.click(within(nextSlot).getByRole("button", { name: "Resume loop" }));
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Resume project loop?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Resume loop" }));
    await waitFor(() => expect(resumeLoop).toHaveBeenCalledTimes(1));
    expect(resumeLoop.mock.calls[0]?.[1]).toEqual({
      reason_code: "maintenance",
      expected_revision: 3,
    });
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Project loop updated");
    expect(receipt).toHaveTextContent("Loop state: Active");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    await screen.findByTestId("queue-health");
    const drainSlot = await findActionSlot("loop");
    await user.click(within(drainSlot).getByRole("button", { name: "Drain loop" }));
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Drain project loop?")).toBeInTheDocument();
    expect(within(dialog).getByText(/lets active leases finish/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Drain loop" }));
    await waitFor(() => expect(drainLoop).toHaveBeenCalledTimes(1));
    expect(drainLoop.mock.calls[0]?.[1]).toEqual({
      reason_code: "maintenance",
      expected_revision: 3,
    });
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Loop state: Draining");
  });

  it("disables loop controls for archived projects", async () => {
    const queue = fixtureQueue();
    queue.projects[0] = { ...queue.projects[0]!, project_status: "archived" };
    const api = createActionApi({ getQueue: vi.fn().mockResolvedValue(queue) });
    await renderOps(api, "queue");
    await screen.findByTestId("queue-health");
    const slot = await findActionSlot("loop");
    const pause = within(slot).getByRole("button", { name: "Pause loop" });
    expect(pause).toBeDisabled();
    expect(within(slot).getByRole("button", { name: "Resume loop" })).toBeDisabled();
    expect(within(slot).getByRole("button", { name: "Drain loop" })).toBeDisabled();
    const lock = slot.querySelector<HTMLElement>("[data-slot='ops-action-locked']");
    expect(lock).toHaveAttribute("data-locked-reason", "project_archived");
    expect(lock).toHaveAttribute(
      "title",
      "Project is archived; loop controls are read-only.",
    );
  });

  it("revokes PATs, agent tokens, current sessions and account sessions with refresh", async () => {
    const user = userEvent.setup();
    const revokePat = vi.fn(
      async (
        tokenId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixturePatRevokeResponse(tokenId, { replayed: true })),
    );
    const revokeAgentToken = vi.fn(
      async (
        tokenId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureAgentTokenRevokeResponse(tokenId)),
    );
    const revokeSession = vi.fn(
      async (
        sessionId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) =>
        actionCall(
          fixtureSessionRevokeResponse(sessionId, { revoked_current_session: true }),
        ),
    );
    const revokeAccountSessions = vi.fn(
      async (
        accountId: string,
        _body: OpsActionReasonedRequest,
        _options?: OpsActionOptions,
      ) => actionCall(fixtureAccountSessionsRevokeResponse(accountId)),
    );
    const api = createActionApi({
      revokePat,
      revokeAgentToken,
      revokeSession,
      revokeAccountSessions,
    });
    await renderOps(api, "access");
    await screen.findByTestId("access-accounts");

    const accountSlot = await findActionSlot("account");
    await user.click(
      within(accountSlot).getByRole("button", { name: "Revoke all sessions" }),
    );
    let dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke all sessions for this account?")).toBeInTheDocument();
    expect(within(dialog).getByText(/If this is your own account/)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("session_risk");
    await user.click(within(dialog).getByRole("button", { name: "Revoke all sessions" }));
    await waitFor(() => expect(revokeAccountSessions).toHaveBeenCalledTimes(1));
    expect(revokeAccountSessions.mock.calls[0]?.[0]).toBe(ACCOUNT_ID);
    expect(revokeAccountSessions.mock.calls[0]?.[1]).toEqual({
      reason_code: "session_risk",
    });
    let receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Account sessions revoked");
    expect(receipt).toHaveTextContent("Sessions revoked: 2");
    const listAccountsBeforeClose = callCount(api, "listAccounts");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(callCount(api, "listAccounts")).toBeGreaterThan(listAccountsBeforeClose),
    );

    await user.click(screen.getByRole("tab", { name: "Personal tokens" }));
    const patPanel = await screen.findByTestId("access-pats");
    await within(patPanel).findByText("ops read token");
    const patSlot = await findActionSlot("pat");
    await user.click(within(patSlot).getByRole("button", { name: "Revoke PAT" }));
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke personal access token?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("token_leak");
    await user.click(within(dialog).getByRole("button", { name: "Revoke PAT" }));
    await waitFor(() => expect(revokePat).toHaveBeenCalledTimes(1));
    expect(revokePat.mock.calls[0]?.[0]).toBe(PAT_ID);
    expect(revokePat.mock.calls[0]?.[1]).toEqual({ reason_code: "token_leak" });
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-replay", "true");
    expect(receipt).toHaveTextContent("PAT already revoked");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    await user.click(screen.getByRole("tab", { name: "Agent tokens" }));
    const agentPanel = await screen.findByTestId("access-agent-tokens");
    await within(agentPanel).findByText("worker token");
    const agentSlot = await findActionSlot("agent_token");
    await user.click(
      within(agentSlot).getByRole("button", { name: "Revoke agent token" }),
    );
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke agent token?")).toBeInTheDocument();
    expect(within(dialog).getByText(/worker remains registered/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Revoke agent token" }));
    await waitFor(() => expect(revokeAgentToken).toHaveBeenCalledTimes(1));
    expect(revokeAgentToken.mock.calls[0]?.[0]).toBe(AGENT_TOKEN_ID);
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Agent token revoked");
    expect(receipt).toHaveTextContent(`Bound worker: ${WORKER_ID}`);
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    await user.click(screen.getByRole("tab", { name: "Sessions" }));
    const sessionsPanel = await screen.findByTestId("access-sessions");
    await within(sessionsPanel).findByText("This session");
    const sessionSlot = await findActionSlot("session");
    await user.click(
      within(sessionSlot).getByRole("button", { name: "Revoke session" }),
    );
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Revoke session?")).toBeInTheDocument();
    expect(within(dialog).getByText(/This is your current session/)).toBeInTheDocument();
    const listSessionsBefore = callCount(api, "listSessions");
    await user.click(within(dialog).getByRole("button", { name: "Revoke session" }));
    await waitFor(() => expect(revokeSession).toHaveBeenCalledTimes(1));
    expect(revokeSession.mock.calls[0]?.[0]).toBe(SESSION_ID);
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Session revoked");
    expect(receipt).toHaveTextContent(
      "Your current session was revoked. You will be signed out on the next request.",
    );
    expect(receipt).toHaveAttribute("data-tone", "warning");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(callCount(api, "listSessions")).toBeGreaterThan(listSessionsBefore),
    );
  });

  it("verifies backups and generates restore drill plans from the storage view", async () => {
    const user = userEvent.setup();
    const verifyBackup = vi.fn(
      async (_body: OpsActionReasonedRequest, _options?: OpsActionOptions) =>
        actionCall(fixtureBackupVerifyResponse()),
    );
    const restoreDrillPlan = vi.fn(
      async (_body: OpsActionReasonedRequest, _options?: OpsActionOptions) =>
        actionCall(fixtureRestoreDrillPlanResponse()),
    );
    const api = createActionApi({ verifyBackup, restoreDrillPlan });
    await renderOps(api, "storage");
    await screen.findByTestId("storage-backup");
    const backupSlot = await findActionSlot("backup");
    await user.click(within(backupSlot).getByRole("button", { name: "Verify backup" }));
    let dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Verify backup integrity?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason")).toHaveValue("backup_restore");
    expect(within(dialog).getByText(/no backup success is claimed without it/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Verify backup" }));
    await waitFor(() => expect(verifyBackup).toHaveBeenCalledTimes(1));
    expect(verifyBackup.mock.calls[0]?.[0]).toEqual({ reason_code: "backup_restore" });
    expect(verifyBackup.mock.calls[0]?.[1]?.idempotencyKey).toBeTruthy();
    let receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-tone", "success");
    expect(receipt).toHaveTextContent("Backup verification healthy");
    expect(receipt).toHaveTextContent("Metadata digest: abcdef0123456789");
    expect(receipt).toHaveTextContent("Referenced blobs: 11 · Verified: 11 · Missing: 0");
    const storageCallsBeforeClose = callCount(api, "getStorage");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(callCount(api, "getStorage")).toBeGreaterThan(storageCallsBeforeClose),
    );

    await screen.findByTestId("storage-backup");
    const nextBackupSlot = await findActionSlot("backup");
    await user.click(
      within(nextBackupSlot).getByRole("button", { name: "Restore drill plan" }),
    );
    dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(within(dialog).getByText("Generate restore drill plan?")).toBeInTheDocument();
    expect(within(dialog).getByText(/explicit owner approval/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Generate plan" }));
    await waitFor(() => expect(restoreDrillPlan).toHaveBeenCalledTimes(1));
    expect(restoreDrillPlan.mock.calls[0]?.[0]).toEqual({
      reason_code: "backup_restore",
    });
    receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Restore drill plan");
    expect(receipt).toHaveTextContent(
      "Live or host restore requires explicit owner approval.",
    );
    expect(receipt).toHaveTextContent(
      "Automated drills use a disposable database and temporary artifact root only.",
    );
    expect(receipt).toHaveTextContent("1. Drain claims. 2. Create a clean disposable database.");
    expect(receipt).toHaveTextContent("manifest_valid, core_table_counts");
    expect(receipt).toHaveTextContent("atrium-cli ops backup restore-drill");
  });

  it("reports unhealthy backup verification without fake success", async () => {
    const user = userEvent.setup();
    const unhealthyReport = {
      ...fixtureStorage().backup_verification,
      healthy: false,
      missing_blobs: 2,
      hash_mismatches: 1,
    };
    const api = createActionApi({
      verifyBackup: vi.fn(async () =>
        actionCall(
          fixtureBackupVerifyResponse({ healthy: false, report: unhealthyReport }),
        ),
      ),
    });
    await renderOps(api, "storage");
    await screen.findByTestId("storage-backup");
    const slot = await findActionSlot("backup");
    await user.click(within(slot).getByRole("button", { name: "Verify backup" }));
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    await user.click(within(dialog).getByRole("button", { name: "Verify backup" }));
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveAttribute("data-tone", "danger");
    expect(receipt).toHaveTextContent("Backup verification: attention required");
    expect(receipt).not.toHaveTextContent("Backup verification healthy");
    expect(receipt).toHaveTextContent(
      "Verification reported missing, mismatched or unsafe artifacts.",
    );
  });

  it("disables and explains mutation gating for read-only and scope-limited PATs", async () => {
    const user = userEvent.setup();
    const readOnlyApi = createActionApi({
      getSession: vi.fn().mockResolvedValue(makePatSession({ readOnly: true, scopes: ["ops:read"] })),
    });
    const readOnlyView = await renderOps(readOnlyApi, "workers");
    await screen.findByText("wsl-worker-1");
    expect(screen.getByText(/Read-only view/)).toBeInTheDocument();
    const readOnlySlot = await findActionSlot("worker");
    expect(readOnlySlot).toHaveAttribute("data-can-mutate", "false");
    const readOnlyButton = within(readOnlySlot).getByRole("button", {
      name: "Revoke worker",
    });
    expect(readOnlyButton).toBeDisabled();
    const readOnlyLock = readOnlySlot.querySelector<HTMLElement>(
      "[data-slot='ops-action-locked']",
    );
    expect(readOnlyLock).toHaveAttribute("data-locked-reason", "read_only");
    expect(readOnlyLock).toHaveAttribute(
      "title",
      "Read-only token: mutating actions are disabled.",
    );
    expect(within(readOnlySlot).getByText("Read-only")).toBeInTheDocument();
    await user.click(readOnlyButton);
    expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull();
    expect(callCount(readOnlyApi, "revokeWorker")).toBe(0);
    readOnlyView.unmount();

    const scopeApi = createActionApi({
      getSession: vi
        .fn()
        .mockResolvedValue(makePatSession({ readOnly: false, scopes: ["ops:read"] })),
    });
    const scopeView = await renderOps(scopeApi, "workers");
    await screen.findByText("wsl-worker-1");
    const scopeSlot = await findActionSlot("worker");
    expect(scopeSlot).toHaveAttribute("data-can-mutate", "false");
    const scopeButton = within(scopeSlot).getByRole("button", {
      name: "Revoke worker",
    });
    expect(scopeButton).toBeDisabled();
    const scopeLock = scopeSlot.querySelector<HTMLElement>(
      "[data-slot='ops-action-locked']",
    );
    expect(scopeLock).toHaveAttribute("data-locked-reason", "missing_scope");
    expect(scopeLock).toHaveAttribute(
      "title",
      "A session or writable PAT with ops:action is required for actions.",
    );
    expect(within(scopeSlot).getByText("Requires ops:action")).toBeInTheDocument();
    await user.click(scopeButton);
    expect(screen.queryByTestId("reasoned-action-dialog")).toBeNull();
    expect(callCount(scopeApi, "revokeWorker")).toBe(0);
    scopeView.unmount();
  });

  it("denies non-admin and agent-token sessions without rendering action slots or fetching Ops data", async () => {
    const memberApi = createActionApi({
      getSession: vi.fn().mockResolvedValue(makeMemberSession()),
    });
    const memberView = await renderOps(memberApi, "workers");
    expect(await screen.findByRole("heading", { name: "Access denied" })).toBeInTheDocument();
    expect(actionSlots("worker")).toHaveLength(0);
    expect(callCount(memberApi, "getWorkers")).toBe(0);
    expect(callCount(memberApi, "revokeWorker")).toBe(0);
    memberView.unmount();

    const agentSession = makeAdminSession({
      principal: {
        kind: "agent_token",
        scopes: ["worker:claim"],
        project_ids: [],
        read_only: false,
      },
      csrf_token: undefined,
    });
    const agentApi = createActionApi({
      getSession: vi.fn().mockResolvedValue(agentSession),
    });
    await renderOps(agentApi, "workers");
    expect(await screen.findByTestId("ops-forbidden")).toBeInTheDocument();
    expect(actionSlots("worker")).toHaveLength(0);
    expect(callCount(agentApi, "getWorkers")).toBe(0);
    expect(callCount(agentApi, "revokeWorker")).toBe(0);
  });

  it("keeps action dialogs on semantic theme tokens under a custom theme", async () => {
    const user = userEvent.setup();
    const preferences: AccountPreferencesView = {
      ...emptyPreferences(),
      theme_id: "ops-custom",
      custom_themes: [customThemeDocument()],
    };
    const api = createActionApi({
      getPreferences: vi.fn().mockResolvedValue({ preferences }),
    });
    await renderOps(api, "workers", { preferences });
    await screen.findByText("wsl-worker-1");
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("ops-custom"),
    );
    const slot = await findActionSlot("worker");
    await user.click(within(slot).getByRole("button", { name: "Revoke worker" }));
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    expect(dialog).toHaveClass("bg-overlay", "border-default", "text-primary");
    expect(dialog.querySelector("[data-slot='action-consequences']")).toHaveClass(
      "border-danger-border",
      "bg-danger-bg",
    );
    expect(dialog.querySelector("[data-action-confirm]")).toHaveClass("bg-danger");
    expect(dialog.style.color).toBe("");
    expect(dialog.style.backgroundColor).toBe("");
  });
});

import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { opsActionRenderer } from "../src/features/actions";
import { OpsApiError } from "../src/lib/api";
import type {
  DeployDrainView,
  DrainWaitRequest,
  OpsActionCall,
  OpsActionOptions,
  StartDrainRequest,
} from "../src/lib/types";
import { createActionApi } from "./p7_03_action_ui_helpers";
import {
  NOW,
  createFakeApi,
  createPreferencesCache,
  fixtureDeployDrain,
  makePatSession,
  networkError,
} from "./fakes";

function actionCall(
  data: DeployDrainView,
  options: { idempotentReplay?: boolean } = {},
): OpsActionCall<DeployDrainView> {
  return {
    data,
    idempotentReplay: options.idempotentReplay ?? false,
    requestId: "req-drain-test",
  };
}

function renderOverview(api: ReturnType<typeof createFakeApi>) {
  return render(
    <OpsApp
      api={api}
      initialView="overview"
      preferencesCache={createPreferencesCache()}
    />,
  );
}

describe("P7-05 deploy drain / maintenance panel", () => {
  it("shows drain state, starts with typed reason/note/timeout and updates panel state", async () => {
    const user = userEvent.setup();
    const startDeployDrain = vi.fn(
      async (
        input: StartDrainRequest,
        _options?: OpsActionOptions,
      ): Promise<OpsActionCall<DeployDrainView>> =>
        actionCall(
          fixtureDeployDrain({
            active: true,
            revision: 2,
            started_at: NOW,
            reason: input.reason,
            timeout_ms: input.timeout_ms,
            active_leases: 2,
            active_projects: 1,
            active_workers: 2,
          }),
        ),
    );
    const api = createFakeApi({ startDeployDrain });
    renderOverview(api);
    const panel = await screen.findByTestId("maintenance-drain");
    expect(within(panel).getByText("Deploy drain / Maintenance")).toBeInTheDocument();
    expect(await within(panel).findByText("Inactive")).toBeInTheDocument();
    expect(within(panel).getByText("Active leases")).toBeInTheDocument();
    expect(within(panel).getByText("Active projects")).toBeInTheDocument();
    expect(within(panel).getByText("Active workers")).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "Start drain" })).toBeEnabled();
    expect(within(panel).getByRole("button", { name: "Wait for drain" })).toBeEnabled();
    expect(within(panel).getByRole("button", { name: "Resume drain" })).toBeEnabled();
    expect(within(panel).getByRole("button", { name: "Abort drain" })).toBeEnabled();

    await user.click(within(panel).getByRole("button", { name: "Start drain" }));
    const dialog = await screen.findByTestId("maintenance-action-dialog");
    expect(dialog).toHaveAttribute("data-kind", "start");
    expect(within(dialog).getByText("Start deploy drain?")).toBeInTheDocument();
    expect(within(dialog).getByText(/Stops new claims and enqueues/)).toBeInTheDocument();
    expect(within(dialog).getByText(/automatic deployments/)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Reason type")).toHaveValue("deploy");
    await user.selectOptions(within(dialog).getByLabelText("Reason type"), "maintenance");
    await user.type(within(dialog).getByLabelText("Reason note (optional)"), "planned deploy window");
    await user.type(within(dialog).getByLabelText("Timeout in ms (optional)"), "30000");
    await user.click(within(dialog).getByRole("button", { name: "Start drain" }));

    await waitFor(() => expect(startDeployDrain).toHaveBeenCalledTimes(1));
    const [body, options] = startDeployDrain.mock.calls[0]!;
    expect(body).toEqual({ reason: "planned deploy window", timeout_ms: 30000 });
    expect(options?.idempotencyKey).toBeTruthy();
    expect(options?.expectedRevision).toBe(1);
    const receipt = await within(dialog).findByTestId("maintenance-receipt");
    expect(receipt).toHaveAttribute("data-kind", "start");
    expect(receipt).toHaveTextContent("Deploy drain started");
    expect(receipt).toHaveTextContent("Drain state: Draining");
    expect(receipt).toHaveTextContent("Revision: 2");
    expect(receipt).toHaveTextContent("Active leases: 2 · Projects: 1 · Workers: 2");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull());
    expect(within(panel).getByText("Draining")).toBeInTheDocument();
    expect(within(panel).getByText(/planned deploy window/)).toBeInTheDocument();
  });

  it("keeps maintenance on hold when the last lease ends before the delivery write", async () => {
    const user = userEvent.setup();
    const pending = fixtureDeployDrain({ active: true, revision: 3, started_at: NOW });
    const waitDeployDrain = vi.fn()
      .mockResolvedValueOnce(actionCall(pending))
      .mockResolvedValueOnce(actionCall({ ...pending, timed_out: true, timed_out_at: NOW }));
    renderOverview(createFakeApi({
      getDeployDrain: vi.fn().mockResolvedValue(pending),
      waitDeployDrain,
    }));
    const panel = await screen.findByTestId("maintenance-drain");
    const wait = async () => {
      await user.click(await within(panel).findByRole("button", { name: "Wait for drain" }));
      const dialog = await screen.findByTestId("maintenance-action-dialog");
      await user.click(within(dialog).getByRole("button", { name: "Wait" }));
      return within(dialog).findByTestId("maintenance-receipt");
    };
    const close = async () => {
      await user.click(screen.getByRole("button", { name: "Close" }));
      await waitFor(() => expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull());
    };
    const waiting = await wait();
    expect(waiting).toHaveTextContent("Active leases: 0");
    expect(waiting).toHaveTextContent("Drain state: Draining");
    expect(waiting).toHaveTextContent(/Wait for the server to confirm/);
    expect(waiting).not.toHaveClass("bg-success-bg");
    await close();
    expect(panel).toHaveTextContent(/Wait for the server to confirm/);
    const timeout = await wait();
    expect(timeout).toHaveClass("bg-warning-bg");
    expect(timeout).toHaveTextContent("Drain state: Timed out");
    expect(timeout).toHaveTextContent(/Postpone maintenance/);
    expect(timeout).not.toHaveTextContent(/active leases remaining/i);
    await close();
    expect(panel).toHaveTextContent(/Postpone maintenance/);
    expect(panel).not.toHaveTextContent(/Wait for the server to confirm/);
  });

  it("sends the typed reason when the start note is empty", async () => {
    const user = userEvent.setup();
    const startDeployDrain = vi.fn(
      async (
        input: StartDrainRequest,
        _options?: OpsActionOptions,
      ): Promise<OpsActionCall<DeployDrainView>> =>
        actionCall(
          fixtureDeployDrain({
            active: true,
            revision: 2,
            started_at: NOW,
            ...(input.reason ? { reason: input.reason } : {}),
          }),
        ),
    );
    const api = createFakeApi({ startDeployDrain });
    renderOverview(api);
    const panel = await screen.findByTestId("maintenance-drain");
    await within(panel).findByText("Inactive");
    await user.click(within(panel).getByRole("button", { name: "Start drain" }));
    const dialog = await screen.findByTestId("maintenance-action-dialog");
    await user.selectOptions(within(dialog).getByLabelText("Reason type"), "maintenance");
    await user.click(within(dialog).getByRole("button", { name: "Start drain" }));
    await waitFor(() => expect(startDeployDrain).toHaveBeenCalledTimes(1));
    expect(startDeployDrain.mock.calls[0]?.[0]).toEqual({ reason: "maintenance" });
  });

  it("discards a late wait receipt for a different maintenance window", async () => {
    const user = userEvent.setup();
    const active = fixtureDeployDrain({ active: true, revision: 3, started_at: NOW });
    const getDeployDrain = vi.fn().mockResolvedValueOnce(active).mockResolvedValue({
      ...active, revision: 5, reason: "separate maintenance",
    });
    const waitDeployDrain = vi.fn().mockResolvedValue(
      actionCall({ ...active, revision: 5, drained: true, drained_at: NOW }),
    );
    renderOverview(createFakeApi({ getDeployDrain, waitDeployDrain }));
    const panel = await screen.findByTestId("maintenance-drain");
    await user.click(await within(panel).findByRole("button", { name: "Wait for drain" }));
    const dialog = await screen.findByTestId("maintenance-action-dialog");
    await user.click(within(dialog).getByRole("button", { name: "Wait" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/maintenance window changed/i);
    expect(within(dialog).queryByTestId("maintenance-receipt")).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Wait" })).toBeDisabled();
    await user.click(within(dialog).getByRole("button", {name: "Cancel"}));
    expect(await within(panel).findByText(/separate maintenance/i)).toBeVisible();
    expect(panel).toHaveTextContent("Revision: 5");
    expect(panel).not.toHaveTextContent("Drained");
  });

  it("requires a fresh confirmation after another operator replaces the maintenance window", async () => {
    const user = userEvent.setup();
    const getDeployDrain = vi.fn()
      .mockResolvedValueOnce(fixtureDeployDrain({ active: true, revision: 6 }))
      .mockResolvedValue(fixtureDeployDrain({ active: true, revision: 8, reason: "new deployment" }));
    const resumeDeployDrain = vi.fn()
      .mockRejectedValueOnce(new OpsApiError(409, { code: "revision_conflict", message: "Conflict" }))
      .mockResolvedValue(actionCall(fixtureDeployDrain({ active: false, revision: 9 })));
    renderOverview(createFakeApi({ getDeployDrain, resumeDeployDrain }));
    const panel = await screen.findByTestId("maintenance-drain");
    const resume = async () => {
      await user.click(await within(panel).findByRole("button", { name: "Resume drain" }));
      const dialog = await screen.findByTestId("maintenance-action-dialog");
      await user.click(within(dialog).getByRole("button", { name: "Resume drain" }));
      return within(dialog);
    };
    const first = await resume();
    expect(await first.findByRole("alert")).toHaveTextContent(/maintenance window changed/i);
    expect(first.getByRole("button", { name: "Resume drain" })).toBeDisabled();
    expect(first.queryByTestId("maintenance-receipt")).toBeNull();
    await user.click(first.getByRole("button", { name: "Cancel" }));
    expect(await within(panel).findByText(/new deployment/)).toBeVisible();
    const second = await resume();
    expect(await second.findByTestId("maintenance-receipt")).toHaveTextContent("Revision: 9");
    expect(resumeDeployDrain.mock.calls.map(([options]) => options.expectedRevision)).toEqual([6, 8]);
    expect(panel).toHaveTextContent("Inactive");
  });

  it("waits, resumes and aborts with confirmations, timeout validation and receipts", async () => {
    const user = userEvent.setup();
    const activeDrain = fixtureDeployDrain({
      active: true,
      revision: 2,
      started_at: NOW,
      reason: "deploy",
      timeout_ms: 60000,
      active_leases: 2,
      active_projects: 1,
      active_workers: 2,
    });
    const waitDeployDrain = vi.fn(
      async (
        input: DrainWaitRequest = {},
        _options?: OpsActionOptions,
      ): Promise<OpsActionCall<DeployDrainView>> =>
        actionCall(
          fixtureDeployDrain({
            active: true,
            drained: true,
            revision: 2,
            started_at: NOW,
            drained_at: NOW,
            timeout_ms: input.timeout_ms ?? 5000,
            reason: "deploy",
          }),
        ),
    );
    const resumeDeployDrain = vi.fn(
      async (_options?: OpsActionOptions): Promise<OpsActionCall<DeployDrainView>> =>
        actionCall(
          fixtureDeployDrain({
            active: false,
            revision: 3,
            resumed_at: NOW,
            reason: "deploy",
          }),
        ),
    );
    const abortDeployDrain = vi.fn(
      async (_options?: OpsActionOptions): Promise<OpsActionCall<DeployDrainView>> =>
        actionCall(
          fixtureDeployDrain({
            active: false,
            revision: 3,
            resumed_at: NOW,
            reason: "deploy",
          }),
        ),
    );
    const api = createFakeApi({
      getDeployDrain: vi.fn().mockResolvedValue(activeDrain),
      waitDeployDrain,
      resumeDeployDrain,
      abortDeployDrain,
    });
    renderOverview(api);
    const panel = await screen.findByTestId("maintenance-drain");
    expect(await within(panel).findByText("Draining")).toBeInTheDocument();
    expect(within(panel).getByText(/60,000 ms/)).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Wait for drain" }));
    let dialog = await screen.findByTestId("maintenance-action-dialog");
    expect(dialog).toHaveAttribute("data-kind", "wait");
    expect(within(dialog).getByText("Wait for deploy drain?")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Wait timeout in ms")).toHaveValue("5000");
    await user.clear(within(dialog).getByLabelText("Wait timeout in ms"));
    await user.type(within(dialog).getByLabelText("Wait timeout in ms"), "1000");
    await user.click(within(dialog).getByRole("button", { name: "Wait" }));
    await waitFor(() => expect(waitDeployDrain).toHaveBeenCalledTimes(1));
    expect(waitDeployDrain.mock.calls[0]?.[0]).toEqual({ timeout_ms: 1000 });
    expect(waitDeployDrain.mock.calls[0]?.[1]?.idempotencyKey).toBeTruthy();
    expect(waitDeployDrain.mock.calls[0]?.[1]?.expectedRevision).toBe(2);
    let receipt = await within(dialog).findByTestId("maintenance-receipt");
    expect(receipt).toHaveTextContent("Deploy drain wait finished");
    expect(receipt).toHaveTextContent("Drain state: Drained");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull());
    expect(within(panel).getByText("Drained")).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Resume drain" }));
    dialog = await screen.findByTestId("maintenance-action-dialog");
    expect(dialog).toHaveAttribute("data-kind", "resume");
    expect(within(dialog).getByText("Resume deploy drain?")).toBeInTheDocument();
    expect(within(dialog).getByText(/allows new claims and enqueues/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Resume drain" }));
    await waitFor(() => expect(resumeDeployDrain).toHaveBeenCalledTimes(1));
    expect(resumeDeployDrain.mock.calls[0]?.[0]?.idempotencyKey).toBeTruthy();
    expect(resumeDeployDrain.mock.calls[0]?.[0]?.expectedRevision).toBe(2);
    receipt = await within(dialog).findByTestId("maintenance-receipt");
    expect(receipt).toHaveTextContent("Deploy drain resumed");
    expect(receipt).toHaveTextContent("Drain state: Inactive");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull());
    expect(within(panel).getByText("Inactive")).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Abort drain" }));
    dialog = await screen.findByTestId("maintenance-action-dialog");
    expect(dialog).toHaveAttribute("data-kind", "abort");
    expect(dialog).toHaveAttribute("data-destructive", "true");
    expect(within(dialog).getByText("Abort deploy drain?")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Abort drain" }));
    await waitFor(() => expect(abortDeployDrain).toHaveBeenCalledTimes(1));
    expect(abortDeployDrain.mock.calls[0]?.[0]?.idempotencyKey).toBeTruthy();
    expect(abortDeployDrain.mock.calls[0]?.[0]?.expectedRevision).toBe(3);
    receipt = await within(dialog).findByTestId("maintenance-receipt");
    expect(receipt).toHaveTextContent("Deploy drain aborted");
  });

  it("validates timeout and note bounds locally before calling the API", async () => {
    const user = userEvent.setup();
    const startDeployDrain = vi.fn();
    const waitDeployDrain = vi.fn();
    const api = createFakeApi({ startDeployDrain, waitDeployDrain });
    renderOverview(api);
    const panel = await screen.findByTestId("maintenance-drain");
    await within(panel).findByText("Inactive");

    await user.click(within(panel).getByRole("button", { name: "Start drain" }));
    let dialog = await screen.findByTestId("maintenance-action-dialog");
    await user.type(within(dialog).getByLabelText("Timeout in ms (optional)"), "0");
    await user.click(within(dialog).getByRole("button", { name: "Start drain" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Enter a positive timeout in milliseconds.",
    );
    expect(startDeployDrain).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull());

    await user.click(within(panel).getByRole("button", { name: "Wait for drain" }));
    dialog = await screen.findByTestId("maintenance-action-dialog");
    await user.clear(within(dialog).getByLabelText("Wait timeout in ms"));
    await user.type(within(dialog).getByLabelText("Wait timeout in ms"), "300001");
    await user.click(within(dialog).getByRole("button", { name: "Wait" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Enter a positive timeout in milliseconds.",
    );
    expect(waitDeployDrain).not.toHaveBeenCalled();
  });

  it("shows localized errors and keeps the dialog open for retry", async () => {
    const user = userEvent.setup();
    const startDeployDrain = vi.fn().mockRejectedValueOnce(networkError());
    const api = createFakeApi({ startDeployDrain });
    renderOverview(api);
    const panel = await screen.findByTestId("maintenance-drain");
    await within(panel).findByText("Inactive");
    await user.click(within(panel).getByRole("button", { name: "Start drain" }));
    const dialog = await screen.findByTestId("maintenance-action-dialog");
    await user.click(within(dialog).getByRole("button", { name: "Start drain" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      /server is unreachable/i,
    );
    expect(screen.getByTestId("maintenance-action-dialog")).toBeInTheDocument();
  });

  it("gates drain mutations for read-only and scope-limited PATs while showing state", async () => {
    const user = userEvent.setup();
    const readOnlyApi = createFakeApi({
      getSession: vi
        .fn()
        .mockResolvedValue(makePatSession({ readOnly: true, scopes: ["ops:read"] })),
      getDeployDrain: vi
        .fn()
        .mockResolvedValue(fixtureDeployDrain({ active: true, revision: 4, reason: "deploy" })),
    });
    const first = renderOverview(readOnlyApi);
    const panel = await screen.findByTestId("maintenance-drain");
    expect(await within(panel).findByText("Draining")).toBeInTheDocument();
    const buttons = [
      within(panel).getByRole("button", { name: "Start drain" }),
      within(panel).getByRole("button", { name: "Wait for drain" }),
      within(panel).getByRole("button", { name: "Resume drain" }),
      within(panel).getByRole("button", { name: "Abort drain" }),
    ];
    for (const button of buttons) {
      expect(button).toBeDisabled();
      expect(button).toHaveAttribute("title", "Read-only token: mutating actions are disabled.");
    }
    expect(panel.querySelector("[data-slot='maintenance-locked']")).toHaveAttribute(
      "data-locked-reason",
      "read_only",
    );
    await user.click(buttons[0]!);
    expect(screen.queryByTestId("maintenance-action-dialog")).toBeNull();
    first.unmount();

    const scopeApi = createFakeApi({
      getSession: vi
        .fn()
        .mockResolvedValue(makePatSession({ readOnly: false, scopes: ["ops:read"] })),
    });
    renderOverview(scopeApi);
    const scopePanel = await screen.findByTestId("maintenance-drain");
    await within(scopePanel).findByText("Inactive");
    const start = within(scopePanel).getByRole("button", { name: "Start drain" });
    expect(start).toBeDisabled();
    expect(start).toHaveAttribute(
      "title",
      "A session or writable PAT with ops:action is required for actions.",
    );
    expect(scopePanel.querySelector("[data-slot='maintenance-locked']")).toHaveAttribute(
      "data-locked-reason",
      "missing_scope",
    );
  });

  it("keeps the existing Storage backup verify and restore-drill-plan actions available", async () => {
    const user = userEvent.setup();
    const api = createActionApi();
    render(
      <OpsApp
        api={api}
        initialView="storage"
        preferencesCache={createPreferencesCache()}
        renderAction={opsActionRenderer}
      />,
    );
    const backup = await screen.findByTestId("storage-backup");
    const slot = backup.querySelector<HTMLElement>(
      "[data-slot='ops-action-slot'][data-action-kind='backup']",
    );
    expect(slot).not.toBeNull();
    expect(within(slot!).getByRole("button", { name: "Verify backup" })).toBeInTheDocument();
    expect(
      within(slot!).getByRole("button", { name: "Restore drill plan" }),
    ).toBeInTheDocument();
    await user.click(within(slot!).getByRole("button", { name: "Restore drill plan" }));
    const dialog = await screen.findByTestId("reasoned-action-dialog");
    await user.click(within(dialog).getByRole("button", { name: "Generate plan" }));
    const receipt = await within(dialog).findByRole("status");
    expect(receipt).toHaveTextContent("Restore drill plan");
    expect(receipt).toHaveTextContent(
      "Automated drills use a disposable database and temporary artifact root only.",
    );
    expect(receipt).toHaveTextContent("Live or host restore requires explicit owner approval.");
    expect(receipt).toHaveTextContent("manifest_valid, core_table_counts");
    expect(receipt).toHaveTextContent("atrium-cli ops backup restore-drill");
  });
});

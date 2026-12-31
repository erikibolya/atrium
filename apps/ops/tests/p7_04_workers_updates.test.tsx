import { describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import { renderOpsApp } from "./render-ops-app";
import userEvent from "@testing-library/user-event";
import { OpsApp } from "../src/app/OpsApp";
import { opsActionRenderer } from "../src/features/actions";
import type {
  OpsActionCall,
  OpsActionOptions,
  ScheduleUpdateRequest,
  ScheduleUpdateResponse,
  SignedUpdateManifest,
  StaleBuildSnapshot,
} from "../src/lib/types";
import {
  NOW,
  PROJECT_ID,
  WORKER_ID,
  createFakeApi,
  createPreferencesCache,
  fixtureSignedUpdateManifest,
  fixtureStaleSnapshot,
  fixtureUpdateJobView,
  fixtureUpdateJobs,
  makePatSession,
  networkError,
} from "./fakes";

const FULL_COMMIT = "b".repeat(40);
const ARTIFACT_SHA = `sha256:${"c".repeat(64)}`;

function renderWorkers(api: ReturnType<typeof createFakeApi>, withActions = true) {
  return renderOpsApp(
    <OpsApp
      api={api}
      initialView="workers"
      preferencesCache={createPreferencesCache()}
      {...(withActions ? { renderAction: opsActionRenderer } : {})}
    />,
  );
}

function scheduleCall(data: ScheduleUpdateResponse, replay = false): OpsActionCall<ScheduleUpdateResponse> {
  return {
    data,
    idempotentReplay: replay,
    requestId: "req-schedule-test",
  };
}

describe("P7-04 workers update parity", () => {
  it("renders stale-build snapshot and update jobs, refetches job detail on inspect", async () => {
    const user = userEvent.setup();
    const getUpdateJob = vi.fn(async (jobId: string) =>
      fixtureUpdateJobView({
        job_id: jobId,
        status: "draining",
        target_version: "0.3.0",
        attempt: 2,
        drained: false,
      }),
    );
    const refreshStaleBuilds = vi.fn(async (): Promise<StaleBuildSnapshot> => {
      const snapshot = fixtureStaleSnapshot();
      snapshot.expected_version = "0.3.0";
      return snapshot;
    });
    const api = createFakeApi({ getUpdateJob, refreshStaleBuilds });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    const updates = await screen.findByTestId("worker-updates");
    expect(await within(updates).findByText("Stale builds")).toBeInTheDocument();
    expect(within(updates).getAllByText(/0\.2\.0/).length).toBeGreaterThan(0);
    expect(within(updates).getAllByText(/build_commit_mismatch/).length).toBeGreaterThan(0);
    expect(within(updates).getByText("Requested")).toBeInTheDocument();
    expect(within(updates).getByText("Failed")).toBeInTheDocument();
    expect(await within(updates).findByText("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a10")).toBeInTheDocument();

    await user.click(
      within(updates).getByRole("button", {
        name: "Inspect update job: 0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a10",
      }),
    );
    const dialog = await screen.findByTestId("update-job-detail-dialog");
    expect(await within(dialog).findByTestId("update-job-detail")).toHaveTextContent("Draining");
    expect(getUpdateJob).toHaveBeenCalledWith("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9a10", expect.any(Object));
    expect(within(dialog).getAllByText("0.3.0").length).toBeGreaterThan(0);
    expect(within(dialog).getAllByText(/https:\/\/updates\.atrium\.invalid\/worker-0\.2\.0\.bin/).length).toBeGreaterThan(0);
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("update-job-detail-dialog")).toBeNull());

    await user.click(within(updates).getByRole("button", { name: "Refresh stale builds" }));
    await waitFor(() => expect(refreshStaleBuilds).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(within(updates).getAllByText(/0\.3\.0/).length).toBeGreaterThan(0),
    );
  });

  it("requests an update from worker detail with a complete signed manifest payload and keeps revoke action", async () => {
    const user = userEvent.setup();
    const scheduleUpdate = vi.fn(
      async (
        input: ScheduleUpdateRequest,
        _options?: OpsActionOptions,
      ): Promise<OpsActionCall<ScheduleUpdateResponse>> =>
        scheduleCall({
          jobs: [
            fixtureUpdateJobView({
              worker_id: input.worker_ids[0]!,
              manifest: input.signed_manifest.manifest,
              target_version: input.signed_manifest.manifest.target_version,
              expected_commit: input.signed_manifest.manifest.expected_commit,
            }),
          ],
        }),
    );
    const api = createFakeApi({ scheduleUpdate });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detail = await screen.findByTestId("worker-detail");
    expect(within(detail).getByRole("button", { name: "Revoke worker" })).toBeInTheDocument();
    await user.click(within(detail).getByRole("button", { name: "Request update" }));
    const dialog = await screen.findByTestId("schedule-update-dialog");
    const workerCheckbox = within(dialog).getByRole("checkbox", { name: "wsl-worker-1" });
    expect(workerCheckbox).toBeChecked();
    expect(within(dialog).getByLabelText("Expected commit")).toHaveValue("abc1234");

    await user.type(within(dialog).getByLabelText("Update ID"), "upd-ui-1");
    await user.type(within(dialog).getByLabelText("Target version"), "0.2.0");
    await user.clear(within(dialog).getByLabelText("Expected commit"));
    await user.type(within(dialog).getByLabelText("Expected commit"), FULL_COMMIT);
    await user.type(within(dialog).getByLabelText("Signing key ID"), "release-key-1");
    await user.type(within(dialog).getByLabelText("Signature"), "fixture:v1:abcd");
    await user.type(
      within(dialog).getByLabelText("Artifact URL"),
      "https://updates.atrium.invalid/worker-0.2.0.bin",
    );
    await user.type(within(dialog).getByLabelText("Artifact SHA-256"), ARTIFACT_SHA);
    await user.type(within(dialog).getByLabelText("Artifact size (bytes)"), "12");
    await user.click(within(dialog).getByRole("button", { name: "Request update" }));

    await waitFor(() => expect(scheduleUpdate).toHaveBeenCalledTimes(1));
    const [input, options] = scheduleUpdate.mock.calls[0]!;
    expect(input.worker_ids).toEqual([WORKER_ID]);
    expect(input.signed_manifest.signing_key_id).toBe("release-key-1");
    expect(input.signed_manifest.signature).toBe("fixture:v1:abcd");
    expect(input.signed_manifest.manifest).toMatchObject({
      manifest_version: 1,
      update_id: "upd-ui-1",
      target_version: "0.2.0",
      expected_commit: FULL_COMMIT,
      worker: {
        version: "0.2.0",
        commit: FULL_COMMIT,
        artifact_url: "https://updates.atrium.invalid/worker-0.2.0.bin",
        sha256: ARTIFACT_SHA,
        size_bytes: 12,
      },
      restart_policy: "drain_then_restart",
      drain_timeout_ms: 60_000,
    });
    expect(input.signed_manifest.manifest.renderers.map((renderer) => renderer.name)).toEqual([
      "static-html",
      "playwright-web",
      "blazor-static",
    ]);
    expect(input.signed_manifest.manifest.renderers[0]?.protocol_versions).toEqual([1]);
    expect(input.signed_manifest.manifest.dependencies).toHaveLength(1);
    expect(options?.idempotencyKey).toBeTruthy();
    const receipt = await within(dialog).findByTestId("update-schedule-receipt");
    expect(receipt).toHaveAttribute("data-replay", "false");
    expect(receipt).toHaveTextContent("Update scheduled");
    expect(receipt).toHaveTextContent("Jobs created: 1");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("schedule-update-dialog")).toBeNull());
  });

  it("schedules from a pasted signed manifest JSON unchanged and displays replay receipts", async () => {
    const user = userEvent.setup();
    const signed: SignedUpdateManifest = fixtureSignedUpdateManifest();
    const scheduleUpdate = vi.fn(
      async (
        input: ScheduleUpdateRequest,
        _options?: OpsActionOptions,
      ): Promise<OpsActionCall<ScheduleUpdateResponse>> =>
        scheduleCall(
          {
            jobs: [
              fixtureUpdateJobView({
                worker_id: input.worker_ids[0]!,
                manifest: input.signed_manifest.manifest,
              }),
            ],
          },
          true,
        ),
    );
    const api = createFakeApi({ scheduleUpdate });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    await user.click(screen.getByRole("button", { name: "Schedule update" }));
    const dialog = await screen.findByTestId("schedule-update-dialog");
    await user.click(within(dialog).getByRole("checkbox", { name: "wsl-worker-1" }));
    await user.click(
      within(dialog).getByRole("textbox", { name: "Signed manifest JSON (optional)" }),
    );
    await user.paste(JSON.stringify(signed));
    await user.click(within(dialog).getByRole("button", { name: "Schedule update" }));

    await waitFor(() => expect(scheduleUpdate).toHaveBeenCalledTimes(1));
    const [input] = scheduleUpdate.mock.calls[0]!;
    expect(input).toEqual({ worker_ids: [WORKER_ID], signed_manifest: signed });
    const receipt = await within(dialog).findByTestId("update-schedule-receipt");
    expect(receipt).toHaveAttribute("data-replay", "true");
    expect(receipt).toHaveTextContent("Update schedule replay");
  });

  it("fails closed without sending when manifest input contains a private key or secret", async () => {
    const user = userEvent.setup();
    const scheduleUpdate = vi.fn();
    const api = createFakeApi({ scheduleUpdate });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    await user.click(screen.getByRole("button", { name: "Schedule update" }));
    const dialog = await screen.findByTestId("schedule-update-dialog");
    await user.click(within(dialog).getByRole("checkbox", { name: "wsl-worker-1" }));
    const textarea = within(dialog).getByRole("textbox", {
      name: "Signed manifest JSON (optional)",
    });
    await user.click(textarea);
    await user.paste('{"private_key":"SUPER_SECRET_KEY_MATERIAL","manifest":{}}');
    await user.click(within(dialog).getByRole("button", { name: "Schedule update" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(/Private keys and secrets must not be entered/i);
    expect(scheduleUpdate).not.toHaveBeenCalled();
    expect(textarea).toHaveValue("");
    expect(document.body.innerHTML).not.toContain("SUPER_SECRET_KEY_MATERIAL");
    expect(localStorage.length).toBe(0);
  });

  it("disables update management controls for a PAT without ops:admin or when read-only", async () => {
    const user = userEvent.setup();
    const api = createFakeApi({
      getSession: vi
        .fn()
        .mockResolvedValue(makePatSession({ readOnly: false, scopes: ["ops:read", "ops:action"] })),
    });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    const schedule = screen.getByRole("button", { name: "Schedule update" });
    expect(schedule).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detail = await screen.findByTestId("worker-detail");
    expect(within(detail).getByRole("button", { name: "Request update" })).toBeDisabled();
    const updates = await screen.findByTestId("worker-updates");
    expect(within(updates).getByRole("button", { name: "Refresh stale builds" })).toBeDisabled();
  });

  it("shows localized errors for job-detail and schedule failures", async () => {
    const user = userEvent.setup();
    const getUpdateJob = vi.fn().mockRejectedValueOnce(networkError());
    const scheduleUpdate = vi.fn().mockRejectedValueOnce(networkError());
    const api = createFakeApi({ getUpdateJob, scheduleUpdate, getStaleBuilds: vi.fn().mockResolvedValue(fixtureStaleSnapshot()) });
    await renderWorkers(api);
    await screen.findByText("wsl-worker-1");
    const updates = await screen.findByTestId("worker-updates");
    const jobs = await within(updates).findAllByText("Details");
    await user.click(jobs[0]!);
    const jobDialog = await screen.findByTestId("update-job-detail-dialog");
    expect(await within(jobDialog).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    await user.click(within(jobDialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("update-job-detail-dialog")).toBeNull());

    await user.click(screen.getByRole("button", { name: "Schedule update" }));
    const dialog = await screen.findByTestId("schedule-update-dialog");
    await user.click(within(dialog).getByRole("checkbox", { name: "wsl-worker-1" }));
    await user.click(
      within(dialog).getByRole("textbox", { name: "Signed manifest JSON (optional)" }),
    );
    await user.paste(JSON.stringify(fixtureSignedUpdateManifest()));
    await user.click(within(dialog).getByRole("button", { name: "Schedule update" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
    expect(screen.getByTestId("schedule-update-dialog")).toBeInTheDocument();
  });
});

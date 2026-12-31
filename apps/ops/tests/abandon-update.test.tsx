import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { OpsApp } from "../src/app/OpsApp";
import { WorkersView } from "../src/app/views/WorkersView";
import { OpsI18nProvider } from "../src/lib/i18n";
import { deriveOpsPermissions } from "../src/lib/permissions";
import { createOpsApi, OpsApiError } from "../src/lib/api";
import type { UpdateJobView } from "../src/lib/types";
import {
  createFakeApi, createPreferencesCache, fixtureUpdateJobView, fixtureWorkerDetail,
  fixtureWorkers, makeAdminSession, makePatSession, networkError, revokedError,
} from "./fakes";

const job = fixtureUpdateJobView({ status: "installed", installed_version: "0.2.0", attempt: 0 });
const failed = { ...job, status: "failed" as const, last_error_code: "operator_abandoned" };
const body = {
  worker_id: job.worker_id, expected_status: "installed" as const,
  attempt: 0, sha256: job.sha256, worker_stopped: true as const,
};
const legacy = { ...fixtureWorkerDetail(), status: "offline" as const, wire_status: "offline", active_leases: 0 };
const offline = { ...legacy, active_update_job_id: job.job_id, update_recovery_available: true };

it.each([
  {}, { active_update_job_id: job.job_id }, { update_recovery_available: true },
  { ...offline, update_recovery_available: false },
  { ...offline, update_recovery_available: JSON.parse('"true"') },
  { ...offline, active_update_job_id: "different" },
])("blocks recovery without explicit fresh approval for this job %#", async fields => {
  const abandonUpdate = vi.fn();
  const { dialog } = await open({ getWorkerDetail: async () => ({ ...legacy, ...fields }), abandonUpdate });
  await dialog.findByTestId("update-job-detail");
  expect(dialog.queryByRole("checkbox")).toBeNull();
  expect(dialog.queryByRole("button", { name: "Mark as failed" })).toBeNull();
  expect(abandonUpdate).not.toHaveBeenCalled();
});

it("inspects and recovers the selected worker's active job beyond 50 newer jobs", async () => {
  const user = userEvent.setup();
  let stored = job;
  const history = Array.from({ length: 50 }, (_, i) => ({
    ...failed, job_id: `newer-${i}`, worker_id: "another", created_at: "2026-12-16T00:00:00Z",
  }));
  const getWorkerDetail = vi.fn(async () => stored === job ? offline : legacy);
  const getUpdateJob = vi.fn(async () => stored);
  const abandonUpdate = vi.fn(async () => (stored = failed));
  const api = createFakeApi({
    listUpdateJobs: async () => ({ items: history }), getWorkerDetail, getUpdateJob, abandonUpdate,
  });
  render(<OpsApp api={api} initialView="workers" preferencesCache={createPreferencesCache()} />);
  await user.click(await screen.findByRole("button", { name: `Inspect worker: ${offline.name}` }));
  const name = `Inspect update job: ${job.job_id}`;
  const detail = within(await screen.findByTestId("worker-detail"));
  expect(detail.getByText("No jobs for this worker in the last 50 updates.")).toBeVisible();
  expect(within(screen.getByTestId("worker-updates")).queryByRole("button", { name })).toBeNull();
  await user.click(detail.getByRole("button", { name }));
  const dialog = within(await screen.findByRole("dialog"));
  await user.click(await dialog.findByRole("checkbox"));
  expect(getUpdateJob).toHaveBeenCalledExactlyOnceWith(job.job_id, expect.any(AbortSignal));
  expect(getWorkerDetail).toHaveBeenNthCalledWith(2, job.worker_id, expect.any(AbortSignal));
  await user.click(dialog.getByRole("button", { name: "Mark as failed" }));
  expect(await dialog.findByText("operator_abandoned")).toBeVisible();
  expect(abandonUpdate).toHaveBeenCalledExactlyOnceWith(job.job_id, body);
  await user.keyboard("{Escape}");
  expect(getWorkerDetail).toHaveBeenCalledTimes(3);
  expect(within(await screen.findByTestId("worker-detail")).queryByRole("button", { name })).toBeNull();
  expect(screen.getByRole("button", { name: "Back to worker list" })).toHaveFocus();
});

async function open(overrides: Parameters<typeof createFakeApi>[0] = {}) {
  const user = userEvent.setup();
  const api = createFakeApi({
    getWorkers: async () => ({ ...fixtureWorkers(), workers: [offline] }),
    listUpdateJobs: async () => ({ items: [job] }),
    getUpdateJob: async () => job,
    getWorkerDetail: async () => offline,
    ...overrides,
  });
  render(<OpsApp api={api} initialView="workers" preferencesCache={createPreferencesCache()} />);
  await user.click(await screen.findByRole("button", { name: `Inspect update job: ${job.job_id}` }));
  const dialog = within(await screen.findByRole("dialog"));
  return { user, dialog, api };
}

it("sends a single conditional POST and returns the direct job view", async () => {
  const transport = vi.fn(async () => ({ ok: true, status: 200, body: failed }));
  const api = createOpsApi(transport);
  expect(await api.abandonUpdate("job/id", body)).toEqual(failed);
  expect(transport).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
    method: "POST", path: "/api/v1/ops/updates/job%2Fid/abandon", body,
  }));
});

it("requires local checks and a stopped worker, serializes submission and refreshes both views", async () => {
  let stored = job;
  let finish!: (value: UpdateJobView) => void;
  const abandonUpdate = vi.fn(() => new Promise<UpdateJobView>(resolve => { finish = resolve; }));
  const { user, dialog, api } = await open({
    abandonUpdate, listUpdateJobs: async () => ({ items: [stored] }), getUpdateJob: async () => stored,
  });
  const submit = await dialog.findByRole("button", { name: "Mark as failed" });
  expect(submit).toBeDisabled();
  expect(dialog.getByText(/binary.*pending/i)).toBeVisible();
  await user.click(dialog.getByRole("checkbox", { name: /local receipts.*stopped.*failed/i }));
  await user.dblClick(submit);
  await user.keyboard("{Escape}");
  expect(submit).toBeDisabled();
  expect(abandonUpdate).toHaveBeenCalledExactlyOnceWith(job.job_id, body);
  stored = failed;
  await act(async () => finish(stored));
  expect(await dialog.findByText("operator_abandoned")).toBeVisible();
  expect(await within(screen.getByTestId("worker-updates")).findByText("Failed")).toBeVisible();
  expect(api.calls.filter(c => c.method === "getUpdateJob")).toHaveLength(2);
  expect(dialog.queryByRole("checkbox")).toBeNull();
});

it.each([
  { status: "idle" as const }, { active_leases: 1 }, { used_slots: 1 }, { wire_status: "online" },
])("blocks active workers even when the list says offline: %j", async change => {
  const { dialog } = await open({ getWorkerDetail: async () => ({ ...offline, ...change }) });
  expect(await dialog.findByText(/Only an offline worker/)).toBeVisible();
  expect(dialog.queryByRole("checkbox")).toBeNull();
});

it("blocks an old confirmation even if the tab was suspended", async () => {
  const abandonUpdate = vi.fn();
  const { user, dialog } = await open({ abandonUpdate });
  await user.click(await dialog.findByRole("checkbox"));
  const now = vi.spyOn(Date, "now").mockReturnValue(Date.now() + 120_000);
  try {
    await user.click(dialog.getByRole("button", { name: "Mark as failed" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("expired");
    expect(abandonUpdate).not.toHaveBeenCalled();
  } finally {
    now.mockRestore();
  }
});

it.each(["job", "worker", "worker detail"])("rejects a mismatched %s identity", async kind => {
  const { dialog } = await open({
    getUpdateJob: async () => ({
      ...job, job_id: kind === "job" ? "other" : job.job_id,
      worker_id: kind === "worker" ? "other" : job.worker_id,
    }),
    getWorkerDetail: async () => ({ ...offline, worker_id: kind === "worker detail" ? "other" : job.worker_id }),
  });
  expect(await dialog.findByRole("alert")).toHaveTextContent("Could not verify");
  expect(dialog.queryByRole("checkbox")).toBeNull();
});

it.each([failed, { ...job, attempt: -1 }, { ...job, sha256: "" }, { ...job, attempt: 1.5 }])(
  "never offers a write for terminal or malformed job %#", async detail => {
    const { dialog } = await open({ getUpdateJob: async () => detail });
    await dialog.findByTestId("update-job-detail");
    expect(dialog.queryByRole("checkbox")).toBeNull();
  },
);

it("keeps a read-only admin inspection read-only", async () => {
  const { dialog } = await open({
    getSession: async () => makePatSession({ readOnly: true, scopes: ["ops:admin"] }),
  });
  await dialog.findByTestId("update-job-detail");
  expect(dialog.queryByRole("checkbox")).toBeNull();
});

it("drops consent on permission loss and ignores a late auth failure from a replaced client", async () => {
  const user = userEvent.setup();
  const onAuthError = vi.fn(() => true);
  let reject!: (error: Error) => void;
  const api = createFakeApi({
    getUpdateJob: async () => job,
    getWorkerDetail: async () => offline,
    abandonUpdate: () => new Promise<UpdateJobView>((_, fail) => { reject = fail; }),
  });
  const view = (client: typeof api, canManageUpdates: boolean) => (
    <OpsI18nProvider locale="en">
      <WorkersView api={client} refreshKey={0} onAuthError={onAuthError}
        permissions={{ ...deriveOpsPermissions(makeAdminSession()), canManageUpdates }} />
    </OpsI18nProvider>
  );
  const { rerender } = render(view(api, true));
  await user.click(await screen.findByRole("button", { name: `Inspect update job: ${job.job_id}` }));
  await user.click(await screen.findByRole("checkbox"));
  rerender(view(api, false));
  await screen.findByTestId("update-job-detail");
  expect(screen.queryByRole("checkbox")).toBeNull();
  rerender(view(api, true));
  expect(await screen.findByRole("checkbox")).not.toBeChecked();
  await user.click(screen.getByRole("checkbox"));
  await user.click(screen.getByRole("button", { name: "Mark as failed" }));
  const replacement = createFakeApi();
  rerender(view(replacement, true));
  await act(async () => reject(revokedError()));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onAuthError).not.toHaveBeenCalled();
  expect(replacement.calls.some(c => c.method === "abandonUpdate")).toBe(false);
});

it.each(["conflict", "lost reply", "wrong receipt"])("requires a fresh read and confirmation after %s", async kind => {
  const getUpdateJob = vi.fn(async () => job);
  const abandonUpdate = vi.fn(async () => {
    if (kind === "conflict") throw new OpsApiError(409, null);
    if (kind === "lost reply") throw networkError();
    return { ...failed, attempt: 1 };
  });
  const { user, dialog } = await open({ getUpdateJob, abandonUpdate });
  await user.click(await dialog.findByRole("checkbox"));
  await user.click(dialog.getByRole("button", { name: "Mark as failed" }));
  expect(await dialog.findByRole("alert")).toBeVisible();
  expect(dialog.queryByRole("checkbox")).toBeNull();
  await user.click(dialog.getByRole("button", { name: "Reload job" }));
  expect(await dialog.findByRole("checkbox")).not.toBeChecked();
  expect(getUpdateJob).toHaveBeenCalledTimes(2);
  expect(abandonUpdate).toHaveBeenCalledTimes(1);
});

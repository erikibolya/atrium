import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { WorkersView } from "../src/app/views/WorkersView";
import { OpsI18nProvider } from "../src/lib/i18n";
import { OpsApiError, createOpsApi } from "../src/lib/api";
import { deriveOpsPermissions } from "../src/lib/permissions";
import type {
  OpsLoopItemView,
  OpsLoopListQuery,
  OpsLoopListView,
  OpsTransport,
  OpsTransportRequest,
} from "../src/lib/types";
import {
  NOW,
  PROJECT_ID,
  WORKER_ID,
  createFakeApi,
  fixtureWorkerDetail,
  fixtureWorkerProjectAllowResponse,
  makeAdminSession,
  makePatSession,
  networkError,
} from "./fakes";

const SECOND_PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e21";

function loopItem(
  projectId: string,
  projectName: string,
  state: OpsLoopItemView["state"],
  projectStatus: OpsLoopItemView["project_status"] = "active",
): OpsLoopItemView {
  return {
    project_id: projectId,
    project_name: projectName,
    project_status: projectStatus,
    state,
    counts: { queued: 0, ready: 0, running: 0, blocked: 0 },
    revision: 1,
    updated_at: NOW,
  };
}

function loopsFixture(): OpsLoopListView {
  return {
    server_time: NOW,
    items: [
      {
        project_id: PROJECT_ID,
        project_name: "P702 Project",
        project_status: "active",
        state: "paused",
        counts: { queued: 0, ready: 0, running: 0, blocked: 0 },
        revision: 1,
        updated_at: NOW,
      },
      {
        project_id: SECOND_PROJECT_ID,
        project_name: "Second Project",
        project_status: "active",
        state: "paused",
        counts: { queued: 0, ready: 0, running: 0, blocked: 0 },
        revision: 2,
        updated_at: NOW,
      },
      {
        project_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e22",
        project_name: "Busy Project",
        project_status: "active",
        state: "active",
        counts: { queued: 1, ready: 0, running: 0, blocked: 0 },
        revision: 1,
        updated_at: NOW,
      },
    ],
    has_more: false,
  };
}

function renderWorkers(api: ReturnType<typeof createFakeApi>, session = makeAdminSession()) {
  return render(
    <OpsI18nProvider locale="en">
      <WorkersView
        api={api}
        refreshKey={0}
        onAuthError={() => false}
        permissions={deriveOpsPermissions(session)}
      />
    </OpsI18nProvider>,
  );
}

async function openAllowDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Inspect worker: wsl-worker-1" }));
  const detail = await screen.findByTestId("worker-detail");
  await user.click(within(detail).getByTestId("worker-allow-project"));
  return screen.findByTestId("allow-worker-project-dialog");
}

describe("worker project allowlist UI", () => {
  it("selects one available paused project, requires both name confirmations and refreshes the saved list", async () => {
    const user = userEvent.setup();
    const server = fixtureWorkerDetail();
    let finish!: () => void;
    const pending = new Promise<void>((resolve) => { finish = resolve; });
    const allowWorkerProject = vi.fn(
      async (workerId: string, body: Parameters<ReturnType<typeof createFakeApi>["allowWorkerProject"]>[1]) => {
        await pending;
        server.project_allowlist = [
          ...server.project_allowlist,
          { project_id: body.project_id, name: body.confirm_project_name, status: "active" as const },
        ];
        return {
          data: fixtureWorkerProjectAllowResponse(workerId, body, {
            project_id: SECOND_PROJECT_ID,
            project_name: "Second Project",
          }),
          idempotentReplay: false,
          requestId: "req-project-allow",
        };
      },
    );
    const getWorkerDetail = vi.fn(async () => ({
      ...server,
      ...fixtureWorkerDetail(),
      project_allowlist: [...server.project_allowlist],
    }));
    const api = createFakeApi({
      getLoops: vi.fn().mockResolvedValue(loopsFixture()),
      getWorkerDetail,
      allowWorkerProject,
    });
    renderWorkers(api);
    const dialog = await openAllowDialog(user);

    expect(within(dialog).getByText(/Prepare the project clone on the worker first/i)).toBeVisible();
    const select = within(dialog).getByLabelText("Additional project");
    const optionLabels = Array.from(select.querySelectorAll("option")).map((option) => option.textContent);
    expect(optionLabels).toContain(`Second Project · Paused · ${SECOND_PROJECT_ID}`);
    expect(optionLabels.some((label) => label?.startsWith("P702 Project · Paused"))).toBe(false);
    expect(optionLabels.some((label) => label?.startsWith("Busy Project · Active"))).toBe(false);

    const submit = within(dialog).getByTestId("allow-worker-project-submit");
    expect(submit).toBeDisabled();
    await user.selectOptions(select, SECOND_PROJECT_ID);
    expect(within(dialog).getByTestId("allow-worker-project-names")).toHaveTextContent(
      "Project: Second Project · Worker: wsl-worker-1",
    );
    expect(within(dialog).getByTestId("allow-worker-project-id")).toHaveTextContent(
      `Project ID: ${SECOND_PROJECT_ID}`,
    );
    const projectConfirm = within(dialog).getByLabelText("Type the project name to confirm");
    const workerConfirm = within(dialog).getByLabelText("Type the worker name to confirm");
    await user.type(projectConfirm, "Wrong Project");
    await user.type(workerConfirm, "wsl-worker-1");
    expect(submit).toBeDisabled();
    await user.clear(projectConfirm);
    await user.type(projectConfirm, "Second Project");
    expect(submit).toBeEnabled();
    await user.clear(workerConfirm);
    await user.type(workerConfirm, "wrong-worker");
    expect(submit).toBeDisabled();
    await user.clear(workerConfirm);
    await user.type(workerConfirm, "wsl-worker-1");
    await user.selectOptions(within(dialog).getByLabelText("Reason"), "maintenance");

    const detailReads = () => api.calls.filter(({ method }) => method === "getWorkerDetail").length;
    const readsBefore = detailReads();
    await user.click(submit);
    expect(allowWorkerProject).toHaveBeenCalledWith(
      WORKER_ID,
      {
        reason_code: "maintenance",
        project_id: SECOND_PROJECT_ID,
        confirm_project_name: "Second Project",
        confirm_worker_name: "wsl-worker-1",
      },
      expect.objectContaining({ idempotencyKey: expect.any(String) }),
    );
    expect(within(dialog).getByTestId("allow-worker-project-submit")).toBeDisabled();
    expect(within(dialog).getByTestId("allow-worker-project-submit")).toHaveTextContent("Allowing…");

    finish();
    await waitFor(() => expect(detailReads()).toBeGreaterThan(readsBefore));
    await waitFor(() => expect(screen.queryByTestId("allow-worker-project-dialog")).not.toBeInTheDocument());
    const notice = await screen.findByTestId("worker-allow-project-notice");
    expect(notice).toHaveTextContent(/loop was not started/i);
    expect(notice).toHaveTextContent(/refreshed from the server/i);
    const allowlist = screen.getByTestId("worker-project-allowlist");
    expect(within(allowlist).getByText("P702 Project")).toBeVisible();
    expect(within(allowlist).getByText("Second Project")).toBeVisible();
  });

  it("shows a typed server error and keeps the existing allowlist unchanged", async () => {
    const user = userEvent.setup();
    const server = fixtureWorkerDetail();
    const allowWorkerProject = vi.fn().mockRejectedValue(
      new OpsApiError(409, {
        code: "conflict",
        message: "Target project loop must be paused or stopped.",
        details: { reason_code: "loop_not_paused" },
      }),
    );
    const api = createFakeApi({
      getLoops: vi.fn().mockResolvedValue(loopsFixture()),
      getWorkerDetail: vi.fn(async () => ({ ...server, project_allowlist: [...server.project_allowlist] })),
      allowWorkerProject,
    });
    renderWorkers(api);
    const dialog = await openAllowDialog(user);
    await user.selectOptions(within(dialog).getByLabelText("Additional project"), SECOND_PROJECT_ID);
    await user.type(within(dialog).getByLabelText("Type the project name to confirm"), "Second Project");
    await user.type(within(dialog).getByLabelText("Type the worker name to confirm"), "wsl-worker-1");
    await user.click(within(dialog).getByTestId("allow-worker-project-submit"));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The target project loop must be paused or stopped.",
    );
    expect(within(dialog).getByTestId("allow-worker-project-submit")).toBeEnabled();
    const allowlist = screen.getByTestId("worker-project-allowlist");
    expect(within(allowlist).getByText("P702 Project")).toBeVisible();
    expect(within(allowlist).queryByText("Second Project")).not.toBeInTheDocument();
  });

  it("disables the action for PAT credentials and surfaces network errors", async () => {
    const user = userEvent.setup();
    const pat = makePatSession({ readOnly: false, scopes: ["ops:action"] });
    const patApi = createFakeApi({ getLoops: vi.fn().mockResolvedValue(loopsFixture()) });
    const { unmount } = renderWorkers(patApi, pat);
    await user.click(await screen.findByRole("button", { name: "Inspect worker: wsl-worker-1" }));
    const detail = await screen.findByTestId("worker-detail");
    const disabledButton = within(detail).getByTestId("worker-allow-project");
    expect(disabledButton).toBeDisabled();
    expect(disabledButton).toHaveAttribute("title", "Only an interactive owner or admin session can allow a project.");
    unmount();

    const failingApi = createFakeApi({
      getLoops: vi.fn().mockResolvedValue(loopsFixture()),
      allowWorkerProject: vi.fn().mockRejectedValue(networkError()),
    });
    renderWorkers(failingApi);
    const dialog = await openAllowDialog(user);
    await user.selectOptions(within(dialog).getByLabelText("Additional project"), SECOND_PROJECT_ID);
    fireEvent.change(within(dialog).getByLabelText("Type the project name to confirm"), {
      target: { value: "Second Project" },
    });
    fireEvent.change(within(dialog).getByLabelText("Type the worker name to confirm"), {
      target: { value: "wsl-worker-1" },
    });
    await user.click(within(dialog).getByTestId("allow-worker-project-submit"));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(/server is unreachable/i);
  });

  it("follows next_cursor when a full first page has no eligible project", async () => {
    const user = userEvent.setup();
    const active = Array.from({ length: 200 }, (_, index) =>
      loopItem(
        `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(7000 + index).padStart(4, "0")}`,
        `Active ${index}`,
        "active",
      ),
    );
    const nextProjectId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e55";
    const getLoops = vi.fn(
      async (query: OpsLoopListQuery = {}): Promise<OpsLoopListView> => {
        if (!query.cursor) {
          return {
            server_time: NOW,
            items: active,
            next_cursor: "page-2",
            has_more: true,
          };
        }
        return {
          server_time: NOW,
          items: [loopItem(nextProjectId, "Next Page Project", "stopped")],
          has_more: false,
        };
      },
    );
    const api = createFakeApi({ getLoops });
    renderWorkers(api);
    const dialog = await openAllowDialog(user);
    const select = await within(dialog).findByLabelText("Additional project");
    await waitFor(() =>
      expect(
        Array.from(select.querySelectorAll("option")).map((option) => option.textContent),
      ).toContain(`Next Page Project · Stopped · ${nextProjectId}`),
    );
    expect(getLoops).toHaveBeenCalledTimes(2);
    expect(getLoops.mock.calls[0]?.[0]).toMatchObject({ limit: 200 });
    expect(getLoops.mock.calls[1]?.[0]).toMatchObject({ limit: 200, cursor: "page-2" });
    await user.selectOptions(select, nextProjectId);
    expect(within(dialog).getByTestId("allow-worker-project-id")).toHaveTextContent(
      `Project ID: ${nextProjectId}`,
    );
  });

  it("shows project IDs for identically named selectable projects in selection and confirmation", async () => {
    const user = userEvent.setup();
    const firstId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e61";
    const secondId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e62";
    const api = createFakeApi({
      getLoops: vi.fn().mockResolvedValue({
        server_time: NOW,
        items: [
          loopItem(firstId, "Atlas", "stopped"),
          loopItem(secondId, "Atlas", "stopped"),
        ],
        has_more: false,
      } satisfies OpsLoopListView),
    });
    renderWorkers(api);
    const dialog = await openAllowDialog(user);
    const select = await within(dialog).findByLabelText("Additional project");
    const optionLabels = Array.from(select.querySelectorAll("option")).map(
      (option) => option.textContent,
    );
    expect(optionLabels).toContain(`Atlas · Stopped · ${firstId}`);
    expect(optionLabels).toContain(`Atlas · Stopped · ${secondId}`);
    await user.selectOptions(select, secondId);
    expect(within(dialog).getByTestId("allow-worker-project-names")).toHaveTextContent(
      "Project: Atlas · Worker: wsl-worker-1",
    );
    expect(within(dialog).getByTestId("allow-worker-project-id")).toHaveTextContent(
      `Project ID: ${secondId}`,
    );
  });

  it("maps the typed allow-project API call with CSRF, idempotency and JSON body", async () => {
    const requests: OpsTransportRequest[] = [];
    const transport: OpsTransport = async (request) => {
      requests.push(request);
      return { ok: true, status: 200, body: fixtureWorkerProjectAllowResponse() };
    };
    const api = createOpsApi(transport);
    await api.allowWorkerProject(
      "worker/with space",
      {
        reason_code: "maintenance",
        note: "second project",
        project_id: SECOND_PROJECT_ID,
        confirm_project_name: "Second Project",
        confirm_worker_name: "wsl-worker-1",
      },
      { idempotencyKey: "allow-key-1", csrfToken: "TEST_CSRF" },
    );
    expect(requests[0]).toMatchObject({
      method: "POST",
      path: "/api/v1/ops/actions/workers/worker%2Fwith%20space/project-allowlist",
      headers: {
        Accept: "application/json",
        "Content-Type": "application/json",
        "Idempotency-Key": "allow-key-1",
        "X-CSRF-Token": "TEST_CSRF",
      },
      body: {
        reason_code: "maintenance",
        note: "second project",
        project_id: SECOND_PROJECT_ID,
        confirm_project_name: "Second Project",
        confirm_worker_name: "wsl-worker-1",
      },
    });
  });
});

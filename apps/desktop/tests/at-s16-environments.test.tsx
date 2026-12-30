import { describe, expect, it, vi } from "vitest";
import { QueryClient } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { queryKeys, RealtimeQueryBridge } from "../src/lib/events/reconcile";
import type { EventEnvelope } from "../src/lib/events/types";
import {
  HubModule,
  createHubApi,
  createFetchTransport,
  type HubApi,
} from "../src/modules/hub";
import type {
  EnvironmentCandidateView,
  EnvironmentDeploymentEventView,
  EnvironmentDeploymentView,
  EnvironmentView,
} from "../src/modules/hub/environments";
import { HubApiError, type AccountPreferencesView, type PreferencesCache } from "../src/modules/hub/types";
import {
  PROJECT_ID,
  TASK_ID,
  createFakeHubApi,
  loadBoardFixture,
  makePreferences,
  makeSession,
} from "./p6_03_fakes";

const ALPHA_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e61";
const BETA_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e62";
const PROD_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e63";
const ALPHA_DEPLOYMENT = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e71";
const BETA_DEPLOYMENT = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e72";
const PROD_DEPLOYMENT_OLD = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e73";
const PROD_DEPLOYMENT_CURRENT = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e74";
const COMMIT_A = "a".repeat(40);
const COMMIT_B = "b".repeat(40);

function memoryCache(initial?: AccountPreferencesView): PreferencesCache {
  let stored: AccountPreferencesView | null = initial ? JSON.parse(JSON.stringify(initial)) : null;
  return {
    load: () => (stored ? JSON.parse(JSON.stringify(stored)) : null),
    save: (value) => {
      stored = JSON.parse(JSON.stringify(value)) as AccountPreferencesView;
    },
    clear: () => {
      stored = null;
    },
  };
}

function sessionWithRole(role: "manager" | "member" | "viewer", principal?: Partial<ReturnType<typeof makeSession>["principal"]>) {
  const base = makeSession({
    available_projects: [
      { id: PROJECT_ID, name: "Checkout Revamp", slug: "checkout-revamp", status: "active", role },
    ],
  });
  return { ...base, principal: { ...base.principal, ...(principal ?? {}) } };
}

function makeDeployment(
  id: string,
  environmentId: string,
  status: EnvironmentDeploymentView["status"],
  commitSha: string,
  extra: Partial<EnvironmentDeploymentView> = {},
): EnvironmentDeploymentView {
  const candidateId = environmentId === BETA_ID ? (extra.candidate_id ?? "candidate-1") : null;
  return {
    id,
    project_id: PROJECT_ID,
    environment_id: environmentId,
    source_type: candidateId ? "candidate" : "commit",
    source_ref: candidateId ? `candidate:${candidateId}` : null,
    commit_sha: commitSha,
    version_tag: "v1.0.0",
    status,
    requested_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    approved_by: null,
    reason: null,
    external_run_url: null,
    error: null,
    idempotency_key: `idem:${id}`,
    snapshot: {},
    candidate_id: candidateId,
    task_id: null,
    rollback_of_deployment_id: null,
    confirmed_commit_sha: status === "succeeded" ? commitSha : null,
    confirmed_version_tag: status === "succeeded"
      ? (extra.version_tag === undefined ? "v1.0.0" : extra.version_tag) : null,
    provider_status: status === "succeeded" ? "confirmed_success" : status,
    created_at: "2026-12-23T10:00:00.000Z",
    updated_at: "2026-12-23T10:00:00.000Z",
    started_at: "2026-12-23T10:00:00.000Z",
    finished_at: status === "succeeded" ? "2026-12-23T10:05:00.000Z" : null,
    ...extra,
  };
}

function environment(
  id: string,
  name: string,
  kind: EnvironmentView["kind"],
  extra: Partial<EnvironmentView> = {},
): EnvironmentView {
  return {
    id,
    project_id: PROJECT_ID,
    name,
    slug: name.toLowerCase(),
    kind,
    order: 1,
    url: `https://${name.toLowerCase()}.example.invalid`,
    target_branch: "dev",
    target_tag: null,
    deploy_policy:
      kind === "production" ? "approval" : kind === "alpha" ? "auto" : "manual",
    provider_config: {
        provider: "gitea_actions",
        base_url: "https://gitea.example.invalid",
        repository: "atrium/example",
        secret_ref: "secret://atrium/gitea-token",
      },
    required_approvals: 1,
    protected: kind === "production",
    current_deployment_id: null,
    status: "active",
    revision: 1,
    created_at: "2026-12-23T10:00:00.000Z",
    updated_at: "2026-12-23T10:00:00.000Z",
    last_deployment: null,
    ...extra,
  };
}

function betaWithDeployment(row: EnvironmentDeploymentView) {
  return environment(BETA_ID, "Beta", "beta", {
    current_deployment_id: row.id, current_deployment: row, last_deployment: row,
  });
}

function candidate(id: string, name: string): EnvironmentCandidateView {
  return {
    id,
    project_id: PROJECT_ID,
    environment_id: BETA_ID,
    name,
    status: "frozen",
    digest: "d".repeat(64),
    manifest: {
      name,
      head_commit: COMMIT_A,
      tasks: [{ task_id: TASK_ID, merge_commit: COMMIT_A, base_commit: COMMIT_B, head_commit: COMMIT_A }],
      test_summary: "cargo test: 42 passed",
      digest: "d".repeat(64),
      verified: true, selection_contiguous: true, tree_sha: COMMIT_B,
      artifact_digest: `sha256:${"e".repeat(64)}`, request_digest: "f".repeat(64),
      base_commit: COMMIT_B, verified_ancestors: [COMMIT_A, COMMIT_B],
    },
    created_by: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99",
    created_at: "2026-12-23T10:00:00.000Z",
    frozen_at: "2026-12-23T10:00:00.000Z",
    promoted_deployment_id: null,
  };
}

async function openEnvironments(
  api: ReturnType<typeof createFakeHubApi>,
  locale: "en" | "cs" = "en",
  queryClient?: QueryClient,
) {
  const user = userEvent.setup({ delay: null });
  const cache = memoryCache({ ...makePreferences(), locale });
  render(<HubModule api={api} preferencesCache={cache} {...(queryClient ? { queryClient } : {})} />);
  await act(async () => {});
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("tab", { name: locale === "cs" ? /Prostředí/ : /Environments/ }));
  const panel = await screen.findByRole("region", {
    name: locale === "cs" ? "Správa prostředí" : "Environment Management",
  });
  return { user, panel };
}

const observedProvider = {
  provider: "gitea_actions", base_url: "https://git.example.test", repository: "org/repo",
  ref: "dev", workflow: "ci.yml", image_repository: "registry.example.test/org/web",
  secret_ref: "secret://atrium/gitea-read",
  observe_push: {
    publish_job: "Publish image", evidence_url: "https://check.example.test/receipts",
    readiness_url: "https://alpha.example.invalid/ready", secret_ref: "secret://atrium/receipts",
  },
};

describe("AT-S16 Environment Management desktop UI", () => {
  const observation = {
    environment_id: ALPHA_ID, environment_name: "Alpha", commit_sha: COMMIT_B,
    stage: "publish", reason: "netsdk1152", run_id: 318, run_attempt: 2,
    external_run_url: "https://git.example.test/org/repo/actions/runs/318/attempts/2",
    updated_at: "2026-12-26T09:00:00Z",
  } as const;
  const runLabel = `Run #${observation.run_id} · attempt ${observation.run_attempt}`;

  it("observes push failures without offering another deployment or losing the last confirmed version", async () => {
    const live = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A);
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      current_deployment_id: live.id, current_deployment: live, last_deployment: live,
      provider_config: observedProvider, push_observation: observation,
    });
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager"), preferences: makePreferences({ locale: "cs" }), environments: [alpha],
        environmentDeployments: { [ALPHA_ID]: [live] } },
    });
    const { panel } = await openEnvironments(api, "cs");
    const problem = await within(panel).findByText(/NETSDK1152/);
    const card = problem.closest("article") as HTMLElement;
    expect(card.textContent).toContain("Publikace image");
    expect(card.textContent).toContain("bbbbbbbbbbbb");
    expect(card.textContent).toContain("aaaaaaaaaaaa");
    const run = within(card).getByRole("link", { name: /318.*2/ });
    expect(run).toHaveAttribute("href", observation.external_run_url);
    expect(run).toHaveAttribute("rel", "noreferrer");
    expect(card.querySelector("[data-environment-deploy],[data-environment-edit],[data-environment-delete]")).toBeNull();
    expect(within(panel).queryByRole("button", { name: /Vrátit nasazení|Rollback/ })).toBeNull();
  });

  it("refreshes each push observation at the same environment revision and ignores event replay", async () => {
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      revision: 7, provider_config: observedProvider,
      push_observation: { ...observation, stage: "push_ci", reason: "ci_pending" },
    });
    const api = createFakeHubApi({ state: { session: sessionWithRole("manager"), environments: [alpha] } });
    const cache = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
    const bridge = new RealtimeQueryBridge(cache);
    const { panel } = await openEnvironments(api, "en", cache);
    await within(panel).findByText("Checks are in progress.");
    const update = (seq: number, status: NonNullable<EnvironmentView["push_observation"]>) => {
      api.state.environments[0] = { ...alpha, push_observation: status };
      bridge.apply({
        id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e${seq}`, seq, stream_id: `project:${PROJECT_ID}`,
        type: "environment.push_observed", version: 1, project_id: PROJECT_ID, occurred_at: status.updated_at,
        resource: { kind: "environment", id: ALPHA_ID, revision: alpha.revision },
        actor: { kind: "system", id: "system" },
        payload: { environment_id: ALPHA_ID, task_id: TASK_ID, stage: status.stage, reason: status.reason },
      });
    };
    update(11, observation);
    await within(panel).findByText(/NETSDK1152/);
    update(12, { ...observation, stage: "activation", reason: "digest_mismatch" });
    await within(panel).findByText(/running image does not match/i);
    expect(within(panel).queryByText(/NETSDK1152/)).toBeNull();
    const requests = api.calls.filter(call => call.method === "listEnvironments").length;
    update(12, observation);
    expect(api.calls.filter(call => call.method === "listEnvironments")).toHaveLength(requests);
    expect(within(panel).getByText(/running image does not match/i)).toBeVisible();
  });

  it("shows why push activation is waiting on the task and never claims it is deployed", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"),
      taskDeployments: { [TASK_ID]: {
        task_id: TASK_ID, project_id: PROJECT_ID, task_status: "done", deployed: false, deployments: [],
        checkout_sync_needs_attention: false, checkout_sync_status: "succeeded",
        push_observations: [{ ...observation, stage: "activation", reason: "digest_mismatch" }],
      } },
    } });
    const user = userEvent.setup({ delay: null });
    render(<HubModule api={api} preferencesCache={memoryCache(makePreferences())} />);
    await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("heading", { name: "Deployment status" });
    const section = document.querySelector("[data-task-deployments='true']") as HTMLElement;
    expect(within(section).getByText("Not deployed")).toBeVisible();
    expect(within(section).getByText(/running image does not match/i)).toBeVisible();
    expect(section.textContent).toContain("Alpha");
    expect(section.textContent).toContain("bbbbbbbbbbbb");
    expect(within(section).getByRole("link", { name: runLabel })).toHaveAttribute("href", observation.external_run_url);
  });

  it.each([
    "https://git.example.test/org/repo/actions/runs/318/attempts/1",
    "https://git.example.test/org/repo/actions/runs/318/attempts/2?token=PRIVATE_SENTINEL",
    "https://PRIVATE_SENTINEL@git.example.test/org/repo/actions/runs/318/attempts/2",
    "javascript:alert('PRIVATE_SENTINEL')",
  ])("keeps the run label as plain text for an unsafe or mismatched attempt: %s", async (url) => {
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      provider_config: observedProvider, push_observation: { ...observation, external_run_url: url },
    });
    const api = createFakeHubApi({ state: { session: sessionWithRole("manager"), environments: [alpha] } });
    const { panel } = await openEnvironments(api);
    const problem = await within(panel).findByText(/NETSDK1152/);
    const card = problem.closest("article") as HTMLElement;
    expect(within(card).getByText(runLabel)).toBeVisible();
    expect(within(card).queryByRole("link", { name: runLabel })).toBeNull();
    expect(card.innerHTML).not.toContain("PRIVATE_SENTINEL");
  });

  it("lets a signed-in owner select push observation and reopens the saved evidence source", async () => {
    const session = sessionWithRole("manager");
    session.account!.global_role = "owner";
    const { observe_push, ...base } = observedProvider;
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", { provider_config: base });
    const api = createFakeHubApi({ state: { session, environments: [alpha] } });
    const { user, panel } = await openEnvironments(api);
    const edit = async () => {
      await user.click(await within(panel).findByRole("button", { name: "Edit" }));
      return within(await screen.findByRole("dialog"));
    };
    const form = await edit();
    await user.click(form.getByRole("checkbox", { name: "Watch existing push workflow" }));
    for (const [label, value] of [
      ["Publish job", observe_push.publish_job], ["Evidence URL", observe_push.evidence_url],
      ["Readiness URL", observe_push.readiness_url], ["Evidence key reference", observe_push.secret_ref],
    ] as const) {
      await user.type(form.getByLabelText(label), value);
    }
    await user.click(form.getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(api.state.environments[0]?.provider_config).toEqual(observedProvider));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(panel.querySelector("[data-environment-deploy]")).toBeNull();
    const reopened = await edit();
    expect(reopened.getByRole("checkbox", { name: "Watch existing push workflow" })).toBeChecked();
    expect(reopened.getByLabelText("Evidence URL")).toHaveValue(observe_push.evidence_url);
    await user.click(reopened.getByRole("checkbox", { name: "Watch existing push workflow" }));
    expect(reopened.getByLabelText("Deploy policy")).toHaveValue("manual");
    expect(reopened.getByText(/will require a manual request/)).toBeVisible();
    await user.click(reopened.getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(api.state.environments[0]?.provider_config).toEqual(base));
    expect(api.state.environments[0]?.deploy_policy).toBe("manual");
    expect(api.calls.some((call) => call.method === "triggerDeployment")).toBe(false);
  });

  it("restores edited targets when watch mode is deselected before saving", async () => {
    const session = sessionWithRole("manager");
    session.account!.global_role = "owner";
    const { observe_push: _watch, ...base } = observedProvider;
    const provider = { ...base, candidate_workflow: "build.yml", ref: "integration" };
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      target_tag: "build-1", target_branch: "integration", protected: true, deploy_policy: "manual",
      provider_config: provider,
    });
    const api = createFakeHubApi({ state: { session, environments: [alpha] } });
    const { user, panel } = await openEnvironments(api);
    await user.click(await within(panel).findByRole("button", { name: "Edit" }));
    const form = within(await screen.findByRole("dialog"));
    const toggle = form.getByRole("checkbox", { name: "Watch existing push workflow" });
    await user.type(form.getByLabelText("Target branch"), "-next");
    await user.click(toggle);
    expect(form.getByLabelText("Target branch")).toHaveValue("dev");
    expect(form.getByLabelText("Target tag")).toBeDisabled();
    await user.click(toggle);
    expect(form.getByLabelText("Target branch")).toHaveValue("integration-next");
    expect(form.getByLabelText("Target tag")).toHaveValue("build-1");
    expect(form.getByLabelText("Protected")).toBeChecked();
    expect(form.getByLabelText("Git ref")).toHaveValue("integration");
    await user.click(form.getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(api.state.environments[0]?.target_branch).toBe("integration-next"));
    expect(api.state.environments[0]).toMatchObject({
      target_tag: "build-1", protected: true, deploy_policy: "manual", provider_config: provider,
    });
  });

  it("shows service permissions and refreshes the measured check after a verification request", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"), preferences: makePreferences({ locale: "cs" }),
    } });
    const check = {
      key: "import", expected: "Two matching accounts", test: "Read and compare",
      service: { environment: "alpha", operation: "ledger.read", import: true },
      deployment_id: ALPHA_DEPLOYMENT, deployment_commit: COMMIT_B,
      environment_id: ALPHA_ID, outcome: "denied", reported_at: "2026-12-25T10:01:00Z",
      last_success: "2026-12-24T10:00:00Z", data_at_ms: null, fresh: true,
    };
    const item = {
      task_id: TASK_ID, title: "Ledger sync", status: "blocked", revision: 3, version: TASK_ID,
      build_commit: COMMIT_A, requested_at: "2026-12-25T10:00:00Z", accepted_at: null,
      reason: "goal_external_dependency", checks: [check],
    };
    api.listAcceptance = async () => [structuredClone(item)];
    api.repeatAcceptance = async (id, revision) => {
      expect([id, revision]).toEqual([TASK_ID, 3]);
      item.revision++;
      check.fresh = false;
    };
    const { user, panel } = await openEnvironments(api, "cs");
    const services = within(await within(panel).findByRole("region", { name: "Napojené služby" }));
    expect(await services.findByText("Ledger sync")).toBeVisible();
    expect(services.getByText("alpha · ledger.read")).toBeVisible();
    expect(services.getByTitle(COMMIT_B)).toHaveTextContent("bbbbbbbbbb");
    expect(services.getByTitle(COMMIT_A)).toBeVisible();
    expect(services.getByText(/Chybí oprávnění k operaci/)).toBeVisible();
    expect(services.getByText(/Poslední úspěch/)).toBeVisible();
    await user.click(services.getByRole("button", { name: "Ověřit znovu" }));
    expect(await services.findByText(/Neaktuální měření/)).toBeVisible();
    expect(await services.findByText(/Ověření vyžádáno/)).toBeVisible();
    cleanup();
    const viewer = createFakeHubApi({ state: { session: sessionWithRole("viewer") } });
    viewer.listAcceptance = api.listAcceptance;
    await openEnvironments(viewer);
    expect(await screen.findByText(/Operation not permitted/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Check again" })).toBeNull();
  });
  it("shows empty state, creates an environment, lists statuses and deploys through confirmation", async () => {
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager") },
    });
    const { user, panel } = await openEnvironments(api);
    expect(await within(panel).findByText("No environments configured yet.")).toBeInTheDocument();
    expect(panel.querySelector("[data-hub-state='empty']")).not.toBeNull();

    const addButtons = within(panel).getAllByRole("button", { name: "Add environment" });
    await user.click(addButtons[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    // Unsupported lane/policy combinations are disabled in the form: approval is production-only
    // and automatic is alpha-only.
    const initialPolicy = within(dialog).getByLabelText("Deploy policy") as HTMLSelectElement;
    expect(
      (within(initialPolicy).getByRole("option", { name: "Approval required" }) as HTMLOptionElement)
        .disabled,
    ).toBe(true);
    expect(
      (within(initialPolicy).getByRole("option", { name: "Automatic" }) as HTMLOptionElement)
        .disabled,
    ).toBe(true);
    await user.type(within(dialog).getByLabelText("Name"), "Alpha");
    await user.type(within(dialog).getByLabelText("Slug"), "alpha");
    await user.selectOptions(within(dialog).getByLabelText("Kind"), "alpha");
    await user.type(within(dialog).getByLabelText("Environment URL"), "https://alpha.example.invalid");
    await user.type(within(dialog).getByLabelText("Target branch"), "dev");
    await user.type(within(dialog).getByLabelText("Base URL"), "https://gitea.example.invalid");
    await user.type(within(dialog).getByLabelText("Repository"), "atrium/example");
    await user.type(
      within(dialog).getByLabelText(/Secret reference/),
      "secret://atrium/gitea-token",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(api.calls.find((call) => call.method === "createEnvironment")?.args[1]).toMatchObject({
      name: "Alpha",
      slug: "alpha",
      kind: "alpha",
      deploy_policy: "auto",
      provider_config: {
        provider: "gitea_actions",
        base_url: "https://gitea.example.invalid",
        repository: "atrium/example",
        secret_ref: "secret://atrium/gitea-token",
      },
    });
    const card = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    expect(within(card).getAllByText("Alpha").length).toBeGreaterThan(0);
    expect(within(card).getByText("https://alpha.example.invalid")).toBeInTheDocument();
    expect(within(card).getByText("Not deployed")).toBeInTheDocument();

    // Trigger a deployment from the dialog with exact commit sha.
    await user.click(within(card).getByRole("button", { name: "Deploy" }));
    const deployDialog = await screen.findByRole("dialog");
    await user.click(within(deployDialog).getByRole("button", { name: "Start deployment" }));
    expect(within(deployDialog).getByRole("alert")).toHaveTextContent(
      "Please correct the highlighted values.",
    );
    expect(api.calls.some((call) => call.method === "triggerEnvironmentDeployment")).toBe(false);
    await user.type(within(deployDialog).getByLabelText("Exact commit sha (40 or 64 hex)"), COMMIT_A);
    await user.type(within(deployDialog).getByLabelText("Version / tag (optional)"), "v1.0.0");
    await user.click(within(deployDialog).getByRole("button", { name: "Start deployment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "triggerEnvironmentDeployment")?.args[2]).toMatchObject({
      source_type: "commit",
      commit_sha: COMMIT_A,
      version_tag: "v1.0.0",
    });
    expect(await within(panel).findByText("Deployment requested")).toBeInTheDocument();
    await waitFor(() =>
      expect(panel.querySelector("[data-deployment-status='building']")).not.toBeNull(),
    );

    // Refresh applies provider confirmation -> succeeded and live version shown.
    const refreshButtons = within(panel).getAllByRole("button", { name: "Refresh status" });
    const lastRefresh = refreshButtons[refreshButtons.length - 1];
    expect(lastRefresh).toBeDefined();
    await user.click(lastRefresh as HTMLElement);
    await waitFor(() =>
      expect(panel.querySelector("[data-deployment-status='succeeded']")).not.toBeNull(),
    );
  }, 20_000);

  it("runs beta candidate picker, production approval and rollback with permission gating", async () => {
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      last_deployment: makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A),
      current_deployment_id: ALPHA_DEPLOYMENT,
    });
    const betaDeployment = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B, {
      version_tag: "beta-1",
    });
    const beta = betaWithDeployment(betaDeployment);
    const prodOld = makeDeployment(PROD_DEPLOYMENT_OLD, PROD_ID, "succeeded", COMMIT_A, {
      version_tag: "prod-1",
      updated_at: "2026-12-23T10:01:00.000Z",
    });
    const prodCurrent = makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "succeeded", COMMIT_B, {
      version_tag: "prod-2",
      updated_at: "2026-12-23T10:02:00.000Z",
    });
    const production = environment(PROD_ID, "Production", "production", {
      current_deployment_id: prodCurrent.id, current_deployment: prodCurrent,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha, beta, production],
        environmentDeployments: {
          [ALPHA_ID]: [alpha.last_deployment as EnvironmentDeploymentView],
          [BETA_ID]: [betaDeployment],
          [PROD_ID]: [prodCurrent, prodOld],
        },
        environmentCandidates: [candidate("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e81", "Beta frozen")],
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: prodCurrent,
            previous_succeeded_deployment: prodOld,
            requires_approval: true,
          },
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() =>
      expect(panel.querySelectorAll("[data-environment-id]").length).toBe(3),
    );

    // Beta picker selects done task, freezes candidate, promotes to beta.
    const betaSection = panel.querySelector("[data-beta-candidates='true']") as HTMLElement;
    expect(within(betaSection).getByText(/immutable candidate snapshot/)).toBeInTheDocument();
    await user.type(within(betaSection).getByLabelText("Candidate name"), "Beta UI");
    expect(panel).toHaveAttribute("data-update-pending", "true");
    await user.click(within(betaSection).getByLabelText(/Initial checkout audit/));
    await user.click(within(betaSection).getByLabelText("Candidate tests passed"));
    await user.type(within(betaSection).getByLabelText("Test evidence summary"), "cargo test: 55 passed");
    await user.click(within(betaSection).getByRole("button", { name: "Freeze candidate" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "createEnvironmentCandidate")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "createEnvironmentCandidate")?.args[1]).toMatchObject({
      name: "Beta UI",
      task_ids: ["0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45"],
      tests_passed: true,
      test_summary: "cargo test: 55 passed",
      environment_id: BETA_ID,
    });
    await waitFor(() =>
      expect(betaSection.querySelectorAll("[data-candidate-id]").length).toBeGreaterThanOrEqual(2),
    );
    const candidateCards = betaSection.querySelectorAll("[data-candidate-id]");
    await waitFor(() => expect(panel).not.toHaveAttribute("data-update-pending", "true"));
    const newCandidateCard = Array.from(candidateCards).find((element) =>
      element.textContent?.includes("Beta UI"),
    ) as HTMLElement;
    const dispatches = api.state.providerDispatches[BETA_ID] ?? 0;
    await user.click(within(newCandidateCard).getByRole("button", { name: "Promote to beta" }));
    expect(await within(panel).findByText("Beta deployment requested")).toBeVisible();
    expect(api.state.providerDispatches[BETA_ID]).toBe(dispatches + 1);
    expect(api.state.environmentDeployments[BETA_ID]?.[0]).toMatchObject({
      candidate_id: newCandidateCard.dataset.candidateId, status: "building",
    });

    // Production panel exposes confirm-with-reason flow and rejects empty reason.
    const productionCard = panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement;
    await waitFor(() =>
      expect(within(productionCard).getByRole("button", { name: "Deploy to production" })).toBeEnabled(),
    );
    expect(within(productionCard).getByText(/Latest stable beta snapshot/)).toBeInTheDocument();
    await user.click(within(productionCard).getByRole("button", { name: "Deploy to production" }));
    const prodDialog = await screen.findByRole("dialog");
    expect(within(prodDialog).getByText("Deploy to production?")).toBeInTheDocument();
    // The dialog freezes and displays the exact beta snapshot being confirmed.
    expect(within(prodDialog).getByText(/Frozen target snapshot/)).toBeInTheDocument();
    expect(prodDialog.querySelector(`[data-production-confirm-target="${BETA_DEPLOYMENT}"]`)).not.toBeNull();
    expect(within(prodDialog).getByText(COMMIT_B)).toBeInTheDocument();
    expect(within(prodDialog).getByText("beta-1")).toBeInTheDocument();
    const confirmButton = within(prodDialog).getByRole("button", { name: "Approve and deploy" });
    expect(confirmButton).toBeDisabled();
    await user.type(
      within(prodDialog).getByLabelText("Approval reason (required)"),
      "Verified beta snapshot",
    );
    await user.click(within(prodDialog).getByLabelText("I confirm this explicit production deployment"));
    expect(confirmButton).not.toBeDisabled();
    await user.click(confirmButton);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await within(panel).findByText("Production deployment requested")).toBeVisible();
    expect(api.calls.find((call) => call.method === "deployProduction")?.args[2]).toMatchObject({
      beta_deployment_id: BETA_DEPLOYMENT,
      reason: "Verified beta snapshot",
      confirmed: true,
      expected_revision: 1,
    });

    // The provider must finish the current deployment before we can restore an older one.
    await user.click(
      within(productionCard).getByRole("button", { name: "Show timeline for Production" }),
    );
    const request = api.state.environmentDeployments[PROD_ID]![0]!;
    expect(request).toMatchObject({ status: "building", source_ref: `beta:${BETA_DEPLOYMENT}` });
    const action = (id: string, name: string) =>
      within(panel.querySelector<HTMLElement>(`[data-deployment-id="${id}"]`)!).getByRole("button", { name });
    await waitFor(() => expect(action(request.id, "Refresh status")).toBeEnabled());
    expect(action(PROD_DEPLOYMENT_OLD, "Rollback")).toBeDisabled();
    expect(within(productionCard).getByRole("button", { name: "Deploy to production" })).toBeDisabled();
    await user.click(action(request.id, "Refresh status"));
    await waitFor(() => expect(productionCard.querySelector("[data-environment-current-deployment]"))
      .toHaveAttribute("data-environment-current-deployment", request.id));
    await waitFor(() => expect(action(PROD_DEPLOYMENT_OLD, "Rollback")).toBeEnabled());
    await user.click(action(PROD_DEPLOYMENT_OLD, "Rollback"));
    const rollbackDialog = await screen.findByRole("dialog");
    expect(within(rollbackDialog).getByText("Roll back to previous deployment?")).toBeInTheDocument();
    await user.type(within(rollbackDialog).getByLabelText("Rollback reason"), "Regression");
    await user.click(within(rollbackDialog).getByRole("button", { name: "Confirm rollback" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await within(panel).findByText("Rollback deployment requested")).toBeVisible();
    expect(
      api.calls.find((call) => call.method === "rollbackEnvironmentDeployment")?.args[2],
    ).toMatchObject({
      target_deployment_id: PROD_DEPLOYMENT_OLD,
      reason: "Regression",
      expected_revision: 2,
    });
    expect(api.state.environmentDeployments[PROD_ID]![0]).toMatchObject({
      status: "building", rollback_of_deployment_id: PROD_DEPLOYMENT_OLD, commit_sha: COMMIT_A, reason: "Regression",
    });
    expect(api.state.environments.find(env => env.id === PROD_ID)?.current_deployment_id).toBe(request.id);

    // Viewer is read-only: no add/edit/delete/deploy/production approval controls.
    cleanup();
    const viewerApi = createFakeHubApi({
      state: {
        session: sessionWithRole("viewer"),
        environments: [alpha, beta, production],
        environmentDeployments: {
          [ALPHA_ID]: [alpha.last_deployment as EnvironmentDeploymentView],
          [BETA_ID]: [betaDeployment],
          [PROD_ID]: [prodCurrent, prodOld],
        },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: prodCurrent,
            previous_succeeded_deployment: prodOld,
            requires_approval: true,
          },
        },
      },
    });
    const viewer = await openEnvironments(viewerApi);
    await waitFor(() =>
      expect(viewer.panel.querySelectorAll("[data-environment-id]").length).toBe(3),
    );
    expect(viewerApi.calls.some((call) => call.method === "listEnvironments")).toBe(true);
    expect(viewer.panel.querySelector("[data-environments-add]")).toBeNull();
    expect(viewer.panel.querySelector("[data-environment-deploy]")).toBeNull();
    expect(viewer.panel.querySelector("[data-environment-edit]")).toBeNull();
    expect(viewer.panel.querySelector("[data-production-deploy]")).toBeNull();
    const viewerProd = viewer.panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement;
    await waitFor(() =>
      expect(within(viewerProd).getByText(/Only project managers and owners/)).toBeInTheDocument(),
    );

    // Member can deploy non-production but cannot approve production.
    cleanup();
    const memberApi = createFakeHubApi({
      state: {
        session: sessionWithRole("member"),
        environments: [alpha, beta, production],
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: prodCurrent,
            previous_succeeded_deployment: prodOld,
            requires_approval: true,
          },
        },
      },
    });
    const member = await openEnvironments(memberApi);
    await waitFor(() =>
      expect(member.panel.querySelector("[data-environment-deploy]")).not.toBeNull(),
    );
    expect(member.panel.querySelector("[data-environments-add]")).toBeNull();
    const memberProd = member.panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement;
    await waitFor(() =>
      expect(within(memberProd).getByText(/Only project managers and owners/)).toBeInTheDocument(),
    );
    expect(member.panel.querySelector("[data-production-deploy]")).toBeNull();
  }, 20_000);

  it("retries the same promoted candidate after failure with exactly one new provider dispatch", async () => {
    const candidateId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e88";
    const beta = environment(BETA_ID, "Beta", "beta");
    const failedDeployment = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "failed", COMMIT_A, {
      source_type: "candidate",
      source_ref: `candidate:${candidateId}`,
      version_tag: "beta-retry",
      candidate_id: candidateId,
      error: "provider failed",
    });
    const failedCandidate = {
      ...candidate(candidateId, "Retryable beta"),
      status: "promoted" as const,
      promoted_deployment_id: failedDeployment.id,
    };
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [beta],
        environmentDeployments: { [BETA_ID]: [failedDeployment] },
        environmentCandidates: [failedCandidate],
        providerDispatches: { [BETA_ID]: 1 },
      },
    });
    const { user, panel } = await openEnvironments(api);
    const betaSection = panel.querySelector("[data-beta-candidates='true']") as HTMLElement;
    const card = (await waitFor(() => {
      const element = betaSection.querySelector(`[data-candidate-id="${candidateId}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    expect(card.getAttribute("data-candidate-status")).toBe("promoted");
    const retryButton = within(card).getByRole("button", { name: "Retry promotion" });
    expect(retryButton.getAttribute("data-candidate-promote-mode")).toBe("retry");
    await user.click(retryButton);
    await waitFor(() => expect(api.state.providerDispatches[BETA_ID]).toBe(2));
    expect(api.state.environmentDeployments[BETA_ID]).toHaveLength(2);
    const retryDeployment = api.state.environmentDeployments[BETA_ID]?.[0];
    expect(retryDeployment).toBeDefined();
    if (!retryDeployment) throw new Error("retry deployment missing");
    expect(retryDeployment.id).not.toBe(failedDeployment.id);
    expect(retryDeployment.status).toBe("building");
    expect(retryDeployment.candidate_id).toBe(candidateId);

    // Repeating the promotion while the retry is active replays the durable deployment instead
    // of dispatching the provider again.
    await waitFor(() => expect(retryButton).not.toBeDisabled());
    await user.click(retryButton);
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "promoteEnvironmentCandidate"),
      ).toHaveLength(2),
    );
    expect(api.state.providerDispatches[BETA_ID]).toBe(2);
    expect(api.state.environmentDeployments[BETA_ID]).toHaveLength(2);
    expect(api.state.environmentCandidates[0]?.promoted_deployment_id).toBe(retryDeployment.id);
  }, 20_000);

  it("freezes the destination revision in the production confirmation and rejects a stale edit", async () => {
    const production = environment(PROD_ID, "Production", "production", { revision: 1 });
    const betaDeployment = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B, {
      version_tag: "beta-1",
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production, betaWithDeployment(betaDeployment)],
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
    });
    const { user, panel } = await openEnvironments(api, "en", queryClient);
    const productionCard = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id="${PROD_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    expect(productionCard.getAttribute("data-environment-revision")).toBe("1");
    const deployButton = await within(productionCard).findByRole("button", {
      name: "Deploy to production",
    });
    await user.click(deployButton);
    const prodDialog = await screen.findByRole("dialog");
    const frozenTarget = prodDialog.querySelector(
      `[data-production-confirm-target="${BETA_DEPLOYMENT}"]`,
    ) as HTMLElement;
    expect(frozenTarget).not.toBeNull();
    expect(frozenTarget.getAttribute("data-production-confirm-revision")).toBe("1");
    expect(frozenTarget.textContent).toContain("Frozen destination revision: 1");

    // While the confirmation is open the destination environment is edited (e.g. another
    // client changes policy/threshold) and the live list refreshes to revision 2. The
    // confirmation must still submit the frozen revision 1 and surface the revision conflict.
    await api.updateEnvironment(PROJECT_ID, PROD_ID, {
      expected_revision: 1,
      required_approvals: 2,
    });
    await queryClient.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) });
    await waitFor(() =>
      expect(
        (panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement).getAttribute(
          "data-environment-revision",
        ),
      ).toBe("2"),
    );
    expect(
      (prodDialog.querySelector("[data-production-confirm-target]") as HTMLElement).getAttribute(
        "data-production-confirm-revision",
      ),
    ).toBe("1");
    await user.type(
      within(prodDialog).getByLabelText("Approval reason (required)"),
      "Approved frozen revision",
    );
    await user.click(
      within(prodDialog).getByLabelText("I confirm this explicit production deployment"),
    );
    await user.click(within(prodDialog).getByRole("button", { name: "Approve and deploy" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "deployProduction")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "deployProduction")?.args[2]).toMatchObject({
      beta_deployment_id: BETA_DEPLOYMENT,
      expected_revision: 1,
      confirmed: true,
    });
    await waitFor(() =>
      expect(within(prodDialog).getByRole("alert")).toHaveTextContent("This changed elsewhere. Reload and try again."),
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(
      api.calls.filter((call) => call.method === "deployProduction"),
    ).toHaveLength(1);
  }, 20_000);

  it("keeps the frozen production target and destination revision when newer beta and edit arrive", async () => {
    const production = environment(PROD_ID, "Production", "production", { revision: 1 });
    const betaDeploymentA = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B, {
      version_tag: "beta-1",
    });
    const betaDeploymentB = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e8f",
      BETA_ID,
      "succeeded",
      COMMIT_A,
      {
        version_tag: "beta-2",
        updated_at: "2026-12-23T10:06:00.000Z",
      },
    );
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production, betaWithDeployment(betaDeploymentA)],
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeploymentA,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
    });
    const { user, panel } = await openEnvironments(api, "en", queryClient);
    const productionCard = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id="${PROD_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await user.click(
      await within(productionCard).findByRole("button", { name: "Deploy to production" }),
    );
    const prodDialog = await screen.findByRole("dialog");
    const frozenTarget = prodDialog.querySelector(
      `[data-production-confirm-target="${BETA_DEPLOYMENT}"]`,
    ) as HTMLElement;
    expect(frozenTarget).not.toBeNull();
    expect(frozenTarget.getAttribute("data-production-confirm-revision")).toBe("1");
    expect(frozenTarget.textContent).toContain("beta-1");
    expect(frozenTarget.textContent).toContain(COMMIT_B);

    // A newer stable beta snapshot appears and the destination environment is edited while the
    // confirmation dialog stays open. Both the target beta deployment id and destination
    // revision must remain frozen to the values captured when the dialog opened.
    api.state.environments[1] = betaWithDeployment(betaDeploymentB);
    api.state.productionTargets[PROD_ID] = {
      environment_id: PROD_ID,
      project_id: PROJECT_ID,
      latest_stable_beta: betaDeploymentB,
      current_deployment: null,
      previous_succeeded_deployment: null,
      requires_approval: true,
    };
    await api.updateEnvironment(PROJECT_ID, PROD_ID, {
      expected_revision: 1,
      name: "Production edited",
    });
    await queryClient.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) });
    await queryClient.invalidateQueries({
      queryKey: [...queryKeys.environments(PROJECT_ID), PROD_ID, "production-target"],
    });
    await waitFor(() =>
      expect(
        (panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement).getAttribute(
          "data-environment-revision",
        ),
      ).toBe("2"),
    );
    await waitFor(() =>
      expect(within(panel).getAllByText("beta-2").length).toBeGreaterThan(0),
    );
    expect(
      (prodDialog.querySelector("[data-production-confirm-target]") as HTMLElement).getAttribute(
        "data-production-confirm-revision",
      ),
    ).toBe("1");
    expect(
      prodDialog.querySelector(`[data-production-confirm-target="${BETA_DEPLOYMENT}"]`),
    ).not.toBeNull();
    expect(prodDialog.textContent).not.toContain("beta-2");

    await user.type(
      within(prodDialog).getByLabelText("Approval reason (required)"),
      "Frozen production target",
    );
    await user.click(
      within(prodDialog).getByLabelText("I confirm this explicit production deployment"),
    );
    await user.click(within(prodDialog).getByRole("button", { name: "Approve and deploy" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "deployProduction")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "deployProduction")?.args[2]).toMatchObject({
      beta_deployment_id: BETA_DEPLOYMENT,
      expected_revision: 1,
      confirmed: true,
    });
    await waitFor(() =>
      expect(within(prodDialog).getByRole("alert")).toHaveTextContent("This changed elsewhere. Reload and try again."),
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(api.state.environmentDeployments[PROD_ID]).toBeUndefined();

    // A second submission from the still-open dialog repeats the same frozen request (never a
    // refetched newer beta snapshot or revision).
    await user.click(within(prodDialog).getByRole("button", { name: "Approve and deploy" }));
    await waitFor(() =>
      expect(
        api.calls.filter((call) => call.method === "deployProduction"),
      ).toHaveLength(2),
    );
    expect(
      api.calls.filter((call) => call.method === "deployProduction")[1]?.args[2],
    ).toMatchObject({
      beta_deployment_id: BETA_DEPLOYMENT,
      expected_revision: 1,
      confirmed: true,
    });
  }, 20_000);

  it("captures the current destination revision when a production confirmation dialog is reopened", async () => {
    const production = environment(PROD_ID, "Production", "production", { revision: 1 });
    const betaDeployment = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B, {
      version_tag: "beta-1",
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production, betaWithDeployment(betaDeployment)],
        environmentDeployments: { [BETA_ID]: [betaDeployment] },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
    });
    const { user, panel } = await openEnvironments(api, "en", queryClient);
    const productionCard = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id="${PROD_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;

    // Open the confirmation at revision 1, then edit the destination while it is open. The open
    // dialog stays frozen at revision 1.
    await user.click(
      await within(productionCard).findByRole("button", { name: "Deploy to production" }),
    );
    const firstDialog = await screen.findByRole("dialog");
    expect(
      (firstDialog.querySelector("[data-production-confirm-revision]") as HTMLElement).getAttribute(
        "data-production-confirm-revision",
      ),
    ).toBe("1");
    await api.updateEnvironment(PROJECT_ID, PROD_ID, {
      expected_revision: 1,
      name: "Production revised",
    });
    await queryClient.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) });
    await waitFor(() =>
      expect(
        (panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement).getAttribute(
          "data-environment-revision",
        ),
      ).toBe("2"),
    );
    expect(
      (firstDialog.querySelector("[data-production-confirm-revision]") as HTMLElement).getAttribute(
        "data-production-confirm-revision",
      ),
    ).toBe("1");
    await user.click(within(firstDialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    // A freshly opened confirmation must capture the new destination revision instead of reusing
    // the previous dialog's stale frozen revision.
    const refreshedCard = panel.querySelector(
      `[data-environment-id="${PROD_ID}"]`,
    ) as HTMLElement;
    await user.click(
      await within(refreshedCard).findByRole("button", { name: "Deploy to production" }),
    );
    const secondDialog = await screen.findByRole("dialog");
    const frozen = secondDialog.querySelector(
      `[data-production-confirm-target="${BETA_DEPLOYMENT}"]`,
    ) as HTMLElement;
    expect(frozen).not.toBeNull();
    expect(frozen.getAttribute("data-production-confirm-revision")).toBe("2");
    expect(frozen.textContent).toContain("Frozen destination revision: 2");
    await user.type(
      within(secondDialog).getByLabelText("Approval reason (required)"),
      "Fresh confirmation after edit",
    );
    await user.click(
      within(secondDialog).getByLabelText("I confirm this explicit production deployment"),
    );
    await user.click(within(secondDialog).getByRole("button", { name: "Approve and deploy" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "deployProduction")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "deployProduction")?.args[2]).toMatchObject({
      beta_deployment_id: BETA_DEPLOYMENT,
      expected_revision: 2,
      confirmed: true,
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.state.environmentDeployments[PROD_ID]).toHaveLength(1);
  }, 20_000);

  it("freezes the destination revision in the rollback confirmation and rejects a stale edit", async () => {
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      revision: 1,
      current_deployment_id: PROD_DEPLOYMENT_CURRENT,
    });
    const alphaOld = makeDeployment(PROD_DEPLOYMENT_OLD, ALPHA_ID, "succeeded", COMMIT_A, {
      version_tag: "alpha-1",
      updated_at: "2026-12-23T10:01:00.000Z",
    });
    const alphaCurrent = makeDeployment(
      PROD_DEPLOYMENT_CURRENT,
      ALPHA_ID,
      "succeeded",
      COMMIT_B,
      {
        version_tag: "alpha-2",
        updated_at: "2026-12-23T10:02:00.000Z",
      },
    );
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha],
        environmentDeployments: {
          [ALPHA_ID]: [alphaCurrent, alphaOld],
        },
      },
    });
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
    });
    const { user, panel } = await openEnvironments(api, "en", queryClient);
    const alphaCard = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id="${ALPHA_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    expect(alphaCard.getAttribute("data-environment-revision")).toBe("1");
    await user.click(
      within(alphaCard).getByRole("button", { name: "Show timeline for Alpha" }),
    );
    const oldDeployment = (await waitFor(() => {
      const element = panel.querySelector(`[data-deployment-id="${PROD_DEPLOYMENT_OLD}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await user.click(within(oldDeployment).getByRole("button", { name: "Rollback" }));
    const rollbackDialog = await screen.findByRole("dialog");
    const frozenTarget = rollbackDialog.querySelector(
      `[data-rollback-confirm-target="${PROD_DEPLOYMENT_OLD}"]`,
    ) as HTMLElement;
    expect(frozenTarget).not.toBeNull();
    expect(frozenTarget.getAttribute("data-rollback-confirm-revision")).toBe("1");
    expect(frozenTarget.textContent).toContain("Frozen destination revision: 1");
    expect(frozenTarget.textContent).toContain(COMMIT_A);

    // While the rollback confirmation is open, the destination environment is edited and the
    // list refreshes to revision 2. The dialog must keep displaying/submitting the frozen
    // revision 1 and surface the revision conflict instead of silently rolling back.
    await api.updateEnvironment(PROJECT_ID, ALPHA_ID, {
      expected_revision: 1,
      name: "Alpha edited",
    });
    await queryClient.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) });
    await waitFor(() =>
      expect(
        (panel.querySelector(`[data-environment-id="${ALPHA_ID}"]`) as HTMLElement).getAttribute(
          "data-environment-revision",
        ),
      ).toBe("2"),
    );
    expect(
      (rollbackDialog.querySelector("[data-rollback-confirm-revision]") as HTMLElement).getAttribute(
        "data-rollback-confirm-revision",
      ),
    ).toBe("1");
    expect(rollbackDialog.textContent).toContain("Frozen destination revision: 1");
    await user.type(within(rollbackDialog).getByLabelText("Rollback reason"), "Frozen rollback");
    await user.click(within(rollbackDialog).getByRole("button", { name: "Confirm rollback" }));
    await waitFor(() =>
      expect(
        api.calls.some((call) => call.method === "rollbackEnvironmentDeployment"),
      ).toBe(true),
    );
    expect(
      api.calls.find((call) => call.method === "rollbackEnvironmentDeployment")?.args[2],
    ).toMatchObject({
      target_deployment_id: PROD_DEPLOYMENT_OLD,
      reason: "Frozen rollback",
      expected_revision: 1,
    });
    await waitFor(() =>
      expect(within(rollbackDialog).getByRole("alert")).toHaveTextContent("This changed elsewhere. Reload and try again."),
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(
      api.calls.filter((call) => call.method === "rollbackEnvironmentDeployment"),
    ).toHaveLength(1);
  }, 20_000);

  it("denies production approval to a manager PAT (human session only)", async () => {
    const production = environment(PROD_ID, "Production", "production");
    const betaDeployment = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B);
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager", {
          kind: "pat",
          project_ids: [PROJECT_ID],
          scopes: ["environment:read", "environment:approve", "environment:deploy"],
          read_only: false,
        }),
        environments: [production, betaWithDeployment(betaDeployment)],
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: betaDeployment,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const { panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(2));
    expect(panel.querySelector("[data-production-deploy]")).toBeNull();
    expect(panel.querySelector("[data-environments-add]")).toBeNull();
    const card = panel.querySelector(`[data-environment-id="${PROD_ID}"]`) as HTMLElement;
    await waitFor(() =>
      expect(within(card).getByText(/Only project managers and owners/)).toBeInTheDocument(),
    );
  });

  it("restricts production refresh and cancel controls to authorized human operators", async () => {
    const prodDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e81",
      PROD_ID,
      "building",
      COMMIT_A,
      {
        version_tag: "beta-1",
        snapshot: {
          approval_pending: false,
          required_approvals: 1,
          approval_count: 1,
        },
      },
    );
    const prodCancelDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e83",
      PROD_ID,
      "building",
      COMMIT_B,
      {
        version_tag: "beta-1",
        snapshot: {
          approval_pending: false,
          required_approvals: 1,
          approval_count: 1,
        },
      },
    );
    const alphaDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e82",
      ALPHA_ID,
      "building",
      COMMIT_A,
    );
    const production = environment(PROD_ID, "Production", "production", {
      last_deployment: prodDeployment,
    });
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      last_deployment: alphaDeployment,
    });
    const baseState = {
      environments: [production, alpha],
      environmentDeployments: {
        [PROD_ID]: [prodDeployment, prodCancelDeployment],
        [ALPHA_ID]: [alphaDeployment],
      },
      productionTargets: {
        [PROD_ID]: {
          environment_id: PROD_ID,
          project_id: PROJECT_ID,
          latest_stable_beta: null,
          current_deployment: null,
          previous_succeeded_deployment: null,
          requires_approval: true,
        },
      },
    };

    // Manager (human session) can refresh and cancel an active production deployment.
    const managerApi = createFakeHubApi({
      state: { ...baseState, session: sessionWithRole("manager") },
    });
    const managerView = await openEnvironments(managerApi);
    await managerView.user.click(
      within(managerView.panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(
        managerView.panel.querySelector(`[data-deployment-id="${prodDeployment.id}"]`),
      ).not.toBeNull(),
    );
    const managerProdRow = managerView.panel.querySelector(
      `[data-deployment-id="${prodDeployment.id}"]`,
    ) as HTMLElement;
    await managerView.user.click(
      within(managerProdRow).getByRole("button", { name: "Refresh status" }),
    );
    await waitFor(() =>
      expect(
        managerApi.calls.filter((call) => call.method === "refreshEnvironmentDeployment"),
      ).toHaveLength(1),
    );
    expect(
      managerApi.calls.find((call) => call.method === "refreshEnvironmentDeployment")?.args[1],
    ).toBe(PROD_ID);
    const managerCancelRow = managerView.panel.querySelector(
      `[data-deployment-id="${prodCancelDeployment.id}"]`,
    ) as HTMLElement;
    await managerView.user.click(
      within(managerCancelRow).getByRole("button", { name: "Cancel deployment" }),
    );
    const managerCancelDialog = await screen.findByRole("dialog");
    await managerView.user.click(
      within(managerCancelDialog).getByRole("button", { name: "Cancel deployment" }),
    );
    await waitFor(() =>
      expect(
        managerApi.calls.filter((call) => call.method === "cancelEnvironmentDeployment"),
      ).toHaveLength(1),
    );
    expect(
      managerApi.calls.find((call) => call.method === "cancelEnvironmentDeployment")?.args[1],
    ).toBe(PROD_ID);
    cleanup();

    // Member with deploy rights cannot refresh/cancel production, but keeps non-production
    // refresh/cancel controls.
    const memberApi = createFakeHubApi({
      state: { ...baseState, session: sessionWithRole("member") },
    });
    const memberView = await openEnvironments(memberApi);
    await memberView.user.click(
      within(memberView.panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(
        memberView.panel.querySelector(`[data-deployment-id="${prodDeployment.id}"]`),
      ).not.toBeNull(),
    );
    for (const prodId of [prodDeployment.id, prodCancelDeployment.id]) {
      const memberProdRow = memberView.panel.querySelector(
        `[data-deployment-id="${prodId}"]`,
      ) as HTMLElement;
      expect(within(memberProdRow).queryByRole("button", { name: "Refresh status" })).toBeNull();
      expect(within(memberProdRow).queryByRole("button", { name: "Cancel deployment" })).toBeNull();
    }

    await memberView.user.click(
      within(memberView.panel).getByRole("button", { name: "Show timeline for Alpha" }),
    );
    await waitFor(() =>
      expect(
        memberView.panel.querySelector(`[data-deployment-id="${alphaDeployment.id}"]`),
      ).not.toBeNull(),
    );
    const memberAlphaRow = memberView.panel.querySelector(
      `[data-deployment-id="${alphaDeployment.id}"]`,
    ) as HTMLElement;
    expect(within(memberAlphaRow).getByRole("button", { name: "Cancel deployment" })).toBeInTheDocument();
    await memberView.user.click(
      within(memberAlphaRow).getByRole("button", { name: "Refresh status" }),
    );
    await waitFor(() =>
      expect(
        memberApi.calls.filter((call) => call.method === "refreshEnvironmentDeployment"),
      ).toHaveLength(1),
    );
    expect(
      memberApi.calls.find((call) => call.method === "refreshEnvironmentDeployment")?.args[1],
    ).toBe(ALPHA_ID);
    cleanup();

    // Manager deploy-only PAT (even with environment:deploy) and manager approve PAT are not
    // human production operators: production refresh/cancel controls stay absent.
    for (const scopes of [
      ["environment:read", "environment:deploy"],
      ["environment:read", "environment:approve"],
    ]) {
      cleanup();
      const patApi = createFakeHubApi({
        state: {
          ...baseState,
          session: sessionWithRole("manager", {
            kind: "pat",
            project_ids: [PROJECT_ID],
            scopes,
            read_only: false,
          }),
        },
      });
      const patView = await openEnvironments(patApi);
      await patView.user.click(
        within(patView.panel).getByRole("button", { name: "Show timeline for Production" }),
      );
      await waitFor(() =>
        expect(
          patView.panel.querySelector(`[data-deployment-id="${prodDeployment.id}"]`),
        ).not.toBeNull(),
      );
      for (const prodId of [prodDeployment.id, prodCancelDeployment.id]) {
        const patProdRow = patView.panel.querySelector(
          `[data-deployment-id="${prodId}"]`,
        ) as HTMLElement;
        expect(within(patProdRow).queryByRole("button", { name: "Refresh status" })).toBeNull();
        expect(within(patProdRow).queryByRole("button", { name: "Cancel deployment" })).toBeNull();
      }
      expect(
        patApi.calls.some(
          (call) =>
            call.method === "refreshEnvironmentDeployment" ||
            call.method === "cancelEnvironmentDeployment",
        ),
      ).toBe(false);
    }
  }, 30_000);

  it("distinguishes live deployment state from a newer failed deployment in the environment list", async () => {
    const liveDeployment = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A, {
      version_tag: "v-live",
      updated_at: "2026-12-23T10:05:00.000Z",
    });
    const latestDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e75",
      ALPHA_ID,
      "failed",
      COMMIT_B,
      {
        version_tag: "v-failed",
        error: "provider_failed",
        updated_at: "2026-12-23T10:10:00.000Z",
      },
    );
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      current_deployment_id: ALPHA_DEPLOYMENT,
      current_deployment: liveDeployment,
      last_deployment: latestDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha],
        environmentDeployments: {
          [ALPHA_ID]: [latestDeployment, liveDeployment],
        },
      },
    });
    const { panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    const liveRow = panel.querySelector(
      `[data-environment-current-deployment="${ALPHA_DEPLOYMENT}"]`,
    ) as HTMLElement;
    expect(liveRow).not.toBeNull();
    expect(within(liveRow).getByText(/Live version/)).toBeInTheDocument();
    expect(within(liveRow).getByText("Succeeded")).toBeInTheDocument();
    expect(within(liveRow).getByText("v-live")).toBeInTheDocument();
    expect(liveRow.textContent).toContain("aaaaaaaaaaaa");

    const latestRow = panel.querySelector(
      '[data-environment-last-deployment="0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e75"]',
    ) as HTMLElement;
    expect(latestRow).not.toBeNull();
    expect(within(latestRow).getByText(/Last deployment/)).toBeInTheDocument();
    expect(within(latestRow).getByText("Failed")).toBeInTheDocument();
    expect(within(latestRow).getByText("v-failed")).toBeInTheDocument();
    expect(latestRow.textContent).toContain("bbbbbbbbbbbb");
  });

  it.each(["removed", "denied", "foreign", "incomplete", "duplicate", "changed", "lagging", "truncated"] as const)(
    "withdraws the beta selection when its task list is %s and requires new confirmation", async change => {
      const cache = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
      const bridge = new RealtimeQueryBridge(cache);
      const key = [...queryKeys.environments(PROJECT_ID), "done-tasks"];
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(BETA_ID, "Beta", "beta")],
      } });
      const card = api.state.board.items.find(item => item.tab === "done")!;
      const later = { ...card, id: "another-done", title: "Keep for a future candidate" };
      api.state.board.items.push(later);
      const { panel, user } = await openEnvironments(api, "en", cache);
      const beta = within(panel.querySelector<HTMLElement>("[data-beta-candidates='true']")!);
      await user.click(await beta.findByLabelText(/Initial checkout audit/));
      await user.click(beta.getByLabelText(/Keep for a future candidate/));
      await user.type(beta.getByLabelText("Candidate name"), "Scoped selection");
      await user.type(beta.getByLabelText("Test evidence summary"), "Verified locally");
      const passed = beta.getByLabelText("Candidate tests passed");
      const freeze = beta.getByRole("button", { name: "Freeze candidate" });
      await user.click(passed);
      expect(freeze).toBeEnabled();
      const getBoard = api.getBoard;
      await act(async () => {
        if (change === "removed" || change === "lagging") {
          bridge.apply({
            id: "event", seq: 1, stream_id: `project:${PROJECT_ID}`,
            type: change === "removed" ? "task.deleted" : "task.updated", version: 1,
            project_id: PROJECT_ID, occurred_at: "2026-12-27T03:00:00Z", actor: { kind: "system", id: "system" },
            resource: { kind: "task", id: card.id, revision: card.revision + 1 }, payload: { task_id: card.id },
          });
        } else if (change === "changed") {
          card.revision++;
          card.title = "Updated task after review";
        } else {
          api.getBoard = async (...args) => {
            if (change === "denied") throw new HubApiError(403, { code: "forbidden" });
            const page = await getBoard(...args);
            if (change === "duplicate") return { ...page, items: [...page.items, card] };
            if (change === "truncated") return { ...page, items: [card] };
            return change === "foreign" ? { ...page, project_id: "another" } : { ...page, has_more: true, next_cursor: undefined };
          };
        }
        await cache.refetchQueries({ queryKey: key });
      });
      await waitFor(() => expect(freeze).toBeDisabled());
      expect(beta.queryByLabelText(/Initial checkout audit/)).toBeNull();
      expect(passed).not.toBeChecked();
      expect(beta.getByLabelText("Candidate name")).toHaveValue("Scoped selection");
      expect(beta.getByLabelText("Test evidence summary")).toHaveValue("Verified locally");
      await user.click(freeze);
      expect(api.state.environmentCandidates).toHaveLength(0);
      if (change === "changed") {
        expect(beta.getByLabelText(/Updated task after review/)).not.toBeChecked();
      } else if (change !== "removed") {
        expect(beta.getByRole("alert")).toBeVisible();
        if (change === "lagging") card.revision++;
        api.getBoard = getBoard;
        await user.click(beta.getByRole("button", { name: "Retry" }));
        expect(await beta.findByLabelText(/Initial checkout audit/)).not.toBeChecked();
        await user.click(beta.getByLabelText(/Keep for a future candidate/));
      }
      expect(beta.getByLabelText(/Keep for a future candidate/)).toBeChecked();
      await user.click(passed);
      await user.click(freeze);
      await waitFor(() => expect(api.state.environmentCandidates).toHaveLength(1));
      expect(api.state.environmentCandidates[0]?.manifest.tasks).toEqual([
        expect.objectContaining({ task_id: later.id }),
      ]);
    },
  );

  it("binds the beta test confirmation to the selected tasks", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"), environments: [environment(BETA_ID, "Beta", "beta")],
    } });
    const { user, panel } = await openEnvironments(api);
    const beta = within(panel.querySelector<HTMLElement>("[data-beta-candidates='true']")!);
    const card = await beta.findByLabelText(/Initial checkout audit/);
    const passed = beta.getByLabelText("Candidate tests passed");
    const freeze = beta.getByRole("button", { name: "Freeze candidate" });
    await user.click(card);
    await user.click(passed);
    expect(freeze).toBeEnabled();
    await user.click(card);
    await user.click(card);
    expect(passed).not.toBeChecked();
    expect(freeze).toBeDisabled();
    expect(api.state.environmentCandidates).toHaveLength(0);
  });

  async function confirmedBeta() {
    const cache = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"),
      environments: [environment(BETA_ID, "Beta", "beta", { revision: 7 }), environment("other", "Other", "beta")],
    } });
    const card = api.state.board.items.find(item => item.tab === "done")!;
    const { user, panel } = await openEnvironments(api, "en", cache);
    const beta = within(panel.querySelector<HTMLElement>("[data-beta-candidates='true']")!);
    await user.click(await beta.findByLabelText(/Initial checkout audit/));
    const name = beta.getByLabelText("Candidate name");
    const notes = beta.getByLabelText("Test evidence summary");
    const passed = beta.getByLabelText("Candidate tests passed");
    const freeze = beta.getByRole("button", { name: "Freeze candidate" });
    await user.type(name, "Ready to check");
    await user.type(notes, "Tests passed locally");
    await user.click(passed);
    expect(freeze).toBeEnabled();
    return { api, cache, user, panel, card, beta, name, notes, passed, freeze };
  }

  it.each(["choice", "changed", "removed", "disabled"] as const)(
    "withdraws the confirmation when the beta destination changes: %s", async change => {
      const { api, cache, user, beta, name, notes, passed, freeze } = await confirmedBeta();
      if (change === "choice") {
        await user.selectOptions(beta.getByLabelText("Beta environment"), "other");
      } else {
        const target = api.state.environments[0]!;
        if (change === "removed") api.state.environments.shift();
        if (change === "changed") target.revision++;
        if (change === "disabled") target.status = "disabled";
        await act(async () => { await cache.refetchQueries({ queryKey: queryKeys.environments(PROJECT_ID) }); });
      }
      await waitFor(() => expect(passed).not.toBeChecked());
      expect(freeze).toBeDisabled();
      expect(name).toHaveValue("Ready to check");
      expect(notes).toHaveValue("Tests passed locally");
      await user.click(passed);
      await user.click(freeze);
      if (change === "disabled") {
        expect(freeze).toBeDisabled();
        expect(api.calls.some(call => call.method === "createEnvironmentCandidate")).toBe(false);
      } else {
        await waitFor(() => expect(api.state.environmentCandidates).toHaveLength(1));
        expect(api.calls.find(call => call.method === "createEnvironmentCandidate")?.args[1]).toMatchObject({
          environment_id: change === "changed" ? BETA_ID : "other",
          expected_revision: change === "changed" ? 8 : 1,
        });
      }
    },
  );

  it("reloads the selected task after a server revision conflict without losing the candidate notes", async () => {
    const { api, user, panel, card, beta, name, notes, passed, freeze } = await confirmedBeta();
    const submit = api.createEnvironmentCandidate;
    const previous = card.revision;
    api.createEnvironmentCandidate = async () => {
      card.revision++;
      card.title = "Review the updated task";
      throw new HubApiError(409, { code: "revision_conflict" });
    };
    await user.click(freeze);
    expect(await within(panel).findByRole("alert")).toHaveTextContent("This changed elsewhere");
    const revised = await beta.findByLabelText(/Review the updated task/);
    expect(revised).not.toBeChecked();
    expect(passed).not.toBeChecked();
    expect(freeze).toBeDisabled();
    expect(name).toHaveValue("Ready to check");
    expect(notes).toHaveValue("Tests passed locally");
    expect(api.state.environmentCandidates).toHaveLength(0);
    api.createEnvironmentCandidate = submit;
    await user.click(revised);
    await user.click(passed);
    await user.click(freeze);
    await waitFor(() => expect(api.state.environmentCandidates).toHaveLength(1));
    expect(api.calls.find(call => call.method === "createEnvironmentCandidate")?.args[1]).toMatchObject({
      task_ids: [card.id], expected_task_revisions: [previous + 1], expected_revision: 7,
    });
    expect(api.state.environmentCandidates[0]?.manifest.tasks[0]?.task_id).toBe(card.id);
  });

  it.each(["project", "environment", "selection", "verification", "duplicate", "digest"] as const)(
    "keeps the beta draft and withholds success for a mismatched %s in the freeze reply", async mismatch => {
      const { api, user, panel, name, notes, passed, freeze } = await confirmedBeta();
      const submit = api.createEnvironmentCandidate;
      api.createEnvironmentCandidate = async (...args) => {
        const row = await submit(...args);
        if (mismatch === "project") row.project_id = "another";
        if (mismatch === "environment") row.environment_id = "other";
        if (mismatch === "selection") row.manifest.tasks[0]!.task_id = TASK_ID;
        if (mismatch === "verification") row.manifest.verified = false;
        if (mismatch === "duplicate") row.manifest.tasks.push(row.manifest.tasks[0]!);
        if (mismatch === "digest") row.manifest.digest = "b".repeat(64);
        return row;
      };
      await user.click(freeze);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      expect(name).toHaveValue("Ready to check");
      expect(notes).toHaveValue("Tests passed locally");
      expect(passed).not.toBeChecked();
      await user.click(passed);
      expect(freeze).toBeDisabled();
      await user.click(freeze);
      expect(api.state.environmentCandidates).toHaveLength(1);
      expect(api.state.providerDispatches[BETA_ID] ?? 0).toBe(0);
    },
  );

  it("promotes a candidate only in its original beta environment at the displayed revision", async () => {
    const row = candidate("candidate-1", "Ready build");
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"), environmentCandidates: [row],
      environments: [environment("other", "Other", "beta"), environment(BETA_ID, "Beta", "beta", { revision: 5 })],
    } });
    const { user, panel } = await openEnvironments(api);
    const beta = within(panel.querySelector<HTMLElement>("[data-beta-candidates='true']")!);
    await beta.findByText("Ready build");
    expect(beta.queryByRole("button", { name: "Promote to beta" })).toBeNull();
    await user.selectOptions(beta.getByLabelText("Beta environment"), BETA_ID);
    await user.click(await beta.findByRole("button", { name: "Promote to beta" }));
    await waitFor(() => expect(api.state.providerDispatches[BETA_ID]).toBe(1));
    expect(api.state.providerDispatches.other ?? 0).toBe(0);
    expect(api.calls.find(call => call.method === "promoteEnvironmentCandidate")?.args).toEqual([
      PROJECT_ID, BETA_ID, row.id, { expected_revision: 5 },
    ]);
  });

  it("takes a beta card to its own picker without opening an unusable raw commit form", async () => {
    const row = candidate("candidate-1", "Ready build");
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"), environmentCandidates: [row],
      environments: [environment("other", "Other", "beta"), environment(BETA_ID, "Beta", "beta", { revision: 5 })],
    } });
    const { user, panel } = await openEnvironments(api);
    await within(panel).findByText(row.name);
    const card = panel.querySelector<HTMLElement>(`[data-environment-id="${BETA_ID}"]`)!;
    expect(within(card).queryByRole("button", { name: "Deploy" })).toBeNull();
    await user.click(within(card).getByRole("button", { name: "Choose candidate" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    const picker = within(panel).getByLabelText("Beta environment");
    expect(picker).toHaveValue(BETA_ID);
    expect(picker).toHaveFocus();
    expect(api.state.providerDispatches[BETA_ID] ?? 0).toBe(0);
    await user.click(await within(panel).findByRole("button", { name: "Promote to beta" }));
    await waitFor(() => expect(api.state.providerDispatches[BETA_ID]).toBe(1));
    expect(api.state.environmentDeployments[BETA_ID]?.[0]).toMatchObject({
      candidate_id: row.id, commit_sha: COMMIT_A, environment_id: BETA_ID,
    });
    expect(api.calls.some(call => call.method === "triggerEnvironmentDeployment")).toBe(false);
  });

  it.each(["directory", "history"] as const)(
    "withdraws rollback and holds new manual deploys while the %s reports active work", async source => {
      const old = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A);
      const busy = makeDeployment("new-build", ALPHA_ID, "deploying", COMMIT_B);
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"),
        environments: [environment(ALPHA_ID, "Alpha", "alpha", { last_deployment: old })],
        environmentDeployments: { [ALPHA_ID]: [old] },
      } });
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const { user, panel } = await openEnvironments(api, "en", client);
      const rollback = await within(panel).findByRole("button", { name: "Rollback" });
      await waitFor(() => expect(rollback).toBeEnabled());
      await user.click(rollback);
      expect(await screen.findByRole("dialog")).toHaveTextContent(COMMIT_A);
      if (source === "directory") api.state.environments[0]!.last_deployment = busy;
      else api.state.environmentDeployments[ALPHA_ID] = [busy, old];
      await act(() => client.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(within(panel).getByRole("button", { name: "Deploy" })).toBeDisabled();
      expect(rollback).toBeDisabled();
      expect(await within(panel).findByText(/A deployment is already in progress/)).toBeVisible();
      expect(api.calls.some(c => c.method === "rollbackEnvironmentDeployment")).toBe(false);
      expect(api.calls.some(c => c.method === "triggerEnvironmentDeployment")).toBe(false);
      api.state.environmentDeployments[ALPHA_ID] = [busy, old];
      api.state.environments[0]!.last_deployment = busy;
      await act(() => client.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      const cancel = await within(panel).findByRole("button", { name: "Cancel deployment" });
      await waitFor(() => expect(cancel).toBeEnabled());
      await user.click(cancel);
      await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel deployment" }));
      await waitFor(() => expect(within(panel).getByRole("button", { name: "Deploy" })).toBeEnabled());
      expect(api.state.environmentDeployments[ALPHA_ID]?.[0]?.status).toBe("cancelled");
      expect(rollback).toBeEnabled();
      expect(within(panel).queryByText(/A deployment is already in progress/)).toBeNull();
    },
  );

  it("keeps the selected beta's active retry available but holds every other candidate", async () => {
    const active = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "building", COMMIT_A);
    const earlier = { ...candidate("candidate-1", "Started"), status: "promoted" as const, promoted_deployment_id: active.id };
    const other = candidate("candidate-2", "Later");
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"),
      environments: [environment(BETA_ID, "Beta", "beta", { last_deployment: active })],
      environmentDeployments: { [BETA_ID]: [active] },
      environmentCandidates: [earlier, other], providerDispatches: { [BETA_ID]: 1 },
    } });
    const { user, panel } = await openEnvironments(api);
    const replay = await within(panel).findByRole("button", { name: "Retry promotion" });
    const next = within(panel).getByRole("button", { name: "Promote to beta" });
    expect(next).toBeDisabled();
    expect(replay).toBeEnabled();
    await user.click(replay);
    expect(await within(panel).findByText("Beta deployment requested")).toBeVisible();
    expect(api.state.providerDispatches[BETA_ID]).toBe(1);
    expect(api.state.environmentDeployments[BETA_ID]).toEqual([active]);
    expect(next).toBeDisabled();
  });

  it("pins the displayed revision when starting a manual commit deployment", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"), environments: [environment(ALPHA_ID, "Alpha", "alpha", { revision: 7 })],
    } });
    const { user, panel } = await openEnvironments(api);
    await user.click(await within(panel).findByRole("button", { name: "Deploy" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.type(dialog.getByLabelText("Exact commit sha (40 or 64 hex)"), COMMIT_A);
    await user.click(dialog.getByRole("button", { name: "Start deployment" }));
    await waitFor(() => expect(api.state.environmentDeployments[ALPHA_ID]).toHaveLength(1));
    expect(api.calls.find(call => call.method === "triggerEnvironmentDeployment")?.args).toEqual([
      PROJECT_ID, ALPHA_ID, { source_type: "commit", commit_sha: COMMIT_A, expected_revision: 7 },
    ]);
    expect(await within(panel).findByText("Deployment requested")).toBeVisible();
  });

  it.each(["Edit", "Delete", "Deploy", "Cancel deployment"] as const)(
    "shows a rejection inside the %s dialog, preserves the draft and clears it on dismissal", async action => {
      const row = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A);
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(ALPHA_ID, "Alpha", "alpha")],
        environmentDeployments: { [ALPHA_ID]: action === "Cancel deployment" ? [row] : [] },
      } });
      let submitted = 0;
      const reject = async () => {
        submitted++;
        throw new HubApiError(409, { code: "revision_conflict" });
      };
      api.triggerEnvironmentDeployment = reject;
      api.cancelEnvironmentDeployment = reject;
      api.updateEnvironment = reject;
      api.deleteEnvironment = reject;
      const { user, panel } = await openEnvironments(api);
      const button = await within(panel).findByRole("button", { name: action });
      await user.click(button);
      const dialog = within(await screen.findByRole("dialog"));
      let field: HTMLElement | undefined;
      if (action === "Deploy") field = dialog.getByLabelText("Exact commit sha (40 or 64 hex)");
      if (action === "Edit") field = dialog.getByLabelText("Name");
      if (action === "Cancel deployment") field = dialog.getByLabelText("Cancellation reason");
      if (field) {
        await user.clear(field);
        await user.type(field, COMMIT_B);
      }
      const name = action === "Edit" ? "Save environment" : action === "Deploy" ? "Start deployment" : action;
      await user.click(dialog.getByRole("button", { name }));
      expect(submitted).toBe(1);
      expect(await dialog.findByRole("alert")).toHaveTextContent("This changed elsewhere. Reload and try again.");
      if (field) expect(field).toHaveValue(COMMIT_B);
      await user.click(dialog.getByRole("button", { name: "Cancel" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      await user.click(button);
      expect(within(await screen.findByRole("dialog")).queryByRole("alert")).toBeNull();
      expect(api.state.environments[0]?.name).toBe("Alpha");
      expect(api.state.environmentDeployments[ALPHA_ID]).toEqual(action === "Cancel deployment" ? [row] : []);
    },
  );

  it("only offers deletion for an unused environment and submits its displayed revision", async () => {
    const last = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "failed", COMMIT_A);
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"),
      environments: [environment(ALPHA_ID, "Alpha", "alpha", { last_deployment: last }),
        environment(BETA_ID, "Unused", "beta", { revision: 4 })],
      environmentDeployments: { [ALPHA_ID]: [last] },
    } });
    const { user, panel } = await openEnvironments(api);
    const alpha = (await within(panel).findByRole("button", { name: "Show timeline for Alpha" })).closest("article")!;
    expect(within(alpha).queryByRole("button", { name: "Delete" })).toBeNull();
    expect(within(alpha).getByRole("button", { name: "Edit" })).toBeEnabled();
    await user.click(within(panel).getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Unused");
    expect(dialog).toHaveTextContent(/deployment history/i);
    await user.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(await within(panel).findByText("Environment deleted")).toBeVisible();
    await waitFor(() => expect(panel.querySelector(`[data-environment-id="${BETA_ID}"]`)).toBeNull());
    expect(api.calls.filter(c => c.method === "deleteEnvironment").map(c => c.args)).toEqual([[PROJECT_ID, BETA_ID, 4]]);
    expect(api.state.environments.map(row => row.id)).toEqual([ALPHA_ID]);
    expect(api.state.environmentDeployments[ALPHA_ID]).toEqual([last]);
  });

  it("withdraws an open deletion when history arrives before the directory has caught up", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"), environments: [environment(ALPHA_ID, "Alpha", "alpha")],
    } });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { user, panel } = await openEnvironments(api, "en", client);
    await user.click(await within(panel).findByRole("button", { name: "Delete" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Alpha");
    const deployment = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "cancelled", COMMIT_A);
    api.state.environmentDeployments[ALPHA_ID] = [deployment];
    await act(async () => {
      await client.invalidateQueries({ queryKey: [...queryKeys.environments(PROJECT_ID), ALPHA_ID, "deployments"] });
    });
    await waitFor(() => expect(panel.querySelector(`[data-deployment-id="${deployment.id}"]`)).not.toBeNull());
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Delete" })).toBeNull();
    expect(api.calls.some(c => c.method === "deleteEnvironment")).toBe(false);
    expect(api.state.environments[0]?.id).toBe(ALPHA_ID);
  });

  it.each([
    ["pending_alpha", "Automatic alpha deployment is waiting.", "Automatické nasazení na alphu čeká."],
    ["unresolved_dispatch", "Check the provider before retrying.", "Před opakováním zkontrolujte poskytovatele."],
  ] as const)("protects a destination with %s even before any history is available", async (field, en, cs) => {
    for (const locale of ["en", "cs"] as const) {
      const row = environment(ALPHA_ID, "Alpha", "alpha");
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), preferences: makePreferences({ locale }), environments: [row],
      } });
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const { user, panel } = await openEnvironments(api, locale, client);
      const remove = await waitFor(() => {
        const button = panel.querySelector<HTMLButtonElement>("[data-environment-delete]");
        expect(button).toBeEnabled();
        return button!;
      });
      await user.click(remove);
      expect(await screen.findByRole("dialog")).toHaveTextContent("Alpha");
      api.state.environments = [{ ...row, [field]: true }];
      await act(() => client.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      const card = panel.querySelector<HTMLElement>("[data-environment-id]")!;
      expect(card.querySelector("[data-environment-delete]")).toBeNull();
      expect(card).toHaveTextContent(locale === "en" ? en : cs);
      expect(card.querySelector("[data-environment-current-deployment]")).toBeNull();
      expect(card.querySelector("[data-environment-not-deployed]")).toBeNull();
      if (field === "pending_alpha") expect(card.querySelector("[data-environment-deploy]")).toBeDisabled();
      expect(api.calls.some(c => c.method === "deleteEnvironment")).toBe(false);
      api.state.environments = [{ ...row, [field]: false }];
      await act(() => client.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      await waitFor(() => expect(card.querySelector("[data-environment-deploy]")).toBeEnabled());
      expect(card).not.toHaveTextContent(locale === "en" ? en : cs);
      cleanup();
    }
  });

  it.each(["Deploy", "Rollback"])("withdraws %s when an automatic checkout is waiting for its proof", async action => {
    const old = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A);
    const row = environment(ALPHA_ID, "Alpha", "alpha", { last_deployment: old });
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"), environments: [row],
      environmentDeployments: { [ALPHA_ID]: [old] },
    } });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { user, panel } = await openEnvironments(api, "en", client);
    const button = await within(panel).findByRole("button", { name: action });
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
    expect(await screen.findByRole("dialog")).toBeVisible();
    api.state.environments = [Object.assign({}, row, { pending_alpha: true })];
    await act(() => client.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(within(panel).getByRole("button", { name: "Deploy" })).toBeDisabled();
    expect(within(panel).getByRole("button", { name: "Rollback" })).toBeDisabled();
    expect(api.state.environmentDeployments[ALPHA_ID]).toEqual([old]);
    expect(api.calls.some(c => c.method === "triggerEnvironmentDeployment" || c.method === "rollbackEnvironmentDeployment")).toBe(false);
  });

  it.each([["Required approvals", "1.9"], ["Required approvals", "1e2"], ["Order", "1.5"], ["Order", "2147483648"]])(
    "never truncates the submitted %s value %s", async (label, value) => {
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(PROD_ID, "Production", "production", {
          required_approvals: 3, order: 4,
        })],
      } });
      const { user, panel } = await openEnvironments(api);
      await user.click(await within(panel).findByRole("button", { name: "Edit" }));
      const dialog = within(await screen.findByRole("dialog"));
      const input = dialog.getByLabelText(label!);
      await user.clear(input);
      await user.type(input, value!);
      await user.click(dialog.getByRole("button", { name: "Save environment" }));
      expect(api.state.environments[0]).toMatchObject({ required_approvals: 3, order: 4, revision: 1 });
      expect(api.calls.some(c => c.method === "updateEnvironment")).toBe(false);
      expect(dialog.getByRole("alert")).toBeVisible();
    },
  );

  it.each(["required_approvals", "order", "url", "target_branch", "target_tag", "provider_config", "revision"] as const)(
    "withholds a successful edit notice for a different %s", async field => {
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(PROD_ID, "Production", "production")],
      } });
      const save = api.updateEnvironment;
      api.updateEnvironment = async (...args) => {
        const reply = await save(...args);
        const changes = {
          required_approvals: 1, order: 2, url: "https://other.invalid", target_branch: "other", target_tag: "v2", revision: 3,
          provider_config: { ...reply.provider_config, repository: "different/project" },
        };
        return { ...reply, [field]: changes[field] };
      };
      const { user, panel } = await openEnvironments(api);
      await user.click(await within(panel).findByRole("button", { name: "Edit" }));
      const dialog = within(await screen.findByRole("dialog"));
      const approvals = dialog.getByLabelText("Required approvals");
      await user.clear(approvals);
      await user.type(approvals, "2");
      await user.click(dialog.getByRole("button", { name: "Save environment" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      expect(within(panel).getByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(within(panel).getByRole("button", { name: "Edit" })).toBeDisabled();
      await user.click(within(panel).getByRole("button", { name: "Refresh status" }));
      expect(await within(panel).findByText("Required human approvals: 2")).toBeVisible();
      expect(api.state.environments[0]).toMatchObject({ required_approvals: 2, revision: 2 });
      expect(api.calls.filter(c => c.method === "updateEnvironment")).toHaveLength(1);
    },
  );

  it.each(["removed", "denied", "disabled", "watch", "beta"] as const)(
    "withdraws a manual confirmation when the target becomes %s", async change => {
      const target = environment(ALPHA_ID, "Private Alpha", "alpha");
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"), environments: [target, environment("other", "Other", "alpha")],
      } });
      const cache = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const { user, panel } = await openEnvironments(api, "en", cache);
      const alpha = (await within(panel).findByText(target.name)).closest("article")!;
      await user.click(within(alpha).getByRole("button", { name: "Deploy" }));
      const dialog = within(await screen.findByRole("dialog"));
      await user.type(dialog.getByLabelText("Exact commit sha (40 or 64 hex)"), COMMIT_A);
      if (change === "removed") api.state.environments.shift();
      if (change === "disabled") api.state.environments[0]!.status = "disabled";
      if (change === "watch") api.state.environments[0]!.provider_config = observedProvider;
      if (change === "beta") api.state.environments[0]!.kind = "beta";
      if (change === "denied") api.listEnvironments = async () => { throw new HubApiError(403, { code: "forbidden" }); };
      await act(() => cache.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(api.calls.some(call => call.method === "triggerEnvironmentDeployment")).toBe(false);
      expect(api.state.environmentDeployments[ALPHA_ID]).toBeUndefined();
    },
  );

  it.each(["deploy", "rollback", "refresh", "cancel"] as const)(
    "makes a mismatched %s receipt visible and requires a fresh timeline before repeating", async action => {
      const row = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, action === "rollback" ? "succeeded" : "building", COMMIT_A);
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(ALPHA_ID, "Alpha", "alpha")],
        environmentDeployments: { [ALPHA_ID]: action === "deploy" ? [] : [row] },
      } });
      const { triggerEnvironmentDeployment: deploy, rollbackEnvironmentDeployment: rollback,
        refreshEnvironmentDeployment: refresh, cancelEnvironmentDeployment: cancel } = api;
      api.triggerEnvironmentDeployment = async (...args) => ({ ...await deploy(...args), commit_sha: COMMIT_B });
      api.rollbackEnvironmentDeployment = async (...args) => ({ ...await rollback(...args), rollback_of_deployment_id: "another" });
      api.refreshEnvironmentDeployment = async (...args) => ({ ...await refresh(...args), id: "another" });
      api.cancelEnvironmentDeployment = async (...args) => ({ ...await cancel(...args), environment_id: PROD_ID });
      const { user, panel } = await openEnvironments(api);
      if (action === "deploy") {
        await user.click(await within(panel).findByRole("button", { name: "Deploy" }));
        const dialog = within(await screen.findByRole("dialog"));
        await user.type(dialog.getByLabelText("Exact commit sha (40 or 64 hex)"), COMMIT_A);
        await user.click(dialog.getByRole("button", { name: "Start deployment" }));
      } else {
        const timeline = within(await within(panel).findByRole("region", { name: "Deployment timeline" }));
        const label = { rollback: "Rollback", refresh: "Refresh status", cancel: "Cancel deployment" }[action];
        await user.click(await timeline.findByRole("button", { name: label }));
        if (action !== "refresh") {
          const dialog = within(await screen.findByRole("dialog"));
          await user.click(dialog.getByRole("button", { name: action === "rollback" ? "Confirm rollback" : label }));
        }
      }
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      expect(within(panel).getByRole("button", { name: "Deploy" })).toBeDisabled();
      expect(api.state.environmentDeployments[ALPHA_ID]?.[0]?.commit_sha).toBe(COMMIT_A);
      await user.click(within(panel).getAllByRole("button", { name: "Refresh status" })[0]!);
      await waitFor(() => expect(within(panel).queryByRole("alert")).toBeNull());
      expect(panel.querySelector("[data-deployment-status]")).toHaveAttribute("data-deployment-status",
        action === "refresh" ? "succeeded" : action === "cancel" ? "cancelled" : "building");
      expect(api.state.environmentDeployments[ALPHA_ID]).toHaveLength(action === "rollback" ? 2 : 1);
    },
  );

  it.each(["wrong project", "wrong destination", "duplicate", "foreign event", "duplicate event"] as const)(
    "rejects a timeline with a %s instead of offering its actions", async change => {
      const row = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A, { error: "Private deployment" });
      const event: EnvironmentDeploymentEventView = {
        id: 8, deployment_id: row.id, environment_id: ALPHA_ID, event_type: "private event",
        actor_id: "system", payload: {}, created_at: row.updated_at,
      };
      if (change === "wrong project") row.project_id = "another";
      if (change === "wrong destination") row.environment_id = PROD_ID;
      if (change === "foreign event") event.environment_id = PROD_ID;
      const timeline = change.includes("event");
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"), environments: [environment(ALPHA_ID, "Alpha", "alpha")],
        environmentDeployments: { [ALPHA_ID]: timeline ? [] : change === "duplicate" ? [row, row] : [row] },
        environmentEvents: { [ALPHA_ID]: !timeline ? [] : change === "duplicate event" ? [event, event] : [event] },
      } });
      const { panel } = await openEnvironments(api);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel).not.toHaveTextContent(/Private deployment|private event/);
      expect(panel.querySelector("[data-deployment-id]")).toBeNull();
      expect(api.calls.some(call => call.method === "cancelEnvironmentDeployment")).toBe(false);
    },
  );

  it.each(["missing", "other pointer", "unconfirmed", "failed", "wrong tag", "wrong SHA"] as const)(
    "does not infer a live deployment from a last attempt with %s evidence", async change => {
      const last = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "succeeded", COMMIT_A);
      const live = { ...last };
      if (change === "unconfirmed") live.confirmed_commit_sha = null;
      if (change === "wrong SHA") live.confirmed_commit_sha = COMMIT_B;
      if (change === "wrong tag") live.confirmed_version_tag = "another";
      if (change === "failed") live.status = "failed";
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"),
        environments: [environment(ALPHA_ID, "Alpha", "alpha", {
          last_deployment: last, current_deployment: change === "missing" ? null : live,
          current_deployment_id: change === "other pointer" ? PROD_DEPLOYMENT_CURRENT : last.id,
        })],
      } });
      const { panel } = await openEnvironments(api);
      await within(panel).findByRole("button", { name: "Show timeline for Alpha" });
      expect(panel.querySelector("[data-environment-current-deployment]")).toBeNull();
      expect(panel.querySelector("[data-environment-last-deployment]")).toHaveTextContent("v1.0.0");
    },
  );

  it.each(["wrong project", "wrong destination", "foreign beta", "wrong commit", "wrong tag",
    "same lane", "failed", "foreign previous", "missing approval"] as const)(
    "rejects a production target with %s before confirmation", async change => {
      const beta = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_A, { version_tag: "private-beta" });
      if (change === "foreign beta") beta.project_id = "another";
      if (change === "wrong commit") beta.confirmed_commit_sha = COMMIT_B;
      if (change === "wrong tag") beta.confirmed_version_tag = "other";
      if (change === "same lane") beta.environment_id = PROD_ID;
      if (change === "failed") beta.status = "failed";
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"), environments: [environment(PROD_ID, "Production", "production")],
        productionTargets: { [PROD_ID]: {
          environment_id: change === "wrong destination" ? ALPHA_ID : PROD_ID,
          project_id: change === "wrong project" ? "another" : PROJECT_ID,
          latest_stable_beta: beta,
          previous_succeeded_deployment: change === "foreign previous"
            ? makeDeployment(PROD_DEPLOYMENT_OLD, ALPHA_ID, "succeeded", COMMIT_B) : null,
          requires_approval: change !== "missing approval",
        } },
      } });
      const { panel } = await openEnvironments(api);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel).not.toHaveTextContent("private-beta");
      expect(panel.querySelector("[data-production-deploy]")).toBeNull();
      expect(api.state.environmentDeployments[PROD_ID]).toBeUndefined();
    },
  );

  it.each(["missing beta lane", "disabled beta", "other kind", "beta pointer", "missing beta row",
    "beta commit", "beta candidate", "beta tag", "production pointer", "missing production row",
    "stale production", "missing current target", "unconfirmed current", "production commit"] as const)(
    "does not offer production approval when environment and target disagree: %s", async change => {
      const source = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B);
      const current = makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "succeeded", COMMIT_A);
      const production = environment(PROD_ID, "Production", "production", {
        current_deployment_id: current.id, current_deployment: { ...current },
      });
      const beta = betaWithDeployment({ ...source });
      if (change === "disabled beta") beta.status = "disabled";
      if (change === "other kind") beta.kind = "custom";
      if (change === "beta pointer") beta.current_deployment_id = ALPHA_DEPLOYMENT;
      if (change === "missing beta row") beta.current_deployment = null;
      if (change === "beta commit") source.commit_sha = source.confirmed_commit_sha = COMMIT_A;
      if (change === "beta candidate") {
        source.candidate_id = "other";
        source.source_ref = "candidate:other";
      }
      if (change === "beta tag") source.version_tag = source.confirmed_version_tag = "other";
      if (change === "production pointer") production.current_deployment_id = PROD_DEPLOYMENT_OLD;
      if (change === "missing production row") production.current_deployment = null;
      if (change === "stale production") current.id = PROD_DEPLOYMENT_OLD;
      if (change === "unconfirmed current") production.current_deployment!.confirmed_commit_sha = null;
      if (change === "production commit") current.commit_sha = current.confirmed_commit_sha = COMMIT_B;
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"),
        environments: change === "missing beta lane" ? [production] : [production, beta],
        productionTargets: { [PROD_ID]: {
          environment_id: PROD_ID, project_id: PROJECT_ID, latest_stable_beta: source, requires_approval: true,
          current_deployment: change === "missing current target" ? null : current,
        } },
      } });
      const { panel } = await openEnvironments(api);
      const target = await within(panel).findByRole("region", { name: "Production deployment" });
      expect(await within(target).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(target).not.toHaveTextContent("Latest stable beta snapshot");
      expect(target).not.toHaveTextContent("Current production deployment");
      expect(panel.querySelector("[data-production-deploy]")).toBeNull();
      expect(api.state.environmentDeployments[PROD_ID]).toBeUndefined();
    },
  );

  it.each(["disabled", "denied", "unavailable", "missing beta", "beta lane disabled",
    "changed beta pointer", "same ID with different content"] as const)(
    "stops an open approval when its source becomes %s", async change => {
      const beta = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B);
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"),
        environments: [environment(PROD_ID, "Production", "production"), betaWithDeployment(beta)],
        environmentDeployments: { [BETA_ID]: [beta] },
        productionTargets: { [PROD_ID]: {
          environment_id: PROD_ID, project_id: PROJECT_ID, latest_stable_beta: beta, requires_approval: true,
        } },
      } });
      const cache = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const { user, panel } = await openEnvironments(api, "en", cache);
      await user.click(await within(panel).findByRole("button", { name: "Deploy to production" }));
      const dialog = within(await screen.findByRole("dialog"));
      await user.type(dialog.getByLabelText("Approval reason (required)"), "Checked beta");
      await user.click(dialog.getByLabelText("I confirm this explicit production deployment"));
      expect(dialog.getByRole("button", { name: "Approve and deploy" })).toBeEnabled();
      if (change === "disabled") api.state.environments[0]!.status = "disabled";
      else if (change === "missing beta") api.state.productionTargets[PROD_ID]!.latest_stable_beta = null;
      else if (change === "beta lane disabled") api.state.environments[1]!.status = "disabled";
      else if (change === "changed beta pointer") api.state.environments[1]!.current_deployment_id = ALPHA_DEPLOYMENT;
      else if (change === "same ID with different content") {
        const changed = makeDeployment(beta.id, BETA_ID, "succeeded", COMMIT_A);
        api.state.environments[1] = betaWithDeployment(changed);
        api.state.productionTargets[PROD_ID]!.latest_stable_beta = changed;
      }
      else api.getProductionTarget = async () => { throw new HubApiError(change === "denied" ? 403 : 503, { code: "unavailable" }); };
      await act(() => cache.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
      await waitFor(() => {
        const submit = screen.queryByRole("button", { name: "Approve and deploy" });
        if (submit) expect(submit).toBeDisabled();
        if (change === "denied" || change === "same ID with different content") expect(screen.queryByRole("dialog")).toBeNull();
      });
      expect(api.calls.some(call => call.method === "deployProduction")).toBe(false);
      expect(api.state.environmentDeployments[PROD_ID]).toBeUndefined();
    },
  );

  it("locks the exact submitted beta fields until a matching receipt arrives", async () => {
    const { api, user, beta, name, notes, passed, freeze } = await confirmedBeta();
    let resume!: () => void;
    const deferred = new Promise<void>(resolve => { resume = resolve; });
    const submit = api.createEnvironmentCandidate;
    api.createEnvironmentCandidate = async (...args) => {
      await deferred;
      return submit(...args);
    };
    await user.click(freeze);
    try {
      for (const control of [name, notes, passed, freeze, beta.getByLabelText("Beta environment"),
        beta.getByLabelText(/Initial checkout audit/)]) expect(control).toBeDisabled();
    } finally {
      await act(async () => { resume(); });
    }
    expect(await beta.findByText("Ready to check")).toBeVisible();
    expect(name).toHaveValue("");
    expect(notes).toHaveValue("");
    expect(api.state.environmentCandidates).toHaveLength(1);
  });

  it.each(["wrong project", "wrong destination", "wrong source", "wrong commit", "unknown outcome",
    "no vote", "partial vote", "complete but queued", "invalid threshold", "missing count",
    "swapped revision", "swapped threshold"] as const)(
    "keeps a production request with %s blocked until its history reloads", async change => {
      const source = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_B);
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"),
        environments: [environment(PROD_ID, "Production", "production"), betaWithDeployment(source)],
        environmentDeployments: { [BETA_ID]: [source] },
        productionTargets: { [PROD_ID]: {
          environment_id: PROD_ID, project_id: PROJECT_ID, latest_stable_beta: source, requires_approval: true,
        } },
      } });
      const submit = api.deployProduction;
      api.deployProduction = async (...args) => {
        const reply = await submit(...args);
        if (change === "wrong project") reply.project_id = "another";
        if (change === "wrong destination") reply.environment_id = ALPHA_ID;
        if (change === "wrong source") reply.source_ref = `beta:${ALPHA_DEPLOYMENT}`;
        if (change === "wrong commit") reply.commit_sha = COMMIT_A;
        if (change === "unknown outcome") throw new HubApiError(0, { code: "network_error" });
        if (change === "no vote") reply.snapshot.approval_count = 0;
        if (change === "partial vote") reply.snapshot.required_approvals = 2;
        if (change === "complete but queued") reply.status = "queued";
        if (change === "invalid threshold") reply.snapshot.required_approvals = "1.5";
        if (change === "missing count") delete reply.snapshot.approval_count;
        if (change === "swapped revision") reply.snapshot.environment_revision = 2;
        if (change === "swapped threshold") {
          reply.snapshot.required_approvals = 2;
          reply.snapshot.approval_count = 2;
        }
        return reply;
      };
      const { user, panel } = await openEnvironments(api);
      await user.click(await within(panel).findByRole("button", { name: "Deploy to production" }));
      const dialog = within(await screen.findByRole("dialog"));
      await user.type(dialog.getByLabelText("Approval reason (required)"), "Approved after review");
      await user.click(dialog.getByLabelText("I confirm this explicit production deployment"));
      await user.click(dialog.getByRole("button", { name: "Approve and deploy" }));
      await waitFor(() => expect(api.state.environmentDeployments[PROD_ID]).toHaveLength(1));
      expect(await within(panel).findByRole("alert")).toBeVisible();
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      expect(screen.queryByRole("dialog")).toBeNull();
      const deploy = within(panel).getByRole("button", { name: "Deploy to production" });
      expect(deploy).toBeDisabled();
      const list = api.listEnvironmentDeployments;
      api.listEnvironmentDeployments = async () => { throw new HubApiError(503, { code: "unavailable" }); };
      const refresh = within(panel).getAllByRole("button", { name: "Refresh status" })[0]!;
      await user.click(refresh);
      await waitFor(() => expect(within(panel).getAllByRole("alert")).toHaveLength(2));
      expect(deploy).toBeDisabled();
      api.listEnvironmentDeployments = list;
      await user.click(refresh);
      await waitFor(() => expect(panel.querySelector("[data-deployment-status=building]")).not.toBeNull());
      await waitFor(() => expect(within(panel).queryAllByRole("alert")).toHaveLength(0));
      expect(api.calls.filter(call => call.method === "deployProduction")).toHaveLength(1);
      expect(api.state.environmentDeployments[PROD_ID]).toHaveLength(1);
    },
  );

  it.each(["failed", "cancelled", "rolled_back"] as const)(
    "does not announce a %s promotion as a new beta", async status => {
      const row = candidate("candidate-1", "Ready build");
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"), environmentCandidates: [row],
        environments: [environment(BETA_ID, "Beta", "beta")],
      } });
      const promote = api.promoteEnvironmentCandidate;
      api.promoteEnvironmentCandidate = async (...args) => {
        const reply = await promote(...args);
        const attempt = { ...reply, status, error: "provider_dispatch_outcome_unknown" };
        api.state.environmentDeployments[BETA_ID] = [attempt];
        return attempt;
      };
      const { user, panel } = await openEnvironments(api);
      const button = await within(panel).findByRole("button", { name: "Promote to beta" });
      await user.click(button);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Deployment did not complete");
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      await waitFor(() => expect(panel.querySelector(`[data-deployment-status="${status}"]`)).not.toBeNull());
      expect(api.state.providerDispatches[BETA_ID]).toBe(1);
    },
  );

  it.each(["cancel", "rollback"] as const)("closes %s on loss of timeline access", async action => {
    const deployment = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, action === "cancel" ? "building" : "succeeded", COMMIT_A);
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"), environments: [environment(ALPHA_ID, "Alpha", "alpha")],
      environmentDeployments: { [ALPHA_ID]: [deployment] },
    } });
    const cache = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { user, panel } = await openEnvironments(api, "en", cache);
    await user.click(await within(panel).findByRole("button", { name: action === "cancel" ? "Cancel deployment" : "Rollback" }));
    expect(await screen.findByRole("dialog")).toBeVisible();
    api.listEnvironmentDeployments = async () => { throw new HubApiError(403, { code: "forbidden" }); };
    await act(() => cache.invalidateQueries({ queryKey: queryKeys.environments(PROJECT_ID) }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(panel.querySelector("[data-deployment-id]")).toBeNull();
    expect(api.state.environmentDeployments[ALPHA_ID]).toEqual([deployment]);
  });

  it("keeps a network-uncertain freeze blocked until a successful manual reload", async () => {
    const { api, user, panel, beta, name, notes, passed, freeze } = await confirmedBeta();
    const submit = api.createEnvironmentCandidate;
    api.createEnvironmentCandidate = async (...args) => {
      await submit(...args);
      throw new HubApiError(0, { code: "network_error" });
    };
    await user.click(freeze);
    expect(await within(panel).findByRole("alert")).toBeVisible();
    expect(passed).not.toBeChecked();
    await user.click(passed);
    expect(freeze).toBeDisabled();
    expect(name).toHaveValue("Ready to check");
    expect(notes).toHaveValue("Tests passed locally");
    const list = api.listEnvironmentCandidates;
    api.listEnvironmentCandidates = async () => { throw new HubApiError(503, { code: "unavailable" }); };
    await user.click(within(panel).getByRole("button", { name: "Refresh status" }));
    await waitFor(() => expect(panel.querySelector("[data-beta-candidates-error]")).not.toBeNull());
    expect(freeze).toBeDisabled();
    api.listEnvironmentCandidates = list;
    await user.click(within(panel).getByRole("button", { name: "Refresh status" }));
    expect(await beta.findByText("Ready to check")).toBeVisible();
    expect(passed).not.toBeChecked();
    expect(freeze).toBeDisabled();
    expect(api.state.environmentCandidates).toHaveLength(1);
    expect(api.state.providerDispatches[BETA_ID] ?? 0).toBe(0);
  });

  it.each(["wrong project", "wrong candidate", "wrong commit", "wrong target"] as const)(
    "does not report or repeat a beta promotion with a %s in its response", async change => {
      const row = candidate("candidate-1", "Ready build");
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"), environmentCandidates: [row],
        environments: [environment(BETA_ID, "Beta", "beta")],
      } });
      const promote = api.promoteEnvironmentCandidate;
      api.promoteEnvironmentCandidate = async (...args) => {
        const reply = await promote(...args);
        if (change === "wrong project") reply.project_id = "another";
        if (change === "wrong candidate") reply.candidate_id = "other";
        if (change === "wrong commit") reply.commit_sha = COMMIT_B;
        if (change === "wrong target") reply.environment_id = PROD_ID;
        return reply;
      };
      const { user, panel } = await openEnvironments(api);
      const button = await within(panel).findByRole("button", { name: "Promote to beta" });
      await user.click(button);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel.querySelector("[data-environments-notice]")).toBeNull();
      expect(button).toBeDisabled();
      expect(api.state.providerDispatches[BETA_ID]).toBe(1);
    },
  );

  it.each(["missing tree", "missing ancestors", "wrong baseline", "unverified", "orphan"] as const)(
    "preserves history but hides promotion for a candidate with %s", async change => {
      const row = candidate("candidate-1", "Historical build");
      if (change === "missing tree") row.manifest.tree_sha = null;
      if (change === "missing ancestors") row.manifest.verified_ancestors = [];
      if (change === "wrong baseline") row.manifest.base_commit = "8".repeat(40);
      if (change === "unverified") row.manifest.verified = false;
      if (change === "orphan") row.environment_id = null;
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"), environmentCandidates: [row],
        environments: [environment(BETA_ID, "Beta", "beta")],
      } });
      const { panel } = await openEnvironments(api);
      expect(await within(panel).findByText("Historical build")).toBeVisible();
      expect(panel.querySelector("[data-candidate-promote]")).toBeNull();
      expect(api.state.providerDispatches[BETA_ID] ?? 0).toBe(0);
    },
  );

  it.each(["environment", "candidate", "duplicate environment", "duplicate candidate"] as const)(
    "hides an invalid %s directory and prevents beta submission", async source => {
      const { api, cache, user, panel, freeze } = await confirmedBeta();
      const original = environment(BETA_ID, "Beta", "beta");
      const row = candidate("unconfirmed", "Private build");
      if (source === "environment") api.listEnvironments = async () => [{ ...original, project_id: "other", name: "Private beta" }];
      if (source === "duplicate environment") api.listEnvironments = async () => [original, { ...original, name: "Private beta" }];
      if (source === "candidate") api.listEnvironmentCandidates = async () => [{ ...row, project_id: "other" }];
      if (source === "duplicate candidate") api.listEnvironmentCandidates = async () => [row, row];
      await act(async () => { await cache.refetchQueries({ queryKey: queryKeys.environments(PROJECT_ID) }); });
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel).not.toHaveTextContent(/Private build|Private beta/);
      if (panel.contains(freeze)) {
        expect(freeze).toBeDisabled();
        await user.click(freeze);
      }
      expect(panel.querySelector("[data-candidate-promote]")).toBeNull();
      expect(api.state.environmentCandidates).toHaveLength(0);
    },
  );

  it("paginates done tasks so beta selection works beyond the first 100 tasks", async () => {
    const fixture = loadBoardFixture();
    const doneBase = fixture.items.find((item) => item.tab === "done");
    if (!doneBase) throw new Error("done fixture missing");
    const doneCards = Array.from({ length: 101 }, (_, index) => ({
      ...doneBase,
      id: `0193b7a2-5c1e-7f30-9a44-${String(index + 1).padStart(12, "0")}`,
      title: index === 100 ? "Done task 101 new change" : `Done task ${index + 1}`,
      tab: "done" as const,
    }));
    const lastDoneCard = doneCards[100];
    if (!lastDoneCard) throw new Error("last done card missing");
    const beta = environment(BETA_ID, "Beta", "beta");
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [beta],
      },
    });
    const originalGetBoard = api.getBoard.bind(api);
    api.getBoard = async (projectId, query) => {
      api.calls.push({ method: "getBoard", args: [projectId, query] });
      if (query.tab === "done" && query.cursor === "done-page-2") {
        return {
          ...fixture,
          counts: { ...fixture.counts, done: 101 },
          total_count: 101,
          items: [lastDoneCard],
          has_more: false,
        };
      }
      if (query.tab === "done" && !query.cursor) {
        return {
          ...fixture,
          counts: { ...fixture.counts, done: 101 },
          total_count: 101,
          items: doneCards.slice(0, 100),
          has_more: true,
          next_cursor: "done-page-2",
        };
      }
      return originalGetBoard(projectId, query);
    };

    const { user, panel } = await openEnvironments(api);
    await waitFor(() =>
      expect(
        api.calls.some(
          (call) =>
            call.method === "getBoard" &&
            (call.args[1] as { tab?: string; cursor?: string }).tab === "done" &&
            (call.args[1] as { tab?: string; cursor?: string }).cursor === "done-page-2",
        ),
      ).toBe(true),
    );
    const betaSection = panel.querySelector("[data-beta-candidates='true']") as HTMLElement;
    const laterTask = await within(betaSection).findByLabelText(/Done task 101 new change/);
    await user.click(laterTask);
    await user.type(within(betaSection).getByLabelText("Candidate name"), "Beyond first page");
    await user.click(within(betaSection).getByLabelText("Candidate tests passed"));
    await user.type(
      within(betaSection).getByLabelText("Test evidence summary"),
      "cargo test: 101 tasks",
    );
    await user.click(within(betaSection).getByRole("button", { name: "Freeze candidate" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "createEnvironmentCandidate")).toBe(true),
    );
    expect(
      api.calls.find((call) => call.method === "createEnvironmentCandidate")?.args[1],
    ).toMatchObject({
      name: "Beyond first page",
      task_ids: [lastDoneCard.id],
      expected_task_revisions: [lastDoneCard.revision],
      expected_revision: beta.revision,
      tests_passed: true,
      environment_id: BETA_ID,
    });
  }, 20_000);

  it.each(["different beta", "different revision", "different threshold", "different SHA", "different candidate",
    "different tag", "invalid count", "already voted", "valid"] as const)(
    "only allows another production approval for a matching open ballot: %s", async change => {
      const beta = makeDeployment(BETA_DEPLOYMENT, BETA_ID, "succeeded", COMMIT_A, { version_tag: "beta-1" });
      const id = change === "different beta" ? "earlier-beta" : beta.id;
      const required = change === "different threshold" ? 3 : 2;
      const active = makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "queued",
        change === "different SHA" ? COMMIT_B : COMMIT_A, {
          requested_by: change === "already voted" ? makeSession().account.id : "first-manager",
          approved_by: change === "already voted" ? makeSession().account.id : "first-manager",
          version_tag: change === "different tag" ? "beta-2" : beta.version_tag, source_type: "tag", source_ref: `beta:${id}`,
          candidate_id: change === "different candidate" ? "other" : beta.candidate_id,
          snapshot: {
            approval_pending: true, required_approvals: required, approval_count: change === "invalid count" ? "1.5" : 1,
            beta_deployment_id: id, beta_environment_id: BETA_ID, beta_commit_sha: COMMIT_A, beta_version_tag: "beta-1",
            environment_id: PROD_ID, environment_kind: "production", environment_revision: change === "different revision" ? 1 : 2,
          },
        });
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"),
        environments: [environment(PROD_ID, "Production", "production", {
          revision: 2, required_approvals: 2, last_deployment: active,
        }), betaWithDeployment(beta)],
        environmentDeployments: { [PROD_ID]: [active], [BETA_ID]: [beta] },
      } });
      const { user, panel } = await openEnvironments(api);
      const deploy = await within(panel).findByRole("button", { name: "Deploy to production" });
      expect(await within(panel).findByText("Awaiting approval")).toBeVisible();
      const cancel = within(panel).getByRole("button", { name: "Cancel deployment" });
      await waitFor(() => expect(cancel).toBeEnabled());
      if (change !== "valid") {
        expect(deploy).toBeDisabled();
        await user.click(deploy);
        expect(screen.queryByRole("dialog")).toBeNull();
        expect(api.calls.some(c => c.method === "deployProduction")).toBe(false);
        expect(api.state.environmentDeployments[PROD_ID]).toEqual([active]);
        return;
      }
      expect(deploy).toBeEnabled();
      await user.click(deploy);
      const dialog = within(await screen.findByRole("dialog"));
      expect(dialog.getByText("Approvals: 1 of 2")).toBeVisible();
      await user.type(dialog.getByLabelText("Approval reason (required)"), "Reviewed the second approval");
      await user.click(dialog.getByLabelText("I confirm this explicit production deployment"));
      await user.click(dialog.getByRole("button", { name: "Approve and deploy" }));
      expect(await within(panel).findByText("Production deployment requested")).toBeVisible();
      expect(api.state.environmentDeployments[PROD_ID]).toHaveLength(1);
      expect(api.state.environmentDeployments[PROD_ID]![0]).toMatchObject({
        id: active.id, status: "building", snapshot: { approval_count: 2, required_approvals: 2, approval_pending: false },
      });
    },
  );

  it.each([{ required_approvals: 11 }, { order: 0.1 }, { order: 2 ** 31 }])(
    "holds environment actions for invalid saved numeric settings: %j", async fields => {
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("manager"),
        environments: [environment(PROD_ID, "Production", "production", fields)],
      } });
      const { panel } = await openEnvironments(api);
      expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(panel.querySelector("[data-environment-id]")).toBeNull();
      expect(api.calls.some(c => c.method === "getProductionTarget")).toBe(false);
    },
  );

  it.each([
    { required_approvals: "1.9", approval_count: 1 },
    { required_approvals: 2, approval_count: "2 votes" },
    { required_approvals: 1, approval_count: 0 },
    { required_approvals: 1, approval_count: 2 },
    { required_approvals: 2, approval_count: 2.5 },
    { required_approvals: 11, approval_count: 11 },
  ])("holds provider refresh for invalid approval numbers: %j", async snapshot => {
    const row = makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "building", COMMIT_A, {
      snapshot: { approval_pending: false, ...snapshot },
    });
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"),
      environments: [environment(PROD_ID, "Production", "production", { last_deployment: row })],
      environmentDeployments: { [PROD_ID]: [row] },
    } });
    const { panel } = await openEnvironments(api);
    const timeline = within(await within(panel).findByRole("region", { name: "Deployment timeline" }));
    await timeline.findByRole("button", { name: "Cancel deployment" });
    expect(timeline.queryByRole("button", { name: "Refresh status" })).toBeNull();
    expect(api.state.environmentDeployments[PROD_ID]).toEqual([row]);
  });

  it("does not label a cancelled request as still awaiting approval", async () => {
    const row = makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "cancelled", COMMIT_A, {
      snapshot: { approval_pending: true, required_approvals: 2, approval_count: 1 },
    });
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager"),
      environments: [environment(PROD_ID, "Production", "production", { last_deployment: row })],
      environmentDeployments: { [PROD_ID]: [row] },
    } });
    const { panel } = await openEnvironments(api);
    const timeline = within(await within(panel).findByRole("region", { name: "Deployment timeline" }));
    expect(await timeline.findByText("Cancelled")).toBeVisible();
    expect(timeline.queryByText("Awaiting approval")).toBeNull();
    expect(timeline.queryByRole("button", { name: "Cancel deployment" })).toBeNull();
  });

  it("hides refresh for approval-pending production deployments while keeping cancel available", async () => {
    const pendingDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e76",
      PROD_ID,
      "queued",
      COMMIT_A,
      {
        version_tag: "beta-1",
        snapshot: { approval_pending: true, required_approvals: 2 },
      },
    );
    const production = environment(PROD_ID, "Production", "production", {
      required_approvals: 2,
      last_deployment: pendingDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production],
        environmentDeployments: {
          [PROD_ID]: [pendingDeployment],
        },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: null,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(
      within(panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(
        panel.querySelector(
          `[data-deployment-id="${pendingDeployment.id}"]`,
        ),
      ).not.toBeNull(),
    );
    const row = panel.querySelector(
      `[data-deployment-id="${pendingDeployment.id}"]`,
    ) as HTMLElement;
    expect(row.getAttribute("data-deployment-status")).toBe("queued");
    expect(row.querySelector('[data-deployment-awaiting-approval="true"]')).not.toBeNull();
    expect(within(row).getByText("Awaiting approval")).toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Refresh status" })).toBeNull();
    expect(within(row).getByRole("button", { name: "Cancel deployment" })).toBeInTheDocument();
    // The row itself exposes no refresh call path; clicking cancel must remain possible.
    expect(
      api.calls.some((call) => call.method === "refreshEnvironmentDeployment"),
    ).toBe(false);
  });

  it("hides refresh for queued deployments even after environment kind changes", async () => {
    const queuedDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e77",
      ALPHA_ID,
      "queued",
      COMMIT_A,
      { version_tag: "beta-1", snapshot: { approval_pending: true, required_approvals: 2 } },
    );
    const reclassified = environment(ALPHA_ID, "Reclassified", "custom", {
      deploy_policy: "manual",
      required_approvals: 2,
      last_deployment: queuedDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [reclassified],
        environmentDeployments: {
          [ALPHA_ID]: [queuedDeployment],
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(
      within(panel).getByRole("button", { name: "Show timeline for Reclassified" }),
    );
    await waitFor(() =>
      expect(
        panel.querySelector(`[data-deployment-id="${queuedDeployment.id}"]`),
      ).not.toBeNull(),
    );
    const row = panel.querySelector(
      `[data-deployment-id="${queuedDeployment.id}"]`,
    ) as HTMLElement;
    expect(row.querySelector('[data-deployment-awaiting-approval="true"]')).not.toBeNull();
    expect(within(row).queryByRole("button", { name: "Refresh status" })).toBeNull();
    expect(within(row).getByRole("button", { name: "Cancel deployment" })).toBeInTheDocument();
    expect(
      api.calls.some((call) => call.method === "refreshEnvironmentDeployment"),
    ).toBe(false);
  });

  it("hides refresh when the frozen approval threshold is still unmet after flag tamper", async () => {
    const pendingDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e78",
      PROD_ID,
      "building",
      COMMIT_A,
      {
        version_tag: "beta-1",
        snapshot: { approval_pending: false, required_approvals: 2, approval_count: 1 },
      },
    );
    const production = environment(PROD_ID, "Production", "production", {
      required_approvals: 2,
      last_deployment: pendingDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production],
        environmentDeployments: {
          [PROD_ID]: [pendingDeployment],
        },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: null,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(
      within(panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(
        panel.querySelector(`[data-deployment-id="${pendingDeployment.id}"]`),
      ).not.toBeNull(),
    );
    const row = panel.querySelector(
      `[data-deployment-id="${pendingDeployment.id}"]`,
    ) as HTMLElement;
    expect(row.querySelector('[data-deployment-awaiting-approval="true"]')).not.toBeNull();
    expect(within(row).queryByRole("button", { name: "Refresh status" })).toBeNull();
    expect(within(row).getByRole("button", { name: "Cancel deployment" })).toBeInTheDocument();
    expect(
      api.calls.some((call) => call.method === "refreshEnvironmentDeployment"),
    ).toBe(false);
  });

  it("hides refresh when a production deployment snapshot lost all approval evidence", async () => {
    const strippedDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e7a",
      PROD_ID,
      "building",
      COMMIT_A,
      { version_tag: "beta-1", snapshot: {} },
    );
    const production = environment(PROD_ID, "Production", "production", {
      required_approvals: 2,
      last_deployment: strippedDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production],
        environmentDeployments: {
          [PROD_ID]: [strippedDeployment],
        },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: null,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(
      within(panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(panel.querySelector(`[data-deployment-id="${strippedDeployment.id}"]`)).not.toBeNull(),
    );
    const row = panel.querySelector(
      `[data-deployment-id="${strippedDeployment.id}"]`,
    ) as HTMLElement;
    expect(row.querySelector('[data-deployment-awaiting-approval="true"]')).not.toBeNull();
    expect(within(row).queryByRole("button", { name: "Refresh status" })).toBeNull();
    expect(
      api.calls.some((call) => call.method === "refreshEnvironmentDeployment"),
    ).toBe(false);
  });

  it("still allows refreshing a production rollback whose snapshot has no approval keys", async () => {
    const rollbackDeployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e7b",
      PROD_ID,
      "building",
      COMMIT_A,
      {
        version_tag: "beta-1",
        snapshot: { environment_kind: "production" },
        rollback_of_deployment_id: PROD_DEPLOYMENT_OLD,
      },
    );
    const production = environment(PROD_ID, "Production", "production", {
      required_approvals: 2,
      last_deployment: rollbackDeployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [production],
        environmentDeployments: {
          [PROD_ID]: [rollbackDeployment],
        },
        productionTargets: {
          [PROD_ID]: {
            environment_id: PROD_ID,
            project_id: PROJECT_ID,
            latest_stable_beta: null,
            current_deployment: null,
            previous_succeeded_deployment: null,
            requires_approval: true,
          },
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(
      within(panel).getByRole("button", { name: "Show timeline for Production" }),
    );
    await waitFor(() =>
      expect(panel.querySelector(`[data-deployment-id="${rollbackDeployment.id}"]`)).not.toBeNull(),
    );
    const row = panel.querySelector(
      `[data-deployment-id="${rollbackDeployment.id}"]`,
    ) as HTMLElement;
    expect(within(row).queryByRole("button", { name: "Refresh status" })).not.toBeNull();
  });

  it("does not render unsafe provider or environment URLs as links", async () => {
    const deployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e79",
      ALPHA_ID,
      "building",
      COMMIT_A,
      { external_run_url: "https://user:pass@ci.example.invalid/run/1" },
    );
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      url: "javascript:alert(1)",
      last_deployment: deployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha],
        environmentDeployments: {
          [ALPHA_ID]: [deployment],
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    expect(panel.querySelector('a[href^="javascript:"]')).toBeNull();
    expect(panel.querySelector('[data-unsafe-environment-url="true"]')).not.toBeNull();
    await user.click(within(panel).getByRole("button", { name: "Show timeline for Alpha" }));
    await waitFor(() =>
      expect(panel.querySelector(`[data-deployment-id="${deployment.id}"]`)).not.toBeNull(),
    );
    const row = panel.querySelector(`[data-deployment-id="${deployment.id}"]`) as HTMLElement;
    expect(row.querySelector('a[href*="user:pass"]')).toBeNull();
    expect(row.querySelector('[data-unsafe-provider-url="true"]')).not.toBeNull();
    expect(panel).not.toHaveTextContent("user:pass");
  });

  it("rejects backslash and fragment provider URLs in the UI link sanitizer", async () => {
    const deployment = makeDeployment(
      "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e7c",
      ALPHA_ID,
      "building",
      COMMIT_A,
      { external_run_url: "https://ci.example.invalid/run#fragment" },
    );
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      last_deployment: deployment,
    });
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha],
        environmentDeployments: {
          [ALPHA_ID]: [deployment],
        },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(within(panel).getByRole("button", { name: "Show timeline for Alpha" }));
    await waitFor(() =>
      expect(panel.querySelector(`[data-deployment-id="${deployment.id}"]`)).not.toBeNull(),
    );
    const row = panel.querySelector(`[data-deployment-id="${deployment.id}"]`) as HTMLElement;
    expect(row.querySelector('a[href*="#fragment"]')).toBeNull();
    expect(row.querySelector('[data-unsafe-provider-url="true"]')).not.toBeNull();
  });

  it("orders the deployment timeline oldest-first and renders transient observation outages honestly", async () => {
    const deployment = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A, {
      updated_at: "2026-12-23T10:05:00.000Z",
    });
    const alpha = environment(ALPHA_ID, "Alpha", "alpha", {
      last_deployment: deployment,
      current_deployment_id: null,
    });
    const events: EnvironmentDeploymentEventView[] = [
      {
        id: 3,
        deployment_id: ALPHA_DEPLOYMENT,
        environment_id: ALPHA_ID,
        event_type: "status_observation_failed",
        from_status: "building",
        to_status: null,
        actor_id: "00000000-0000-0000-0000-000000000000",
        payload: { transient: true, error_code: "http_status_503" },
        created_at: "2026-12-23T10:00:02.000Z",
      },
      {
        id: 1,
        deployment_id: ALPHA_DEPLOYMENT,
        environment_id: ALPHA_ID,
        event_type: "deployment_requested",
        from_status: null,
        to_status: "queued",
        actor_id: "00000000-0000-0000-0000-000000000001",
        payload: {},
        created_at: "2026-12-23T10:00:00.000Z",
      },
      {
        id: 2,
        deployment_id: ALPHA_DEPLOYMENT,
        environment_id: ALPHA_ID,
        event_type: "status_changed",
        from_status: "queued",
        to_status: "building",
        actor_id: "00000000-0000-0000-0000-000000000000",
        payload: {},
        created_at: "2026-12-23T10:00:01.000Z",
      },
    ];
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        environments: [alpha],
        environmentDeployments: { [ALPHA_ID]: [deployment] },
        environmentEvents: { [ALPHA_ID]: events },
      },
    });
    const { user, panel } = await openEnvironments(api);
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(within(panel).getByRole("button", { name: "Show timeline for Alpha" }));
    await waitFor(() =>
      expect(panel.querySelectorAll("[data-environment-event-id]").length).toBe(3),
    );
    const timelineIds = Array.from(
      panel.querySelectorAll<HTMLElement>("[data-environment-event-id]"),
    ).map((node) => node.getAttribute("data-environment-event-id"));
    expect(timelineIds).toEqual(["1", "2", "3"]);
    const row = panel.querySelector(
      `[data-deployment-id="${deployment.id}"]`,
    ) as HTMLElement;
    expect(row.getAttribute("data-deployment-status")).toBe("building");
    expect(within(row).getByText("Building")).toBeInTheDocument();
    const transientNode = panel.querySelector(
      '[data-environment-event-id="3"]',
    ) as HTMLElement;
    expect(transientNode.getAttribute("data-environment-event-transient")).toBe("true");
    expect(transientNode.textContent).toContain("Temporary (retrying)");
    expect(transientNode.textContent).toContain(
      "Status check temporarily unavailable — deployment stays active.",
    );
    expect(transientNode.textContent).toContain("http_status_503");
    expect(panel.querySelector('[data-deployment-status="failed"]')).toBeNull();
    cleanup();

    const czechApi = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        preferences: makePreferences({ locale: "cs" }),
        environments: [alpha],
        environmentDeployments: { [ALPHA_ID]: [deployment] },
        environmentEvents: { [ALPHA_ID]: events },
      },
    });
    const { user: czechUser, panel: czechPanel } = await openEnvironments(czechApi, "cs");
    await waitFor(() =>
      expect(czechPanel.querySelectorAll("[data-environment-id]").length).toBe(1),
    );
    await czechUser.click(
      within(czechPanel).getByRole("button", { name: "Zobrazit časovou osu Alpha" }),
    );
    await waitFor(() =>
      expect(czechPanel.querySelectorAll("[data-environment-event-id]").length).toBe(3),
    );
    const czechTransient = czechPanel.querySelector(
      '[data-environment-event-id="3"]',
    ) as HTMLElement;
    expect(czechTransient.textContent).toContain("Dočasné (opakujeme)");
    expect(czechTransient.textContent).toContain(
      "Kontrola stavu je dočasně nedostupná — nasazení zůstává aktivní.",
    );
    cleanup();
  });

  it("renders localized timeline and candidate query error states with retry in EN and CS", async () => {
    const alpha = environment(ALPHA_ID, "Alpha", "alpha");
    const failingApi = createFakeHubApi({
      state: { session: sessionWithRole("manager"), environments: [alpha] },
    });
    failingApi.listEnvironmentEvents = async (projectId, environmentId) => {
      failingApi.calls.push({
        method: "listEnvironmentEvents",
        args: [projectId, environmentId],
      });
      throw new HubApiError(500, { code: "internal_error", message: "boom" });
    };
    failingApi.listEnvironmentCandidates = async (projectId) => {
      failingApi.calls.push({ method: "listEnvironmentCandidates", args: [projectId] });
      throw new HubApiError(500, { code: "internal_error", message: "boom" });
    };
    const { user, panel } = await openEnvironments(failingApi, "en");
    await waitFor(() => expect(panel.querySelectorAll("[data-environment-id]").length).toBe(1));
    await user.click(within(panel).getByRole("button", { name: "Show timeline for Alpha" }));
    await waitFor(() =>
      expect(panel.querySelector('[data-environments-timeline-error="true"]')).not.toBeNull(),
    );
    const timelineError = panel.querySelector(
      '[data-environments-timeline-error="true"]',
    ) as HTMLElement;
    expect(timelineError.textContent).toContain("The request failed.");
    expect(within(timelineError).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    await waitFor(() =>
      expect(panel.querySelector('[data-beta-candidates-error="true"]')).not.toBeNull(),
    );
    const candidateError = panel.querySelector(
      '[data-beta-candidates-error="true"]',
    ) as HTMLElement;
    expect(candidateError.textContent).toContain("The request failed.");
    expect(within(candidateError).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    // Empty states must not masquerade as error states.
    expect(panel.querySelector("[data-environments-timeline-empty]")).toBeNull();
    expect(panel.querySelector("[data-beta-no-candidates]")).toBeNull();
    const eventCallsBefore = failingApi.calls.filter(
      (call) => call.method === "listEnvironmentEvents",
    ).length;
    await user.click(within(timelineError).getByRole("button", { name: "Retry" }));
    await waitFor(() =>
      expect(
        failingApi.calls.filter((call) => call.method === "listEnvironmentEvents").length,
      ).toBeGreaterThan(eventCallsBefore),
    );
    cleanup();

    const czechApi = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        preferences: makePreferences({ locale: "cs" }),
        environments: [alpha],
      },
    });
    czechApi.listEnvironmentEvents = async (projectId, environmentId) => {
      czechApi.calls.push({
        method: "listEnvironmentEvents",
        args: [projectId, environmentId],
      });
      throw new HubApiError(500, { code: "internal_error", message: "boom" });
    };
    czechApi.listEnvironmentCandidates = async (projectId) => {
      czechApi.calls.push({ method: "listEnvironmentCandidates", args: [projectId] });
      throw new HubApiError(500, { code: "internal_error", message: "boom" });
    };
    const { user: czechUser, panel: czechPanel } = await openEnvironments(czechApi, "cs");
    await waitFor(() =>
      expect(czechPanel.querySelectorAll("[data-environment-id]").length).toBe(1),
    );
    await czechUser.click(
      within(czechPanel).getByRole("button", { name: "Zobrazit časovou osu Alpha" }),
    );
    await waitFor(() =>
      expect(
        czechPanel.querySelector('[data-environments-timeline-error="true"]'),
      ).not.toBeNull(),
    );
    const czechTimelineError = czechPanel.querySelector(
      '[data-environments-timeline-error="true"]',
    ) as HTMLElement;
    expect(czechTimelineError.textContent).toContain("Požadavek selhal.");
    expect(
      within(czechTimelineError).getByRole("button", { name: "Zkusit znovu" }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(czechPanel.querySelector('[data-beta-candidates-error="true"]')).not.toBeNull(),
    );
    const czechCandidateError = czechPanel.querySelector(
      '[data-beta-candidates-error="true"]',
    ) as HTMLElement;
    expect(czechCandidateError.textContent).toContain("Požadavek selhal.");
    expect(
      within(czechCandidateError).getByRole("button", { name: "Zkusit znovu" }),
    ).toBeInTheDocument();
    expect(czechPanel.querySelector("[data-environments-timeline-empty]")).toBeNull();
    expect(czechPanel.querySelector("[data-beta-no-candidates]")).toBeNull();
    cleanup();
  });

  it("shows Czech labels and localized API error states", async () => {
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        preferences: makePreferences({ locale: "cs" }),
        environments: [environment(ALPHA_ID, "Alpha", "alpha")],
      },
    });
    const { panel } = await openEnvironments(api, "cs");
    expect(within(panel).getAllByText("Přidat prostředí").length).toBeGreaterThan(0);
    expect(within(panel).getAllByText("Alpha").length).toBeGreaterThan(0);
    expect(within(panel).getAllByText("Nenasazeno").length).toBeGreaterThan(0);
    cleanup();

    const failingApi = createFakeHubApi({
      state: { session: sessionWithRole("manager") },
    });
    failingApi.listEnvironments = async () => {
      throw new HubApiError(403, { code: "forbidden", message: "Nope" });
    };
    const { panel: errorPanel } = await openEnvironments(failingApi, "en");
    const alert = await within(errorPanel).findByRole("alert");
    expect(alert).toHaveTextContent("You do not have permission to perform this action.");
    expect(within(errorPanel).getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });

  it("keeps task deployment status honest for checkout-sync needs-attention and not-deployed states", async () => {
    const api = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        taskDeployments: {
          [TASK_ID]: {
            task_id: TASK_ID,
            project_id: PROJECT_ID,
            task_status: "done",
            deployed: false,
            deployments: [
              {
                environment_id: ALPHA_ID,
                environment_name: "Alpha",
                environment_kind: "alpha",
                deployment_id: ALPHA_DEPLOYMENT,
                status: "succeeded",
                commit_sha: COMMIT_A,
                version_tag: "v1.0.0",
                deployed: false,
                environment_url: "https://alpha.example.invalid",
                updated_at: "2026-12-23T10:05:00.000Z",
              },
            ],
            checkout_sync_needs_attention: true,
            checkout_sync_message: "Checkout sync failed (embedded_credentials).",
            checkout_sync_status: "needs_attention",
          },
        },
      },
    });
    const user = userEvent.setup({ delay: null });
    const cache = memoryCache(makePreferences());
    render(<HubModule api={api} preferencesCache={cache} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("heading", { name: "Deployment status" });
    const section = document.querySelector("[data-task-deployments='true']") as HTMLElement;
    expect(section.getAttribute("data-task-deployed")).toBe("false");
    expect(within(section).getByText("Not deployed")).toBeInTheDocument();
    expect(within(section).getByText(/Checkout sync needs attention/)).toBeInTheDocument();
    expect(section.querySelector("[data-task-deployment-deployed='false']")).not.toBeNull();
  });

  it("reconciles environment and checkout-sync SSE events into live query invalidation", () => {
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const bridge = new RealtimeQueryBridge(queryClient, {});
    const invalidateSpy = vi.spyOn(queryClient, "invalidateQueries");
    const envelope = (
      seq: number,
      type: string,
      payload: Record<string, unknown>,
    ): EventEnvelope => ({
      id: `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(seq).padStart(4, "0")}`,
      seq,
      stream_id: `project:${PROJECT_ID}`,
      type,
      version: 1,
      project_id: PROJECT_ID,
      occurred_at: "2026-12-23T10:05:00.000Z",
      actor: { kind: "user", id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99" },
      payload,
    });

    // Actual server deployment events carry task_ids (and task_id only for direct task
    // deployments); task summaries must reconcile from that real payload shape.
    bridge.apply(
      envelope(701, "environment.deployment_status_changed", {
        deployment_id: ALPHA_DEPLOYMENT,
        environment_id: ALPHA_ID,
        source_type: "candidate",
        task_id: null,
        task_ids: [TASK_ID],
        to_status: "succeeded",
      }),
    );
    let keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.environments(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.taskDeployments(TASK_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.taskDeploymentsAll));
    expect(keys).toContain(JSON.stringify(queryKeys.task(TASK_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.needsAttention(PROJECT_ID)));

    invalidateSpy.mockClear();
    bridge.apply(
      envelope(702, "checkout.sync_failed", {
        task_id: TASK_ID,
        status: "needs_attention",
        error_code: "embedded_credentials",
      }),
    );
    keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.environments(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.taskDeployments(TASK_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.board(PROJECT_ID)));

    invalidateSpy.mockClear();
    bridge.apply(envelope(703, "environment.push_observed", {
      task_id: TASK_ID, environment_id: ALPHA_ID, stage: "publish", reason: "netsdk1152",
    }));
    keys = invalidateSpy.mock.calls.map(([arg]) => JSON.stringify(arg?.queryKey));
    expect(keys).toContain(JSON.stringify(queryKeys.environments(PROJECT_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.taskDeployments(TASK_ID)));
    expect(keys).toContain(JSON.stringify(queryKeys.taskDeploymentsAll));
  });
});

describe("AT-S16 environment API client routes", () => {
  it("accepts PostgreSQL key ordering but rejects altered nested settings and an unexpected creation revision", async () => {
    const saved = environment(ALPHA_ID, "Alpha", "alpha", { provider_config: observedProvider });
    const reply = structuredClone(saved);
    const api = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.test",
      fetchImpl: async () => Response.json(reply),
    }));
    const provider = {
      ...observedProvider,
      observe_push: Object.fromEntries(Object.entries(observedProvider.observe_push).reverse()),
    };
    const input = { name: "Alpha", slug: "alpha", kind: "alpha" as const, provider_config: provider };
    await expect(api.createEnvironment(PROJECT_ID, input)).resolves.toEqual(saved);
    reply.revision = 2;
    await expect(api.createEnvironment(PROJECT_ID, input)).rejects.toMatchObject({ code: "invalid_server_response" });
    reply.revision = 1;
    reply.provider_config = { ...provider, observe_push: { ...provider.observe_push, publish_job: "another" } };
    await expect(api.createEnvironment(PROJECT_ID, input)).rejects.toMatchObject({ code: "invalid_server_response" });
  });

  it("requires the server's 204 deletion receipt and includes the revision in the URL", async () => {
    let status = 200;
    const api = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.test",
      fetchImpl: async (url, init) => {
        expect(init?.method).toBe("DELETE");
        expect(String(url)).toBe(`https://atrium.test/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}?expected_revision=7`);
        return new Response(status === 204 ? null : "{}", { status });
      },
    }));
    await expect(api.deleteEnvironment(PROJECT_ID, ALPHA_ID, 7)).rejects.toMatchObject({ code: "invalid_server_response" });
    status = 204;
    await expect(api.deleteEnvironment(PROJECT_ID, ALPHA_ID, 7)).resolves.toBeUndefined();
  });
  it.each([
    "deployments", "events", "target", "trigger", "refresh", "cancel", "rollback", "production", "create", "edit",
  ] as const)("checks the %s response against the original request in the HTTP client", async action => {
    const row = makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A);
    const body = {
      deployments: { items: [{ ...row, project_id: "another" }] },
      events: { items: [{ id: 1, environment_id: PROD_ID, event_type: "private" }] },
      target: { project_id: "another", environment_id: PROD_ID, requires_approval: true },
      trigger: { ...row, commit_sha: COMMIT_B },
      refresh: { ...row, id: "another" },
      cancel: { ...row, status: "building" },
      rollback: { ...row, rollback_of_deployment_id: "another" },
      production: { ...row, environment_id: PROD_ID, source_ref: "beta:another" },
      create: environment(PROD_ID, "Foreign", "production"),
      edit: environment(BETA_ID, "Beta", "beta"),
    }[action];
    const api = createHubApi(createFetchTransport({
      baseUrl: "https://atrium.test",
      fetchImpl: async () => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } }),
    }));
    const send = {
      deployments: () => api.listEnvironmentDeployments(PROJECT_ID, ALPHA_ID),
      events: () => api.listEnvironmentEvents(PROJECT_ID, ALPHA_ID),
      target: () => api.getProductionTarget(PROJECT_ID, PROD_ID),
      trigger: () => api.triggerEnvironmentDeployment(PROJECT_ID, ALPHA_ID, { source_type: "commit", commit_sha: COMMIT_A }),
      refresh: () => api.refreshEnvironmentDeployment(PROJECT_ID, ALPHA_ID, ALPHA_DEPLOYMENT),
      cancel: () => api.cancelEnvironmentDeployment(PROJECT_ID, ALPHA_ID, ALPHA_DEPLOYMENT),
      rollback: () => api.rollbackEnvironmentDeployment(PROJECT_ID, ALPHA_ID, { target_deployment_id: PROD_DEPLOYMENT_OLD }),
      production: () => api.deployProduction(PROJECT_ID, PROD_ID, { beta_deployment_id: BETA_DEPLOYMENT, reason: "OK", confirmed: true }),
      create: () => api.createEnvironment(PROJECT_ID, { kind: "alpha", name: "Alpha", slug: "alpha" }),
      edit: () => api.updateEnvironment(PROJECT_ID, ALPHA_ID, { expected_revision: 1, name: "Alpha renamed" }),
    }[action];
    await expect(send()).rejects.toMatchObject({ code: "invalid_server_response" });
  });
  it.each(["listEnvironments", "listEnvironmentCandidates"] as const)(
    "requires a real ordered list of project rows for %s", async operation => {
      const row = operation === "listEnvironments"
        ? environment(BETA_ID, "Beta", "beta") : candidate("candidate-1", "Historical build");
      for (const body of [{}, { items: null }, { items: [row, row] }, { items: [{ ...row, project_id: "other" }] }]) {
        const api = createHubApi(createFetchTransport({
          baseUrl: "https://atrium.test",
          fetchImpl: async () => new Response(JSON.stringify(body), { headers: { "Content-Type": "application/json" } }),
        }));
        await expect(api[operation](PROJECT_ID)).rejects.toMatchObject({ code: "invalid_server_response" });
      }
    },
  );

  it("builds the exact project-scoped environment/deployment/candidate routes", async () => {
    const calls: Array<{ method: string; path: string; body: unknown }> = [];
    const fetchImpl = (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input));
      calls.push({
        method: init?.method ?? "GET",
        path: url.pathname + url.search,
        body: init?.body ? JSON.parse(String(init.body)) : undefined,
      });
      const path = url.pathname;
      const alpha = environment(ALPHA_ID, "Alpha", "alpha");
      const reply = () => {
        if (path.endsWith("/environments")) return init?.method === "POST" ? alpha : { items: [alpha] };
        if (init?.method === "PATCH") return { ...alpha, revision: 2, name: "Alpha 2" };
        if (path.endsWith("/environment-candidates")) return { items: [candidate("candidate-1", "Beta")] };
        if (path.endsWith("/production-target")) return {
          environment_id: PROD_ID, project_id: PROJECT_ID, latest_stable_beta: null,
          current_deployment: null, previous_succeeded_deployment: null, requires_approval: true,
        };
        if (path.endsWith("/production-deployments")) return makeDeployment(PROD_DEPLOYMENT_CURRENT, PROD_ID, "building", COMMIT_A, {
          source_type: "tag", source_ref: `beta:${BETA_DEPLOYMENT}`, candidate_id: "candidate-1",
          snapshot: { environment_kind: "production", environment_id: PROD_ID, environment_revision: 1,
            beta_environment_id: BETA_ID, beta_deployment_id: BETA_DEPLOYMENT, beta_commit_sha: COMMIT_A,
            beta_version_tag: "v1.0.0", approval_pending: false, required_approvals: 1, approval_count: 1 },
        });
        if (path.endsWith("/rollback")) return makeDeployment("restored", ALPHA_ID, "building", COMMIT_A, {
          rollback_of_deployment_id: ALPHA_DEPLOYMENT,
        });
        if (path.endsWith("/cancel")) return makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "cancelled", COMMIT_A);
        if (path.endsWith("/refresh")) return makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A);
        if (path.includes("/tasks/")) return {
          project_id: PROJECT_ID, task_id: TASK_ID, task_status: "done", deployed: false, deployments: [],
          checkout_sync_needs_attention: false,
        };
        if (path.endsWith("/deployments") && init?.method === "POST") {
          return makeDeployment(ALPHA_DEPLOYMENT, ALPHA_ID, "building", COMMIT_A, { version_tag: null });
        }
        return { items: [] };
      };
      const body = reply();
      return new Response(JSON.stringify(body), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }) as typeof fetch;
    const api: HubApi = createHubApi(createFetchTransport({ baseUrl: "https://atrium.test", fetchImpl }));

    await api.listEnvironments(PROJECT_ID);
    expect(calls.at(-1)).toMatchObject({ method: "GET", path: `/api/v1/projects/${PROJECT_ID}/environments` });
    await api.createEnvironment(PROJECT_ID, { name: "Alpha", slug: "alpha", kind: "alpha" });
    expect(calls.at(-1)?.body).toMatchObject({ name: "Alpha", slug: "alpha", kind: "alpha" });
    await api.updateEnvironment(PROJECT_ID, ALPHA_ID, { expected_revision: 1, name: "Alpha 2" });
    expect(calls.at(-1)).toMatchObject({
      method: "PATCH",
      path: `/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}`,
    });
    await api.triggerEnvironmentDeployment(PROJECT_ID, ALPHA_ID, {
      source_type: "commit",
      commit_sha: COMMIT_A,
    });
    expect(calls.at(-1)?.path).toBe(
      `/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}/deployments`,
    );
    await api.refreshEnvironmentDeployment(PROJECT_ID, ALPHA_ID, ALPHA_DEPLOYMENT);
    expect(calls.at(-1)?.path).toBe(
      `/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}/deployments/${ALPHA_DEPLOYMENT}/refresh`,
    );
    await api.cancelEnvironmentDeployment(PROJECT_ID, ALPHA_ID, ALPHA_DEPLOYMENT, "stop");
    expect(calls.at(-1)?.body).toEqual({ reason: "stop" });
    await api.rollbackEnvironmentDeployment(PROJECT_ID, ALPHA_ID, {
      target_deployment_id: ALPHA_DEPLOYMENT,
      reason: "bad",
    });
    expect(calls.at(-1)?.path).toBe(
      `/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}/rollback`,
    );
    await api.listEnvironmentCandidates(PROJECT_ID);
    expect(calls.at(-1)?.path).toBe(`/api/v1/projects/${PROJECT_ID}/environment-candidates`);
    await api.deployProduction(PROJECT_ID, PROD_ID, {
      beta_deployment_id: BETA_DEPLOYMENT,
      reason: "ok",
      confirmed: true,
    });
    expect(calls.at(-1)?.path).toBe(
      `/api/v1/projects/${PROJECT_ID}/environments/${PROD_ID}/production-deployments`,
    );
    await api.listEnvironmentEvents(PROJECT_ID, ALPHA_ID);
    expect(calls.at(-1)?.path).toBe(
      `/api/v1/projects/${PROJECT_ID}/environments/${ALPHA_ID}/events`,
    );
    await api.getTaskDeployments(TASK_ID);
    expect(calls.at(-1)?.path).toBe(`/api/v1/tasks/${TASK_ID}/deployments`);
  });
});

describe("AT-S16 generic webhook provider configuration", () => {
  it("requires a status URL confirmation path before saving a generic webhook", async () => {
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager") },
    });
    const { user, panel } = await openEnvironments(api);
    const addButtons = within(panel).getAllByRole("button", { name: "Add environment" });
    await user.click(addButtons[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "No status webhook");
    await user.type(within(dialog).getByLabelText("Slug"), "no-status-webhook");
    await user.selectOptions(within(dialog).getByLabelText("Provider"), "generic_webhook");
    await user.type(
      within(dialog).getByLabelText("Webhook URL"),
      "https://ci.example.invalid/hooks/deploy",
    );
    await user.type(
      within(dialog).getByLabelText(/Secret reference/),
      "secret://atrium/webhook-hmac",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Please correct the highlighted values.",
    );
    expect(api.calls.some((call) => call.method === "createEnvironment")).toBe(false);
    await user.type(
      within(dialog).getByLabelText("Status URL"),
      "https://ci.example.invalid/status/1",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "createEnvironment")?.args[1]).toMatchObject({
      provider_config: {
        provider: "generic_webhook",
        webhook_url: "https://ci.example.invalid/hooks/deploy",
        status_url: "https://ci.example.invalid/status/1",
        secret_ref: "secret://atrium/webhook-hmac",
      },
    });
  });

  it("creates and edits an environment with webhook, status/cancel URL and image repository", async () => {
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager") },
    });
    const { user, panel } = await openEnvironments(api);
    expect(await within(panel).findByText("No environments configured yet.")).toBeInTheDocument();

    const addButtons = within(panel).getAllByRole("button", { name: "Add environment" });
    await user.click(addButtons[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "Webhook lane");
    await user.type(within(dialog).getByLabelText("Slug"), "webhook-lane");
    await user.selectOptions(within(dialog).getByLabelText("Provider"), "generic_webhook");
    await user.type(
      within(dialog).getByLabelText("Webhook URL"),
      "https://ci.example.invalid/hooks/deploy",
    );
    await user.type(
      within(dialog).getByLabelText("Status URL"),
      "https://ci.example.invalid/status/1",
    );
    await user.type(
      within(dialog).getByLabelText("Cancel URL (optional)"),
      "https://ci.example.invalid/hooks/cancel",
    );
    await user.type(
      within(dialog).getByLabelText("Image repository"),
      "registry.example.invalid/atrium/app",
    );
    await user.type(within(dialog).getByLabelText(/Secret reference/), "Bearer raw-secret");
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Reference only (secret://, env://, vault://, ref://). Never paste secrets.",
    );
    expect(api.calls.some((call) => call.method === "createEnvironment")).toBe(false);

    const secretInput = within(dialog).getByLabelText(/Secret reference/);
    await user.clear(secretInput);
    await user.type(secretInput, "secret://atrium/webhook-hmac");
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "createEnvironment")?.args[1]).toMatchObject({
      name: "Webhook lane",
      slug: "webhook-lane",
      kind: "custom",
      provider_config: {
        provider: "generic_webhook",
        webhook_url: "https://ci.example.invalid/hooks/deploy",
        status_url: "https://ci.example.invalid/status/1",
        cancel_url: "https://ci.example.invalid/hooks/cancel",
        image_repository: "registry.example.invalid/atrium/app",
        secret_ref: "secret://atrium/webhook-hmac",
      },
    });
    const card = (await waitFor(() => {
      const element = panel.querySelector("[data-environment-id]");
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await user.click(within(card).getByRole("button", { name: "Edit" }));
    const editDialog = await screen.findByRole("dialog");
    expect(within(editDialog).getByLabelText("Webhook URL")).toHaveValue(
      "https://ci.example.invalid/hooks/deploy",
    );
    expect(within(editDialog).getByLabelText("Status URL")).toHaveValue(
      "https://ci.example.invalid/status/1",
    );
    expect(within(editDialog).getByLabelText("Cancel URL (optional)")).toHaveValue(
      "https://ci.example.invalid/hooks/cancel",
    );
    expect(within(editDialog).getByLabelText("Image repository")).toHaveValue(
      "registry.example.invalid/atrium/app",
    );
    const statusInput = within(editDialog).getByLabelText("Status URL");
    await user.clear(statusInput);
    await user.type(statusInput, "https://ci.example.invalid/status/2");
    await user.click(within(editDialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(api.calls.find((call) => call.method === "updateEnvironment")?.args[2]).toMatchObject({
      provider_config: {
        provider: "generic_webhook",
        webhook_url: "https://ci.example.invalid/hooks/deploy",
        status_url: "https://ci.example.invalid/status/2",
        cancel_url: "https://ci.example.invalid/hooks/cancel",
        image_repository: "registry.example.invalid/atrium/app",
        secret_ref: "secret://atrium/webhook-hmac",
      },
    });
  });
});

describe("AT-S16 provider configuration preservation on edit", () => {
  it("keeps candidate_workflow and aliased Gitea destinations when only the name is edited", async () => {
    const originalProviderConfig = {
      provider: "gitea_actions",
      gitea_url: "https://gitea.example.invalid",
      repository: "atrium/example",
      workflow: ".gitea/workflows/deploy-custom.yml",
      candidate_workflow: ".gitea/workflows/candidate-custom.yml",
      ref: "release/dev",
      image_repository: "registry.example.invalid/atrium/app",
      secret_ref: "secret://atrium/gitea-token",
    };
    const giteaEnvironment = environment(ALPHA_ID, "Alpha Gitea", "alpha", {
      provider_config: originalProviderConfig,
    });
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager"), environments: [giteaEnvironment] },
    });
    const { user, panel } = await openEnvironments(api);

    const card = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id='${ALPHA_ID}']`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await user.click(within(card).getByRole("button", { name: "Edit" }));
    const editDialog = await screen.findByRole("dialog");
    // Alias-based destination is loaded into the form so saving unrelated edits stays valid.
    expect(within(editDialog).getByLabelText("Base URL")).toHaveValue(
      "https://gitea.example.invalid",
    );
    expect(within(editDialog).getByLabelText("Workflow")).toHaveValue(
      ".gitea/workflows/deploy-custom.yml",
    );

    const nameInput = within(editDialog).getByLabelText("Name");
    await user.clear(nameInput);
    await user.type(nameInput, "Alpha Gitea Renamed");
    await user.click(within(editDialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    const updateCall = api.calls.find((call) => call.method === "updateEnvironment");
    expect(updateCall?.args[2]).toMatchObject({
      name: "Alpha Gitea Renamed",
      provider_config: originalProviderConfig,
    });
    expect((updateCall?.args[2] as { provider_config: Record<string, unknown> }).provider_config)
      .toEqual(originalProviderConfig);
    const persisted = api.state.environments.find((item) => item.id === ALPHA_ID);
    expect(persisted?.name).toBe("Alpha Gitea Renamed");
    expect(persisted?.provider_config).toEqual(originalProviderConfig);
  });

  it("keeps aliased generic webhook URLs when only the name is edited", async () => {
    const originalProviderConfig = {
      provider: "generic_webhook",
      url: "https://ci.example.invalid/hooks/deploy",
      status_url: "https://ci.example.invalid/status/1",
      cancel_url: "https://ci.example.invalid/hooks/cancel",
      image_repository: "registry.example.invalid/atrium/app",
      secret_ref: "secret://atrium/webhook-hmac",
    };
    const webhookEnvironment = environment(BETA_ID, "Webhook lane", "custom", {
      provider_config: originalProviderConfig,
    });
    const api = createFakeHubApi({
      state: { session: sessionWithRole("manager"), environments: [webhookEnvironment] },
    });
    const { user, panel } = await openEnvironments(api);

    const card = (await waitFor(() => {
      const element = panel.querySelector(`[data-environment-id='${BETA_ID}']`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await user.click(within(card).getByRole("button", { name: "Edit" }));
    const editDialog = await screen.findByRole("dialog");
    expect(within(editDialog).getByLabelText("Webhook URL")).toHaveValue(
      "https://ci.example.invalid/hooks/deploy",
    );
    const nameInput = within(editDialog).getByLabelText("Name");
    await user.clear(nameInput);
    await user.type(nameInput, "Webhook lane renamed");
    await user.click(within(editDialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    const updateCall = api.calls.find((call) => call.method === "updateEnvironment");
    expect((updateCall?.args[2] as { provider_config: Record<string, unknown> }).provider_config)
      .toEqual(originalProviderConfig);
    const persisted = api.state.environments.find((item) => item.id === BETA_ID);
    expect(persisted?.name).toBe("Webhook lane renamed");
    expect(persisted?.provider_config).toEqual(originalProviderConfig);
  });
});

describe("AT-S16 board task deployment state", () => {
  const DONE_TASK_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45";

  it.each(["missing row", "not current", "failed", "needs attention", "duplicate", "mismatched total"] as const)(
    "withholds a deployment badge and explains %s evidence in the task detail", async change => {
      const item = {
        environment_id: ALPHA_ID, environment_kind: "alpha" as const, environment_name: "Private Alpha",
        deployment_id: ALPHA_DEPLOYMENT, commit_sha: COMMIT_A, updated_at: "2026-12-23T10:00:00Z",
        status: change === "failed" ? "failed" as const : "succeeded" as const,
        deployed: true, is_current: change !== "not current",
      };
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member"),
        taskDeployments: { [TASK_ID]: {
          task_id: TASK_ID, project_id: PROJECT_ID, task_status: "done", deployed: change !== "mismatched total",
          deployments: change === "missing row" ? [] : change === "duplicate" ? [item, item] : [item],
          checkout_sync_needs_attention: change === "needs attention",
        } },
      } });
      const user = userEvent.setup({ delay: null });
      render(<HubModule api={api} preferencesCache={memoryCache(makePreferences())} />);
      await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
      await screen.findByRole("heading", { name: "Deployment status" });
      const section = document.querySelector<HTMLElement>("[data-task-deployments='true']")!;
      expect(await within(section).findByRole("alert")).toHaveTextContent("Could not verify the server response");
      expect(section).not.toHaveTextContent("Private Alpha");
      expect(section).toHaveAttribute("data-task-deployed", "false");
      await user.click(screen.getByRole("tab", { name: "Board" }));
      await screen.findByText("Add receipt PDF export");
      expect(document.querySelector(`[data-board-card="${TASK_ID}"] [data-board-deployment]`)).toBeNull();
    },
  );

  it.each(["missing scope", "different project", "no project"] as const)(
    "does not read delivery history with a PAT scoped to %s", async change => {
      const api = createFakeHubApi({ state: {
        session: sessionWithRole("member", {
          kind: "pat", project_ids: change === "no project" ? [] : [change === "different project" ? "another" : PROJECT_ID],
          scopes: change === "missing scope" ? ["task:read"] : ["task:read", "environment:read"],
        }),
      } });
      const user = userEvent.setup({ delay: null });
      render(<HubModule api={api} preferencesCache={memoryCache(makePreferences())} />);
      await user.click(await screen.findByRole("button", { name: /Add receipt PDF export/ }));
      expect(api.calls.some(call => call.method === "getTaskDeployments")).toBe(false);
      expect(screen.queryByRole("heading", { name: "Deployment status" })).toBeNull();
      expect(screen.queryByRole("tab", { name: "Environments" })).toBeNull();
    },
  );

  it("allows a project:read PAT to see its project history without deploy controls", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("manager", { kind: "pat", project_ids: [PROJECT_ID], scopes: ["task:read", "project:read"] }),
      environments: [environment(ALPHA_ID, "Alpha", "alpha")],
    } });
    const { panel } = await openEnvironments(api);
    expect(await within(panel).findByRole("button", { name: "Show timeline for Alpha" })).toBeVisible();
    expect(panel.querySelector("[data-environment-deploy]")).toBeNull();
  });

  it("explains the pending step directly on the card without claiming success", async () => {
    const api = createFakeHubApi({ state: {
      session: sessionWithRole("member"),
      taskDeployments: { [DONE_TASK_ID]: {
        task_id: DONE_TASK_ID, project_id: PROJECT_ID, task_status: "done",
        deployed: false, deployments: [], checkout_sync_needs_attention: false,
        push_observations: [{
          environment_id: ALPHA_ID, environment_name: "Alpha", stage: "readiness",
          commit_sha: COMMIT_B, reason: "not_ready", updated_at: "2026-12-26T09:00:00Z",
        }],
      } },
    } });
    const user = userEvent.setup({ delay: null });
    render(<HubModule api={api} preferencesCache={memoryCache(makePreferences())} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /^Done/ }));
    const stage = await screen.findByText("Service readiness");
    expect(stage.closest("[data-board-card]")).toHaveAttribute("data-board-card", DONE_TASK_ID);
    expect(stage).toHaveAttribute("title", "The service has not confirmed readiness.");
    expect(stage.closest("[data-push-stage]")).toHaveTextContent("Alpha");
    expect(screen.queryByText("Deployed")).toBeNull();
  });

  it("renders deployed environment and checkout-sync attention honestly on board cards", async () => {
    const deployedApi = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        taskDeployments: {
          [DONE_TASK_ID]: {
            task_id: DONE_TASK_ID,
            project_id: PROJECT_ID,
            task_status: "done",
            deployed: true,
            deployments: [
              {
                environment_id: ALPHA_ID,
                environment_name: "Alpha",
                environment_kind: "alpha",
                deployment_id: ALPHA_DEPLOYMENT,
                status: "succeeded",
                commit_sha: COMMIT_A,
                version_tag: "v1.0.0",
                deployed: true,
                is_current: true,
                environment_url: "https://alpha.example.invalid",
                updated_at: "2026-12-23T10:05:00.000Z",
              },
            ],
            checkout_sync_needs_attention: false,
            checkout_sync_message: null,
            checkout_sync_status: "succeeded",
          },
        },
      },
    });
    const user = userEvent.setup({ delay: null });
    render(
      <HubModule
        api={deployedApi}
        preferencesCache={memoryCache({ ...makePreferences(), locale: "en" })}
      />,
    );
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("tab", { name: /^Done/ }));
    const card = (await waitFor(() => {
      const element = document.querySelector(`[data-board-card="${DONE_TASK_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await waitFor(() =>
      expect(card.querySelector("[data-board-deployment='deployed']")).not.toBeNull(),
    );
    expect(within(card).getByText("Deployed")).toBeInTheDocument();
    expect(card.querySelector("[data-board-deployment-environments='Alpha']")).not.toBeNull();
    cleanup();

    const attentionApi = createFakeHubApi({
      state: {
        session: sessionWithRole("manager"),
        taskDeployments: {
          [DONE_TASK_ID]: {
            task_id: DONE_TASK_ID,
            project_id: PROJECT_ID,
            task_status: "done",
            deployed: false,
            deployments: [
              {
                environment_id: ALPHA_ID,
                environment_name: "Alpha",
                environment_kind: "alpha",
                deployment_id: ALPHA_DEPLOYMENT,
                status: "succeeded",
                commit_sha: COMMIT_A,
                version_tag: "v1.0.0",
                deployed: false,
                environment_url: "https://alpha.example.invalid",
                updated_at: "2026-12-23T10:05:00.000Z",
              },
            ],
            checkout_sync_needs_attention: true,
            checkout_sync_message: "Checkout sync failed (embedded_credentials).",
            checkout_sync_status: "needs_attention",
          },
        },
      },
    });
    const attentionUser = userEvent.setup({ delay: null });
    render(
      <HubModule
        api={attentionApi}
        preferencesCache={memoryCache({ ...makePreferences(), locale: "en" })}
      />,
    );
    await screen.findByText("Add receipt PDF export");
    await attentionUser.click(screen.getByRole("tab", { name: /^Done/ }));
    const attentionCard = (await waitFor(() => {
      const element = document.querySelector(`[data-board-card="${DONE_TASK_ID}"]`);
      expect(element).not.toBeNull();
      return element as HTMLElement;
    })) as HTMLElement;
    await waitFor(() =>
      expect(attentionCard.querySelector("[data-board-deployment='needs_attention']")).not.toBeNull(),
    );
    expect(within(attentionCard).queryByText("Deployed")).not.toBeInTheDocument();
    expect(within(attentionCard).getByText("Not deployed")).toBeInTheDocument();
    expect(within(attentionCard).getByText("Checkout sync needs attention")).toBeInTheDocument();
    cleanup();
  });
});

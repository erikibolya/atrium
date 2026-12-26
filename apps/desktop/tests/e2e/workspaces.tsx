import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import type { TaskView } from "../../src/modules/hub/types";
import {
  createRuntimeForTest, makeRuntimeServer, makeRuntimeSession, RUNTIME_PROJECT_ID,
  RUNTIME_PROJECT_ID_2, RUNTIME_STUDY_ID, RUNTIME_TIME,
} from "../p6_05_runtime_fakes";
import "../../src/styles.css";

// The signed-in desktop shell with a synthetic project. No desktop profile or live server.
const query = new URLSearchParams(location.search);
const locale = query.get("locale") === "cs" ? "cs" : "en";
const theme = query.get("theme") ?? "atrium-light";
const session = makeRuntimeSession();
if (query.has("member")) {
  session.account.global_role = "member";
  session.principal.global_role = "member";
  for (const project of session.available_projects ?? []) project.role = "member";
}
const server = makeRuntimeServer({ preferencesLocale: locale, authSession: session });
const handle = server.handler;
const designer = {
  id: "role-1", project_id: RUNTIME_PROJECT_ID, key: "designer", name: "Designer",
  status: "active", revision: 1, agent_name: "designer", prompt: "Keep the brief private.",
  permissions: { shell: "deny" }, model: "", agent_count: 1,
};
const studies = `/api/v1/projects/${RUNTIME_PROJECT_ID}/design/studies`;
const teamId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e45";
const activity = query.has("activity");
const recovery = query.get("recovery");
const parent: TaskView = {
  id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ea1", project_id: RUNTIME_PROJECT_ID, team_id: teamId,
  title: "Klávesnice v pokladně", kind: "implementation", priority: 2, role_key: "programmer",
  description: "Zákazník musí mít možnost dokončit nákup pomocí klávesnice.",
  acceptance_criteria: "Tab přejde na souhrn objednávky.", revision: 4, status: activity ? "running" : "blocked",
  attempts_used: 3, max_attempts: 5, same_signature_streak: 1, infrastructure_attempts: 0,
  needs_attention_reason: recovery === "scope" ? "scope_budget_escalation" : "external_dependency",
  created_at: RUNTIME_TIME, updated_at: RUNTIME_TIME,
};
const tasks = [parent];
const finding = {
  file: "src/checkout.ts", line: 42, severity: "major", message: "Opravit pořadí klávesy Tab",
};
if (query.has("generation")) {
  // An old managed sign-in failure, saved before the worker learned to preflight.
  handle({ method: "POST", path: studies, body: { title: "Simplify checkout", brief: "Retain the order summary." } });
  Object.assign(server.designStudies.get(RUNTIME_STUDY_ID)!, {
    state: "generation_failed", generation_state: "failed", revision: 4,
  });
  Object.assign(server.designGenerationJobs.get(RUNTIME_STUDY_ID)![0]!, {
    state: "failed", failure_class: "configuration", failure_code: "opencode_config_invalid",
    failure_message: "Managed sign-in requires an explicit provider/model.",
  });
}
server.handler = (request) => {
  const url = new URL(request.path, location.origin);
  const [, , , , project_id, resource] = url.pathname.split("/");
  const reply = (value: unknown) => ({
    status: 200, body: JSON.stringify(value), content_type: "application/json",
  });
  const list = (items: unknown[]) => reply({ project_id, items, has_more: false, next_cursor: null });
  if ((recovery || activity) && url.pathname.startsWith("/api/v1/tasks/")) {
    const task = tasks.find(item => url.pathname.split("/")[4] === item.id);
    if (!task) return handle(request);
    if (request.method === "GET") {
      switch (resource) {
        case "feedback":
          return reply({
            task_id: task.id, project_id: task.project_id, task_status: task.status, task_revision: task.revision,
            retry_guidance: task.retry_guidance, max_infrastructure_attempts: 5,
            decisions: { has_more: false, items: task.id === parent.id ? [{
              id: "review", task_id: task.id, run_id: "run", source: "reviewer_agent", verdict: "reject",
              findings: [finding, { ...finding, line: 55, message: "Doplnit popisek tlačítka" }],
              created_at: RUNTIME_TIME, policy_snapshot: {},
            }] : [] },
          });
        case "runs":
        case "comments": return list([]);
        case undefined: return reply(task);
      }
    }
    const body = request.body as Record<string, unknown> | undefined;
    if (request.method === "POST" && task === parent && parent.revision === 4 && body?.expected_revision === 4) {
      if (resource === "split" && JSON.stringify(body.findings) === JSON.stringify([finding])) {
        const child = { ...parent, parent_id: parent.id, id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9ea2",
          title: `Fix major finding in src/checkout.ts:42: ${finding.message}`, status: "backlog" as const,
          attempts_used: 0, same_signature_streak: 0, revision: 1, needs_attention_reason: undefined };
        tasks.push(child);
        parent.revision++;
        return reply({ parent, children: [{ key: "finding-one", task: child }], parent_derived_status: "backlog" });
      }
      if (resource === "unblock" && body.reason === "Guidance: Záznam je v docs/check.md" &&
        body.grant_extra_attempts === 0 && body.reset_signature_streak === false) {
        Object.assign(parent, { status: "ready", revision: 5, needs_attention_reason: undefined,
          retry_guidance: body.reason.slice(10) });
        return reply({ task: parent, granted_extra_attempts: 0, reset_signature_streak: false });
      }
    }
  }
  if (request.method === "PATCH" && url.pathname === `/api/v1/projects/${RUNTIME_PROJECT_ID}/roles/${designer.id}`) {
    const body = request.body as Record<string, unknown>;
    if (query.has("member") || body.expected_revision !== designer.revision ||
        typeof body.model !== "string" || Object.keys(body).some(k => !["model", "expected_revision"].includes(k))) {
      return handle(request);
    }
    designer.model = body.model;
    designer.revision++;
    return reply(designer);
  }
  if (request.method === "POST" && url.pathname === `${studies}/${RUNTIME_STUDY_ID}/generations`) {
    const body = request.body as Record<string, unknown>;
    if (body.expected_revision !== 4 || designer.model !== "local/vision" || designer.revision !== 2) {
      return handle(request);
    }
    const study = server.designStudies.get(RUNTIME_STUDY_ID)!;
    const jobs = server.designGenerationJobs.get(RUNTIME_STUDY_ID)!;
    const job = {
      ...jobs[0], id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f99", state: "queued",
      failure_class: undefined, failure_code: undefined, failure_message: undefined,
    };
    jobs.unshift(job);
    Object.assign(study, { generation_job_id: job.id, generation_state: "queued", state: "generating", revision: 5 });
    return reply({ study, job, replayed: false });
  }
  if (request.method === "GET" && url.pathname === "/api/v1/me/preferences") {
    return reply({ ...JSON.parse(handle(request).body), theme_id: theme });
  }
  if (request.method === "GET" && url.pathname.startsWith("/api/v1/projects/")) {
    const team_id = teamId;
    const people = [
      ["Milo", "programmer", "Programmer"], ["Nova", "designer", "Designer"],
      ["Aria", "orchestrator", "Orchestrator"], ["Vera", "reviewer", "Reviewer"],
      ["Quinn", "qa", "QA"],
    ] as const;
    switch (resource) {
      case "briefs":
        if (project_id === RUNTIME_PROJECT_ID_2) return list([]);
        break;
      case "teams":
        return list([{ id: team_id, project_id, name: "Development", is_default: true,
          counts: { agents: people.length, active_agents: people.length, roles: people.length, tasks: 0, boosts: 0 } }]);
      case "agents":
        return list(people.map(([name, role_key], i) => ({
          id: `agent-${i}`, project_id, role_key, name, team_id, desk_index: i, status: "active",
          ...(activity && i === 0 ? { effective_model: "local/regular", effective_model_source: "global_default" } : {}),
        })));
      case "roles":
        return list(people.map(([, key, name], i) =>
          key === "designer" && project_id === RUNTIME_PROJECT_ID ? designer : {
            id: `role-${i}`, project_id, key, name, team_id, status: "active", agent_count: 1,
          }).filter(role => !url.searchParams.get("role_key") || url.searchParams.get("role_key") === role.key));
      case "model-availability":
        return list(activity ? [{
          id: "pause", project_id, task_id: parent.id, task_title: parent.title, team_id, agent_id: "agent-4",
          role_key: "qa", role_name: "QA", worker_name: "Build host", required_model: "local/check",
          reason: "agent_model_not_offered", status: "active", created_at: RUNTIME_TIME, updated_at: RUNTIME_TIME,
        }] : []);
      case "tasks": return list(recovery && project_id === parent.project_id ? tasks : []);
      case "runs":
        return list(activity ? [{ id: "run", task_id: parent.id, agent_id: "agent-0", status: "running",
          agent_model: "local/strong", agent_model_source: "escalation", agent_team_id: team_id }] : []);
      case "artifacts":
        return list([]);
      case "supervisor":
        return reply({ project_id, state: "healthy" });
      case "budgets":
        return reply({ project_id, decision: "allow", waits: [] });
      case "board":
        if (recovery && parent.project_id === project_id) {
          const blocked = parent.status === "blocked";
          return reply({ project_id, revision: parent.revision, as_of_seq: 0, server_time: RUNTIME_TIME,
            counts: { backlog: 0, queued: +!blocked, in_progress: 0, failed: +blocked, done: 0, cancelled: 0, total: 1 },
            total_count: 1, items: [{ ...parent, tab: blocked ? "failed" : "queued", needs_attention: blocked,
              is_goal: tasks.length > 1, children: tasks.slice(1), expanded: false, child_count: tasks.length - 1 }],
            has_more: false });
        }
        return reply({ project_id, revision: 1, as_of_seq: 0, server_time: RUNTIME_TIME,
          counts: { backlog: 0, queued: 0, in_progress: 0, failed: 0, done: 0, cancelled: 0, total: 0 },
          total_count: 0, items: [], has_more: false });
    }
  }
  return handle(request);
};
const { fake, runtime } = createRuntimeForTest({ server, locale, withCaptureInvoke: true });
fake.state.settings.theme_preference = theme;
createRoot(document.getElementById("root")!).render(
  <App runtime={runtime} initialSettings={fake.state.settings} />,
);

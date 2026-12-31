import { newIdempotencyKey } from "../../lib/api/idempotency";
import { requireResponseMatch } from "./errors";
import type { CreateIntakeInput, CreateTaskInput, HubApi, TaskView } from "./types";

const WINDOW_MS = 23 * 60 * 60 * 1000;

/** Keep the key and request in a single disposable snapshot, even during a pending call. */
export function taskSubmission(api: HubApi, project: string, input: CreateIntakeInput, backlog: boolean) {
  return retain(prepare(api, project, input, backlog));
}

function retain(snapshot: ReturnType<typeof prepare> | undefined) {
  const start = Date.now();
  const monotonic = performance.now();
  return {
    remaining: () => {
      const elapsed = Date.now() - start;
      return !snapshot || elapsed < 0 ? 0 : WINDOW_MS - Math.max(elapsed, performance.now() - monotonic);
    },
    discard: () => { snapshot = undefined; },
    create: () => snapshot?.create(),
    check: snapshot?.check && (() => snapshot?.check?.()),
  };
}

function prepare(api: HubApi, project: string, input: CreateIntakeInput, backlog: boolean) {
  const key = newIdempotencyKey();
  const kind = input.kind ?? "implementation";
  const role = input.role_key ?? (kind === "implementation" ? "orchestrator" : undefined);
  const [first, ...rest] = input.message.split(/\r?\n/);
  const headline = first?.trim() ?? "";
  const title = Array.from(headline).slice(0, 200).join("");
  const taskBody: CreateTaskInput = {
    title,
    ...(input.team_id ? { team_id: input.team_id } : {}),
    description: title === headline ? rest.join("\n").trim() || title : input.message,
    kind, priority: input.priority, acceptance_criteria: input.acceptance_criteria, role_key: role,
  };
  // Legacy implicit-team responses may use a server default. A user-selected
  // role is binding even when the server resolves the team.
  const expectedRole = input.team_id ? role : input.role_key;
  const { validate, intake } = validators(project, kind, input.team_id, expectedRole, backlog, input.attachments?.length ?? 0);
  const replayTask = api.replayTask?.bind(api);
  const replayIntake = api.replayIntake?.bind(api);
  return {
    create: () => backlog ? api.createTask(project, taskBody, key).then(validate) : api.createIntake(project, input, key).then(intake),
    check: backlog
      ? replayTask && (() => replayTask(project, taskBody, key).then(validate))
      : replayIntake && (() => replayIntake(project, input, key).then(intake)),
  };
}

// Pending response handlers need only metadata, never the request or attachments.
function validators(project: string, kind: TaskView["kind"], team: string | undefined,
  role: string | undefined, backlog: boolean, count: number) {
  const validate = (task: TaskView) => {
    requireResponseMatch(typeof task?.id === "string" && !!task.id.trim() &&
      task.project_id === project && task.kind === kind &&
      (!team || task.team_id === team) && (!role || task.role_key === role) &&
      (backlog ? task.status === "backlog" : task.status === "ready" ||
        (task.status === "backlog" && !!task.pending_approver_id)));
    return task;
  };
  const intake = (response: Awaited<ReturnType<HubApi["createIntake"]>>) => {
    const artifacts = response?.artifacts;
    requireResponseMatch(Array.isArray(artifacts) && artifacts.length === count &&
      artifacts.every(item => typeof item?.id === "string" && !!item.id.trim() &&
        item.kind === "intake_attachment" && item.project_id === project && item.task_id === response.task?.id) &&
      new Set(artifacts.map(item => item.id)).size === count);
    return validate(response.task);
  };
  return { validate, intake };
}

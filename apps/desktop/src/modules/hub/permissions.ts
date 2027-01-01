import type { ProjectRole, ProjectStatus, SessionView } from "./types";
import { projectSnapshotPending } from "../../lib/events/projects";
import { isUuidV7 } from "@atrium/annotations";

/**
 * UI capability view derived from the server session/principal and project role. The server
 * remains authoritative; these flags only hide or disable controls the current principal cannot
 * use (roles, token scopes, read-only tokens and human-only session actions).
 */
export interface HubPermissions {
  visual?: {
    accountId: string;
    projectId: string;
    scopeKey: string;
    stop: boolean;
    confirm: boolean;
  };
  authenticated: boolean;
  readOnlyProject: boolean;
  canCreateProject: boolean;
  canArchiveProject: boolean;
  canManageProject: boolean;
  /** Manager-level mutating project settings (teams, roles, agents, budgets, schedule, members). */
  canManageSettings: boolean;
  /** Manager-level autonomy schedule/session/proposal actions. */
  canManageAutonomy: boolean;
  canDecideAutonomyFeature: boolean;
  canQueueTask: boolean;
  canWriteTask: boolean;
  canDeleteTask: boolean;
  canUnblockTask?: boolean;
  canReviewHuman: boolean;
  canStopRun: boolean;
  canProposeKnowledge: boolean;
  canApproveKnowledge: boolean;
  canReadEnvironments: boolean;
  canManageEnvironments: boolean;
  canManagePushObservation: boolean;
  canDeployEnvironment: boolean;
  canApproveEnvironment: boolean;
}

const NO_PERMISSIONS: HubPermissions = {
  authenticated: false,
  readOnlyProject: true,
  canCreateProject: false,
  canArchiveProject: false,
  canManageProject: false,
  canManageSettings: false,
  canManageAutonomy: false,
  canDecideAutonomyFeature: false,
  canQueueTask: false,
  canWriteTask: false,
  canDeleteTask: false,
  canReviewHuman: false,
  canStopRun: false,
  canProposeKnowledge: false,
  canApproveKnowledge: false,
  canReadEnvironments: false,
  canManageEnvironments: false,
  canManagePushObservation: false,
  canDeployEnvironment: false,
  canApproveEnvironment: false,
};

export function principalHasScope(session: SessionView | null | undefined, scope: string): boolean {
  if (!session) return false;
  if (session.principal.kind === "session") return true;
  if (session.principal.kind !== "pat") return false;
  const [resource] = scope.split(":");
  return session.principal.scopes.some((candidate) => {
    if (candidate === scope) return true;
    return candidate === `${resource}:*`;
  });
}

export function projectRoleFor(
  session: SessionView | null | undefined,
  projectId: string | undefined,
): ProjectRole | undefined {
  if (!session || !projectId) return undefined;
  return session.available_projects.find((project) => project.id === projectId)?.role;
}

export function derivePermissions(
  session: SessionView | null | undefined,
  project: { id?: string; status?: ProjectStatus } | null | undefined,
): HubPermissions {
  if (!session || session.principal.kind === "agent_token" || session.account?.status !== "active") {
    return NO_PERMISSIONS;
  }
  const globalAdmin =
    session.account.global_role === "owner" || session.account.global_role === "admin";
  const role = projectRoleFor(session, project?.id);
  const isMember = globalAdmin || role === "manager" || role === "member";
  const isManager = globalAdmin || role === "manager";
  const archived = project?.status === "archived";
  const readOnlyToken = session.principal.read_only ||
    (session.principal.kind === "pat" && !!project?.id && !session.principal.project_ids.includes(project.id));
  const humanSession = session.principal.kind === "session";
  const readOnlyProject = archived || projectSnapshotPending(project);
  const mutatingAllowed = !readOnlyProject && !readOnlyToken;
  const { account, principal } = session;
  const grants = session.available_projects.filter(p => p.id === project?.id);
  const anyScope = (...scopes: string[]) => scopes.some(scope => principalHasScope(session, scope));
  const visual = project?.id && isUuidV7(project.id) && project.status === "active" &&
    grants.length === 1 && grants[0]?.status === "active" && !readOnlyProject &&
    isUuidV7(account.id) && principal.account_id === account.id && principal.global_role === account.global_role &&
    (globalAdmin || account.global_role === "member") &&
    (humanSession || (principal.kind === "pat" && principal.token_id && isUuidV7(principal.token_id) &&
      principal.project_ids.includes(project.id))) ? {
      accountId: account.id, projectId: project.id,
      scopeKey: JSON.stringify([account.id, account.revision, account.global_role, role, principal.kind,
        principal.token_id, principal.read_only, principal.project_ids, principal.scopes]),
      stop: isMember && principal.read_only === false && anyScope("task:queue", "task:write", "run:cancel", "run:write"),
      confirm: isMember && principal.read_only === false && anyScope("capture:write", "task:review", "run:write") &&
        anyScope("task:read", "run:read", "capture:read"),
    } : undefined;

  return {
    visual,
    authenticated: true,
    readOnlyProject,
    canCreateProject:
      !readOnlyToken &&
      (session.principal.kind === "session" || principalHasScope(session, "project:write")),
    canManageProject:
      !readOnlyToken &&
      isManager &&
      (session.principal.kind === "session" || principalHasScope(session, "project:write")),
    canManageSettings:
      mutatingAllowed &&
      isManager &&
      (session.principal.kind === "session" || principalHasScope(session, "project:write")),
    canManageAutonomy:
      mutatingAllowed &&
      isManager &&
      (session.principal.kind === "session" || principalHasScope(session, "project:write")),
    // Feature decisions use TaskReview. PATs also pass the project route policy.
    canDecideAutonomyFeature:
      mutatingAllowed && isMember && !!project?.id &&
      principalHasScope(session, "project:read") &&
      principalHasScope(session, "project:write") &&
      principalHasScope(session, "task:review"),
    canArchiveProject:
      mutatingAllowed &&
      isManager &&
      (session.principal.kind === "session" || principalHasScope(session, "project:write")),
    canQueueTask:
      mutatingAllowed &&
      isMember &&
      (session.principal.kind === "session" || principalHasScope(session, "task:queue")),
    canWriteTask:
      mutatingAllowed &&
      isMember &&
      (session.principal.kind === "session" || principalHasScope(session, "task:write")),
    canDeleteTask: mutatingAllowed && isManager && principalHasScope(session, "task:write"),
    canUnblockTask: mutatingAllowed && isMember && principalHasScope(session, "task:review"),
    canReviewHuman:
      mutatingAllowed &&
      isMember &&
      humanSession &&
      (session.principal.kind === "session" || principalHasScope(session, "task:review")),
    canStopRun:
      mutatingAllowed &&
      isMember &&
      (session.principal.kind === "session" || principalHasScope(session, "run:cancel")),
    canProposeKnowledge:
      mutatingAllowed &&
      isMember &&
      (session.principal.kind === "session" || principalHasScope(session, "knowledge:propose")),
    canApproveKnowledge: mutatingAllowed && isManager && humanSession,
    canReadEnvironments:
      humanSession || (!!project?.id && session.principal.project_ids.includes(project.id) &&
        (principalHasScope(session, "environment:read") || principalHasScope(session, "project:read"))),
    canManageEnvironments:
      mutatingAllowed &&
      isManager &&
      (session.principal.kind === "session" || principalHasScope(session, "environment:manage")),
    canManagePushObservation:
      mutatingAllowed && humanSession && session.account.global_role === "owner",
    canDeployEnvironment:
      mutatingAllowed &&
      isMember &&
      (session.principal.kind === "session" || principalHasScope(session, "environment:deploy")),
    canApproveEnvironment:
      mutatingAllowed &&
      isManager &&
      humanSession &&
      (session.principal.kind === "session" || principalHasScope(session, "environment:approve")),
  };
}

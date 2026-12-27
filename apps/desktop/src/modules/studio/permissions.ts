import type { ProjectRole, StudioProjectView, StudioSessionView } from "./types";

/**
 * UI capability projection for Atrium Design, derived from the server session/principal and
 * project role. The server remains authoritative; these flags only hide or disable controls the
 * current principal cannot use. Design decisions/handoff are strictly human-only: agent/worker
 * tokens are denied all design reads, and a human PAT needs `design:decide` (non-read-only).
 * Reading the implementation task also requires `task:read`.
 */
export interface StudioPermissions {
  authenticated: boolean;
  humanPrincipal: boolean;
  readOnlyProject: boolean;
  designRead: boolean;
  canReadHandoff: boolean;
  canWriteDesign: boolean;
  canDecideDesign: boolean;
  canComment: boolean;
  canRebuild: boolean;
  canRunOnlyGeneration: boolean;
  decideDeniedReason:
    | "unauthenticated"
    | "agent_token"
    | "archived"
    | "read_only"
    | "missing_scope"
    | "role"
    | null;
  writeDeniedReason:
    | "unauthenticated"
    | "agent_token"
    | "archived"
    | "read_only"
    | "missing_scope"
    | "role"
    | null;
}

const EMPTY_PERMISSIONS: StudioPermissions = {
  authenticated: false,
  humanPrincipal: false,
  readOnlyProject: true,
  designRead: false,
  canReadHandoff: false,
  canWriteDesign: false,
  canDecideDesign: false,
  canComment: false,
  canRebuild: false,
  canRunOnlyGeneration: false,
  decideDeniedReason: "unauthenticated",
  writeDeniedReason: "unauthenticated",
};

export function principalHasScope(
  session: StudioSessionView | null | undefined,
  scope: string,
): boolean {
  if (!session) return false;
  if (session.principal.kind === "session") return true;
  if (session.principal.kind !== "pat") return false;
  const [resource] = scope.split(":");
  return session.principal.scopes.some((candidate) => {
    if (candidate === scope) return true;
    const [candidateResource, action] = candidate.split(":");
    return candidateResource === resource && action === "*";
  });
}

export function projectRoleFor(
  session: StudioSessionView | null | undefined,
  projectId: string | undefined,
): ProjectRole | undefined {
  if (!session || !projectId) return undefined;
  return session.available_projects.find((project) => project.id === projectId)?.role;
}

export function deriveStudioPermissions(
  session: StudioSessionView | null | undefined,
  project: Pick<StudioProjectView, "id" | "status"> | null | undefined,
): StudioPermissions {
  if (!session || session.account?.status !== "active") {
    return EMPTY_PERMISSIONS;
  }
  const principal = session.principal;
  if (principal.kind === "agent_token") {
    return {
      ...EMPTY_PERMISSIONS,
      authenticated: true,
      humanPrincipal: false,
      readOnlyProject: project?.status === "archived",
      decideDeniedReason: "agent_token",
      writeDeniedReason: "agent_token",
    };
  }
  const humanSession = principal.kind === "session";
  const humanPat = principal.kind === "pat";
  const humanPrincipal = humanSession || humanPat;
  if (!humanPrincipal) return EMPTY_PERMISSIONS;

  const globalAdmin =
    session.account.global_role === "owner" || session.account.global_role === "admin";
  const role = projectRoleFor(session, project?.id);
  const hasGrant = humanSession || (!!project && principal.project_ids.includes(project.id));
  const visible = hasGrant && (globalAdmin || role !== undefined);
  const isMemberPlus = globalAdmin || role === "manager" || role === "member";
  const isManagerPlus = globalAdmin || role === "manager";
  const isAnyRole = globalAdmin || role !== undefined;
  const archived = project?.status === "archived";
  const readOnlyToken = principal.read_only;

  const hasReadScope = humanSession || principalHasScope(session, "design:read");
  const hasWriteScope = humanSession || principalHasScope(session, "design:write");
  const hasDecideScope = humanSession || principalHasScope(session, "design:decide");

  const designRead = visible && hasReadScope;

  let writeDeniedReason: StudioPermissions["writeDeniedReason"] = null;
  if (!visible || !isMemberPlus) writeDeniedReason = "role";
  else if (archived) writeDeniedReason = "archived";
  else if (readOnlyToken) writeDeniedReason = "read_only";
  else if (!hasWriteScope) writeDeniedReason = "missing_scope";

  let decideDeniedReason: StudioPermissions["decideDeniedReason"] = null;
  if (!visible || !isMemberPlus) decideDeniedReason = "role";
  else if (archived) decideDeniedReason = "archived";
  else if (readOnlyToken) decideDeniedReason = "read_only";
  else if (!hasDecideScope) decideDeniedReason = "missing_scope";

  const canWriteDesign = designRead && writeDeniedReason === null;
  const canDecideDesign = designRead && decideDeniedReason === null;
  const canComment =
    designRead && isAnyRole && !archived && !readOnlyToken && hasWriteScope;
  // P4-07 manual rebuild additionally requires manager (or global admin) project role.
  const canRebuild =
    designRead &&
    isManagerPlus &&
    !archived &&
    !readOnlyToken &&
    hasWriteScope &&
    hasReadScope;

  return {
    authenticated: true,
    humanPrincipal: true,
    readOnlyProject: archived,
    designRead,
    canReadHandoff: designRead && principalHasScope(session, "task:read"),
    canWriteDesign,
    canDecideDesign,
    canComment,
    canRebuild,
    canRunOnlyGeneration: humanSession && isManagerPlus && canWriteDesign && project?.status === "active",
    decideDeniedReason: canDecideDesign ? null : decideDeniedReason,
    writeDeniedReason: canWriteDesign ? null : writeDeniedReason,
  };
}

import type { SessionView } from "./types";

/**
 * Client-side Ops capability hints derived from the session/principal. The server remains
 * authoritative on every request; these flags only decide whether the shell renders data and
 * whether mutation action slots are eligible.
 */
export interface OpsPermissions {
  authenticated: boolean;
  globalAdmin: boolean;
  isOwner: boolean;
  accountId?: string;
  canView: boolean;
  canMutate: boolean;
  patMode: boolean;
  readOnly: boolean;
  /** Account/invite admin routes require a session or a PAT with `ops:admin`. */
  canReadAdminRoutes: boolean;
  /** Mutating account/invite admin routes additionally reject read-only PATs. */
  canMutateAdminRoutes: boolean;
  /** PAT self-service endpoints (`/api/v1/tokens`) require `token:manage` or `ops:admin`. */
  canManageOwnPats: boolean;
  /** Agent-token admin routes require `token:manage` or `ops:admin` for PAT callers. */
  canManageAgentTokens: boolean;
  /** Update scheduling requires `ops:admin` (not `ops:action`) for PAT callers. */
  canManageUpdates: boolean;
  /** Worker project-allowlist extension requires an interactive owner/admin session. */
  canAllowWorkerProjects: boolean;
}

const NO_PERMISSIONS: OpsPermissions = {
  authenticated: false,
  globalAdmin: false,
  isOwner: false,
  canView: false,
  canMutate: false,
  patMode: false,
  readOnly: false,
  canReadAdminRoutes: false,
  canMutateAdminRoutes: false,
  canManageOwnPats: false,
  canManageAgentTokens: false,
  canManageUpdates: false,
  canAllowWorkerProjects: false,
};

export function hasScope(session: SessionView, required: string): boolean {
  if (session.principal.kind === "session") return true;
  if (session.principal.kind !== "pat") return false;
  const [resource] = required.split(":");
  return session.principal.scopes.some((scope) => {
    if (scope === required) return true;
    const [candidateResource, action] = scope.split(":");
    return candidateResource === resource && action === "*";
  });
}

export function deriveOpsPermissions(session: SessionView | null | undefined): OpsPermissions {
  if (!session || session.principal.kind === "agent_token") {
    return NO_PERMISSIONS;
  }
  const globalAdmin =
    session.account.global_role === "owner" || session.account.global_role === "admin";
  const isOwner = session.account.global_role === "owner";
  const patMode = session.principal.kind === "pat";
  const readOnly = session.principal.read_only;
  const sessionMode = session.principal.kind === "session";
  const scopeAllowed =
    !patMode || hasScope(session, "ops:read") || hasScope(session, "ops:admin");
  const canView = globalAdmin && scopeAllowed;
  const canMutate =
    canView &&
    !readOnly &&
    (sessionMode ||
      hasScope(session, "ops:admin") ||
      hasScope(session, "ops:action"));
  const adminScope = !patMode || hasScope(session, "ops:admin");
  const tokenManageScope =
    !patMode || hasScope(session, "token:manage") || hasScope(session, "ops:admin");
  const canReadAdminRoutes = canView && adminScope;
  const canMutateAdminRoutes = canReadAdminRoutes && !readOnly;
  const canManageOwnPats = canView && !readOnly && tokenManageScope;
  const canManageAgentTokens = canView && !readOnly && tokenManageScope;
  const canManageUpdates = canReadAdminRoutes && !readOnly;
  const canAllowWorkerProjects = canMutate && sessionMode;
  return {
    authenticated: true,
    globalAdmin,
    isOwner,
    accountId: session.account.id,
    canView,
    canMutate,
    patMode,
    readOnly,
    canReadAdminRoutes,
    canMutateAdminRoutes,
    canManageOwnPats,
    canManageAgentTokens,
    canManageUpdates,
    canAllowWorkerProjects,
  };
}

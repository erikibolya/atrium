import type { SessionView } from "./types";

/**
 * Client-side Ops capability hints derived from the session/principal. The server remains
 * authoritative on every request; these flags only decide whether the shell renders data and
 * whether mutation action slots are eligible.
 */
export interface OpsPermissions {
  authenticated: boolean;
  globalAdmin: boolean;
  canView: boolean;
  canMutate: boolean;
  patMode: boolean;
  readOnly: boolean;
}

const NO_PERMISSIONS: OpsPermissions = {
  authenticated: false,
  globalAdmin: false,
  canView: false,
  canMutate: false,
  patMode: false,
  readOnly: false,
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
  const patMode = session.principal.kind === "pat";
  const readOnly = session.principal.read_only;
  const scopeAllowed =
    !patMode || hasScope(session, "ops:read") || hasScope(session, "ops:admin");
  const canView = globalAdmin && scopeAllowed;
  const canMutate =
    canView &&
    !readOnly &&
    (session.principal.kind === "session" ||
      hasScope(session, "ops:admin") ||
      hasScope(session, "ops:action"));
  return {
    authenticated: true,
    globalAdmin,
    canView,
    canMutate,
    patMode,
    readOnly,
  };
}

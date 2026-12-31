import * as React from "react";
import { OpsPreferencesProvider, useOpsPreferences } from "../lib/theme";
import { OpsI18nProvider, useOpsI18n } from "../lib/i18n";
import type { OpsActionRenderer } from "../features/action-slot";
import { lazyView, ViewLoadError } from "./lazyView";
import { deriveOpsPermissions, type OpsPermissions } from "../lib/permissions";
import { isForbiddenError, isRevokedError } from "../lib/errors";
import type {
  OpsApi,
  OpsLocale,
  PreferencesCache,
  SessionView,
} from "../lib/types";
import type { OpsView } from "./view-types";
import { ForbiddenScreen, LoginScreen } from "./AuthGate";

const OpsShell = lazyView(() => import("./OpsShell").then(m => m.OpsShell), ViewLoadError);

export interface OpsAppProps {
  api: OpsApi;
  initialLocale?: OpsLocale;
  preferencesCache?: PreferencesCache;
  initialView?: OpsView;
  /** P7-03 seam: optional action controls injected into worker/run/token/session slots. */
  renderAction?: OpsActionRenderer | "builtin";
}

type AuthState =
  | { kind: "loading" }
  | { kind: "login"; reason?: "expired" | "network" }
  | { kind: "forbidden"; session?: SessionView; patMode: boolean }
  | { kind: "ready"; session: SessionView; permissions: OpsPermissions; patMode: boolean };

export function OpsApp({
  api,
  initialLocale = "en",
  preferencesCache,
  initialView,
  renderAction,
}: OpsAppProps) {
  const [auth, setAuth] = React.useState<AuthState>({ kind: "loading" });
  const [hubProject] = React.useState(() => {
    const id = new URLSearchParams(window.location.search).get("project_id");
    return id && /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(id) ? id.toLowerCase() : "";
  });
  const sessionRef = React.useRef<SessionView | undefined>(undefined);
  sessionRef.current = auth.kind === "ready" || auth.kind === "forbidden" ? auth.session : undefined;
  const patModeRef = React.useRef(false);

  const applySession = React.useCallback(
    (session: SessionView, mode: "session" | "pat", patToken?: string) => {
      const permissions = deriveOpsPermissions(session);
      if (mode === "pat") {
        patModeRef.current = true;
        api.setCredentials?.(patToken ? { bearerToken: patToken } : {});
      } else {
        patModeRef.current = false;
        api.setCredentials?.(session.csrf_token ? { csrfToken: session.csrf_token } : {});
      }
      if (!permissions.canView) {
        setAuth({ kind: "forbidden", session, patMode: mode === "pat" });
        return;
      }
      setAuth({ kind: "ready", session, permissions, patMode: mode === "pat" });
    },
    [api],
  );

  React.useEffect(() => {
    const controller = new AbortController();
    let active = true;
    api
      .getSession(controller.signal)
      .then((session) => {
        if (!active) return;
        applySession(session, session.principal.kind === "pat" ? "pat" : "session");
      })
      .catch((error: unknown) => {
        if (!active) return;
        if (error instanceof Error && error.name === "AbortError") return;
        api.setCredentials?.({});
        if (isRevokedError(error)) {
          setAuth({ kind: "login" });
        } else {
          setAuth({ kind: "login", reason: "network" });
        }
      });
    return () => {
      active = false;
      controller.abort();
    };
  }, [api, applySession]);

  const handleAuthError = React.useCallback((error: unknown): boolean => {
    if (isRevokedError(error)) {
      api.setCredentials?.({});
      setAuth({ kind: "login", reason: "expired" });
      return true;
    }
    if (isForbiddenError(error)) {
      const session = sessionRef.current;
      setAuth({ kind: "forbidden", session, patMode: patModeRef.current });
      return true;
    }
    return false;
  }, [api]);

  const signOut = React.useCallback(() => {
    const session = sessionRef.current;
    const patMode = patModeRef.current;
    if (!patMode && session?.principal.kind === "session") {
      void api.logout(session.csrf_token).catch(() => undefined);
    }
    api.setCredentials?.({});
    sessionRef.current = undefined;
    patModeRef.current = false;
    setAuth({ kind: "login" });
  }, [api]);

  const syncEnabled =
    auth.kind === "ready" &&
    auth.session.principal.kind === "session" &&
    auth.permissions.canView;
  const accountId =
    auth.kind === "ready" || auth.kind === "forbidden"
      ? auth.session?.account.id
      : undefined;

  return (
    <OpsPreferencesProvider
      api={api}
      syncEnabled={syncEnabled}
      {...(accountId ? { accountId } : {})}
      initialLocale={initialLocale}
      {...(preferencesCache ? { cache: preferencesCache } : {})}
    >
      <OpsLocaleBridge>
        {auth.kind === "loading" ? (
          <AuthLoading />
        ) : auth.kind === "login" ? (
          <LoginScreen
            api={api}
            {...(auth.reason ? { reason: auth.reason } : {})}
            onAuthenticated={applySession}
          />
        ) : auth.kind === "forbidden" ? (
          <ForbiddenScreen
            {...(auth.session ? { session: auth.session } : {})}
            patMode={auth.patMode}
            onSignOut={signOut}
          />
        ) : (
          <React.Suspense fallback={<AuthLoading />}>
            <OpsShell
              api={api}
              permissions={auth.permissions}
              patMode={auth.patMode}
              session={auth.session}
              initialView={initialView ?? (hubProject ? "queue" : "overview")}
              hubProject={hubProject}
              onAuthError={handleAuthError}
              onSignOut={signOut}
              {...(renderAction ? { renderAction } : {})}
            />
          </React.Suspense>
        )}
      </OpsLocaleBridge>
    </OpsPreferencesProvider>
  );
}

function OpsLocaleBridge({ children }: { children: React.ReactNode }) {
  const { preferences } = useOpsPreferences();
  return <OpsI18nProvider locale={preferences.locale}>{children}</OpsI18nProvider>;
}

function AuthLoading() {
  const { t } = useOpsI18n();
  return (
    <div
      role="status"
      data-testid="ops-auth-loading"
      className="flex min-h-screen items-center justify-center bg-window text-xs text-secondary"
    >
      {t("app.loading")}
    </div>
  );
}

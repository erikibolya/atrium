import * as React from "react";
import { KeyRound, LockKeyhole, ShieldCheck } from "lucide-react";
import { Button, Input } from "@atrium/ui";
import { localizedError } from "../lib/errors";
import { useOpsI18n } from "../lib/i18n";
import { deriveOpsPermissions } from "../lib/permissions";
import { OpsApiError } from "../lib/api";
import type { OpsApi, SessionView } from "../lib/types";

export function LoginScreen({
  api,
  reason,
  onAuthenticated,
}: {
  api: OpsApi;
  reason?: "expired" | "network";
  onAuthenticated: (session: SessionView, mode: "session" | "pat", patToken?: string) => void;
}) {
  const i18n = useOpsI18n();
  const { t } = i18n;
  const [email, setEmail] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [showPat, setShowPat] = React.useState(false);
  const [pat, setPat] = React.useState("");
  const [patBusy, setPatBusy] = React.useState(false);
  const [patError, setPatError] = React.useState<string | null>(null);

  const handleLogin = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const session = await api.login({ email: email.trim(), password });
      api.setCredentials?.(session.csrf_token ? { csrfToken: session.csrf_token } : {});
      onAuthenticated(session, "session");
    } catch (caught) {
      if (
        caught instanceof OpsApiError &&
        (caught.code === "invalid_credentials" || caught.status === 401)
      ) {
        setError(t("app.loginFailed"));
      } else {
        setError(localizedError(i18n, caught));
      }
    } finally {
      setBusy(false);
    }
  };

  const handlePat = async (event: React.FormEvent) => {
    event.preventDefault();
    const token = pat.trim();
    if (!token || patBusy) return;
    setPatBusy(true);
    setPatError(null);
    // PAT lives in memory only (never localStorage/sessionStorage). The browser transport wraps
    // this credential hook in a closure held by the tab.
    api.setCredentials?.({ bearerToken: token });
    try {
      const session = await api.getSession();
      const perms = deriveOpsPermissions(session);
      if (!perms.canView) {
        api.setCredentials?.({});
        setPatError(t("app.patInvalid"));
        return;
      }
      onAuthenticated(session, "pat", token);
      setPat("");
    } catch (caught) {
      api.setCredentials?.({});
      if (caught instanceof OpsApiError && (caught.status === 401 || caught.status === 403)) {
        setPatError(t("app.patInvalid"));
      } else {
        setPatError(localizedError(i18n, caught));
      }
    } finally {
      setPatBusy(false);
    }
  };

  return (
    <main
      data-testid="ops-login"
      className="flex min-h-screen items-center justify-center bg-window p-4 text-primary"
    >
      <div className="w-full max-w-md rounded-md border border-default bg-panel p-4 shadow-[var(--atrium-shadow-panel)]">
        <div className="mb-3 flex items-center gap-2">
          <ShieldCheck aria-hidden="true" className="size-5 text-brand" />
          <div>
            <h1 className="text-base font-semibold text-primary">{t("app.signInTitle")}</h1>
            <p className="m-0 text-xs text-secondary">{t("app.signInDescription")}</p>
          </div>
        </div>
        {reason === "expired" ? (
          <div
            role="status"
            className="mb-3 rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-xs text-warning"
          >
            {t("app.sessionExpired")}
          </div>
        ) : null}
        {reason === "network" ? (
          <div
            role="status"
            className="mb-3 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
          >
            {t("common.error.network")}
          </div>
        ) : null}
        <form onSubmit={(event) => void handleLogin(event)} className="flex flex-col gap-2" noValidate>
          <label className="flex flex-col gap-1 text-xs text-secondary">
            {t("app.email")}
            <Input
              aria-label={t("app.email")}
              type="email"
              autoComplete="username"
              value={email}
              onChange={(event) => setEmail(event.target.value)}
              required
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-secondary">
            {t("app.password")}
            <Input
              aria-label={t("app.password")}
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              required
            />
          </label>
          {error ? (
            <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
              {error}
            </div>
          ) : null}
          <Button type="submit" variant="primary" size="sm" disabled={busy}>
            <LockKeyhole aria-hidden="true" className="size-3.5" />
            {busy ? t("app.signingIn") : t("app.signIn")}
          </Button>
        </form>

        <div className="mt-4 border-t border-subtle pt-3">
          <button
            type="button"
            className="text-xs text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            aria-expanded={showPat}
            onClick={() => setShowPat((value) => !value)}
          >
            {t("app.patToggle")}
          </button>
          {showPat ? (
            <form onSubmit={(event) => void handlePat(event)} className="mt-2 flex flex-col gap-2">
              <label className="flex flex-col gap-1 text-xs text-secondary">
                {t("app.patLabel")}
                <Input
                  aria-label={t("app.patLabel")}
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  value={pat}
                  onChange={(event) => setPat(event.target.value)}
                />
              </label>
              <p className="m-0 text-[11px] text-muted">{t("app.patHint")}</p>
              {patError ? (
                <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
                  {patError}
                </div>
              ) : null}
              <Button type="submit" variant="secondary" size="xs" disabled={!pat.trim() || patBusy}>
                <KeyRound aria-hidden="true" className="size-3" />
                {t("app.patApply")}
              </Button>
            </form>
          ) : null}
        </div>
      </div>
    </main>
  );
}

export function ForbiddenScreen({
  session,
  patMode,
  onSignOut,
}: {
  session?: SessionView;
  patMode: boolean;
  onSignOut: () => void;
}) {
  const { t } = useOpsI18n();
  return (
    <main
      data-testid="ops-forbidden"
      className="flex min-h-screen items-center justify-center bg-window p-4 text-primary"
    >
      <div
        role="alert"
        className="w-full max-w-md rounded-md border border-danger-border bg-panel p-4"
      >
        <div className="mb-2 flex items-center gap-2">
          <LockKeyhole aria-hidden="true" className="size-4 text-danger" />
          <h1 className="text-sm font-semibold text-primary">{t("app.forbiddenTitle")}</h1>
        </div>
        <p className="mt-1 text-xs text-secondary">{t("app.forbiddenBody")}</p>
        {session ? (
          <p className="mt-2 text-xs text-muted">
            {t("app.signedInAs", { email: session.account.email })} ·{" "}
            {t(`access.role.${session.account.global_role}`)}
          </p>
        ) : null}
        {patMode ? <p className="mt-1 text-xs text-danger">{t("app.patInvalid")}</p> : null}
        <Button variant="secondary" size="sm" className="mt-3" onClick={onSignOut}>
          {patMode ? t("app.patClear") : t("app.signOut")}
        </Button>
      </div>
    </main>
  );
}

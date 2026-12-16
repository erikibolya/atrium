import * as React from "react";
import { KeyRound, Loader2, PlugZap, Server, ShieldCheck } from "lucide-react";
import { Button, Input, Select, cn } from "@atrium/ui";

import { useI18n } from "../i18n";
import { authErrorKey, normalizeServerUrl, validatePatInput } from "./validation";
import { useAuth } from "./AuthContext";
import type { Profile } from "../runtime/types";

type LoginMethod = "pat" | "password";

const NEW_PROFILE = "__new__";

function errorText(
  t: (key: string, params?: Record<string, string | number>) => string,
  code: string | null | undefined,
): string {
  if (!code) return "";
  const key = `auth.login.error.${authErrorKey(code)}`;
  const translated = t(key);
  return translated === key ? t("auth.login.error.generic") : translated;
}

export function LoginScreen() {
  const { t } = useI18n();
  const auth = useAuth();
  const initialSelection = auth.activeProfileId ?? auth.profiles[0]?.id ?? NEW_PROFILE;
  const [selectedProfileId, setSelectedProfileId] = React.useState<string>(initialSelection);
  const [profileName, setProfileName] = React.useState("");
  const [serverUrl, setServerUrl] = React.useState("");
  const [method, setMethod] = React.useState<LoginMethod>("pat");
  const [token, setToken] = React.useState("");
  const [email, setEmail] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [submitting, setSubmitting] = React.useState(false);
  const [testing, setTesting] = React.useState(false);
  const [testResult, setTestResult] = React.useState<"ok" | "failed" | null>(null);
  const [fieldError, setFieldError] = React.useState<string | null>(null);
  const [errorCode, setErrorCode] = React.useState<string | null>(null);
  const [selectionTouched, setSelectionTouched] = React.useState(false);

  React.useEffect(() => {
    if (!selectionTouched && selectedProfileId === NEW_PROFILE && auth.profiles.length > 0) {
      setSelectedProfileId(auth.activeProfileId ?? auth.profiles[0]!.id);
      return;
    }
    if (selectedProfileId !== NEW_PROFILE && !auth.profiles.some((p) => p.id === selectedProfileId)) {
      setSelectedProfileId(auth.activeProfileId ?? auth.profiles[0]?.id ?? NEW_PROFILE);
    }
  }, [auth.activeProfileId, auth.profiles, selectedProfileId, selectionTouched]);

  // Derive the displayed selection synchronously so the first paint after the profile list
  // arrives never flashes the "new profile" option before the sync effect runs.
  const effectiveSelectedProfileId =
    !selectionTouched && selectedProfileId === NEW_PROFILE && auth.profiles.length > 0
      ? (auth.activeProfileId ?? auth.profiles[0]!.id)
      : selectedProfileId;
  const selectedProfile: Profile | undefined =
    effectiveSelectedProfileId === NEW_PROFILE
      ? undefined
      : auth.profiles.find((profile) => profile.id === effectiveSelectedProfileId);

  if (auth.phase === "loading") {
    return (
      <div
        role="status"
        className="flex h-screen w-screen items-center justify-center gap-2 bg-window text-sm text-secondary"
      >
        <Loader2 className="size-4 animate-spin text-brand" aria-hidden="true" />
        {t("app.loading")}
      </div>
    );
  }

  if (auth.phase === "offline" || auth.phase === "keyring_unavailable") {
    const title =
      auth.phase === "offline" ? t("auth.login.offlineTitle") : t("auth.login.title");
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-canvas p-6 text-primary">
        <div
          role="alert"
          data-slot="auth-offline"
          className="w-full max-w-md rounded-lg border border-warning-border bg-panel p-5 shadow-[var(--atrium-shadow-panel)]"
        >
          <div className="flex items-start gap-3">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-md border border-warning-border bg-warning-bg text-warning">
              <Server className="size-4" aria-hidden="true" />
            </span>
            <div className="min-w-0">
              <h1 className="text-base font-semibold text-primary">{title}</h1>
              <p className="mt-1 text-xs leading-relaxed text-secondary">
                {auth.phase === "offline"
                  ? t("auth.login.offlineBody", {
                      profile: auth.profile?.name ?? t("shell.project.none"),
                    })
                  : errorText(t, auth.errorCode ?? "keyring_unavailable")}
              </p>
              {auth.errorCode ? (
                <p className="mt-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1 font-mono text-[10px] text-muted">
                  {auth.errorCode}
                </p>
              ) : null}
            </div>
          </div>
          <div className="mt-4 flex items-center gap-2">
            <Button variant="primary" size="sm" onClick={() => void auth.refresh()}>
              {t("auth.login.retry")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void auth.logout(false)}
            >
              {t("auth.login.signOut")}
            </Button>
          </div>
        </div>
      </div>
    );
  }

  const showNewProfileForm = !selectedProfile;
  const activeNotice = auth.notice;

  const validateNewProfile = (): string | null => {
    if (!profileName.trim()) return "invalid_profile";
    const urlResult = normalizeServerUrl(serverUrl);
    if (!urlResult.ok) return urlResult.code ?? "invalid_url";
    return null;
  };

  const handleTestConnection = async () => {
    setTestResult(null);
    setFieldError(null);
    const url = showNewProfileForm ? serverUrl : (selectedProfile?.server_url ?? "");
    const result = normalizeServerUrl(url);
    if (!result.ok) {
      setFieldError(result.code ?? "invalid_url");
      return;
    }
    setTesting(true);
    try {
      await auth.testServer(result.value!);
      setTestResult("ok");
    } catch {
      setTestResult("failed");
    } finally {
      setTesting(false);
    }
  };

  const handleSubmit = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setFieldError(null);
    setErrorCode(null);
    const tokenCopy = token;
    const passwordCopy = password;
    // Never keep a secret in the controlled input after a submit attempt; errors reference
    // typed codes only and never echo the token/password.
    setToken("");
    setPassword("");
    let profileId = selectedProfile?.id;
    if (showNewProfileForm) {
      const invalid = validateNewProfile();
      if (invalid) {
        setFieldError(invalid);
        return;
      }
    }
    if (!showNewProfileForm && !profileId) return;
    let patValue = tokenCopy;
    if (method === "pat") {
      const validated = validatePatInput(tokenCopy);
      if (!validated.ok) {
        setFieldError(validated.code ?? "invalid_token_format");
        return;
      }
      patValue = validated.value ?? tokenCopy;
    } else if (!email.trim() || !passwordCopy) {
      setFieldError("invalid_credentials");
      return;
    }
    setSubmitting(true);
    try {
      if (showNewProfileForm) {
        const urlResult = normalizeServerUrl(serverUrl);
        const view = await auth.saveProfile({
          name: profileName.trim(),
          server_url: urlResult.value!,
        });
        const known = new Set(auth.profiles.map((profile) => profile.id));
        const created =
          view.profiles.find((profile) => !known.has(profile.id)) ??
          view.profiles[view.profiles.length - 1];
        if (!created) {
          setErrorCode("invalid_server_response");
          return;
        }
        profileId = created.id;
        await auth.setActiveProfile(created.id);
      }
      if (!profileId) {
        setErrorCode("invalid_profile");
        return;
      }
      if (method === "pat") {
        await auth.loginPat(profileId, patValue);
      } else {
        await auth.loginPassword(profileId, email.trim(), passwordCopy);
      }
    } catch (error) {
      const typed = error as { code?: string };
      setErrorCode(typed.code ?? "generic");
    } finally {
      setSubmitting(false);
    }
  };

  const handleProfileChange = (value: string) => {
    setSelectionTouched(true);
    setSelectedProfileId(value);
    setFieldError(null);
    setErrorCode(null);
    setTestResult(null);
  };

  return (
    <div className="flex h-screen w-screen items-center justify-center overflow-auto bg-canvas p-6 text-primary">
      <main
        data-slot="login-screen"
        className="w-full max-w-md overflow-hidden rounded-lg border border-subtle bg-panel shadow-[var(--atrium-shadow-panel)]"
      >
        <header className="flex items-start gap-3 border-b border-subtle bg-panel-raised p-4">
          <span className="flex size-10 shrink-0 items-center justify-center rounded-md bg-brand text-on-brand">
            <ShieldCheck className="size-5" aria-hidden="true" />
          </span>
          <div className="min-w-0">
            <h1 className="text-base font-semibold text-primary">{t("auth.login.title")}</h1>
            <p className="mt-1 text-xs leading-relaxed text-secondary">
              {t("auth.login.subtitle")}
            </p>
          </div>
        </header>

        <form className="space-y-4 p-4" onSubmit={handleSubmit} noValidate>
          {activeNotice ? (
            <p
              role="status"
              className={cn(
                "rounded-sm border px-2.5 py-2 text-xs",
                activeNotice === "revoked"
                  ? "border-warning-border bg-warning-bg text-warning"
                  : "border-subtle bg-panel-raised text-secondary",
              )}
            >
              {activeNotice === "revoked"
                ? t("auth.login.revokedNotice")
                : t("auth.login.signedOutNotice")}
            </p>
          ) : null}

          <div className="space-y-1.5">
            <label htmlFor="login-profile" className="block text-xs font-medium text-secondary">
              {t("auth.login.profile")}
            </label>
            <Select
              id="login-profile"
              value={effectiveSelectedProfileId}
              onChange={(event) => handleProfileChange(event.target.value)}
              className="w-full"
            >
              {auth.profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name} — {profile.server_url}
                </option>
              ))}
              <option value={NEW_PROFILE}>{t("auth.login.profileNew")}</option>
            </Select>
            {selectedProfile ? (
              <p className="font-mono text-[10px] text-muted">{selectedProfile.server_url}</p>
            ) : null}
          </div>

          {showNewProfileForm ? (
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-1.5">
                <label htmlFor="login-profile-name" className="block text-xs font-medium text-secondary">
                  {t("auth.login.profileName")}
                </label>
                <Input
                  id="login-profile-name"
                  value={profileName}
                  onChange={(event) => setProfileName(event.target.value)}
                  placeholder={t("auth.login.profileNamePlaceholder")}
                  autoComplete="off"
                />
              </div>
              <div className="space-y-1.5">
                <label htmlFor="login-server-url" className="block text-xs font-medium text-secondary">
                  {t("auth.login.serverUrl")}
                </label>
                <Input
                  id="login-server-url"
                  value={serverUrl}
                  onChange={(event) => setServerUrl(event.target.value)}
                  placeholder={t("auth.login.serverUrlPlaceholder")}
                  autoComplete="off"
                  inputMode="url"
                />
              </div>
              <p className="text-[10px] text-muted sm:col-span-2">
                {t("auth.login.serverUrlHint")}
              </p>
            </div>
          ) : null}

          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => void handleTestConnection()}
              disabled={testing}
            >
              <PlugZap className="size-3.5" aria-hidden="true" />
              {testing ? t("auth.login.testing") : t("auth.login.testConnection")}
            </Button>
            {testResult ? (
              <span
                role="status"
                className={cn(
                  "text-xs",
                  testResult === "ok" ? "text-success" : "text-danger",
                )}
              >
                {testResult === "ok" ? t("auth.login.testOk") : t("auth.login.testFailed")}
              </span>
            ) : null}
          </div>

          <div
            role="tablist"
            aria-label={t("auth.login.methodLabel")}
            className="grid grid-cols-2 gap-1 rounded-sm border border-subtle bg-panel-raised p-1"
          >
            {(
              [
                ["pat", t("auth.login.methodPat")],
                ["password", t("auth.login.methodPassword")],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={method === value}
                onClick={() => {
                  setMethod(value);
                  setErrorCode(null);
                  setFieldError(null);
                }}
                className={cn(
                  "h-7 rounded-sm px-2 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                  method === value
                    ? "bg-selected text-primary"
                    : "text-secondary hover:bg-hover hover:text-primary",
                )}
              >
                {label}
              </button>
            ))}
          </div>

          {method === "pat" ? (
            <div className="space-y-1.5">
              <label htmlFor="login-pat" className="block text-xs font-medium text-secondary">
                {t("auth.login.patLabel")}
              </label>
              <Input
                id="login-pat"
                type="password"
                value={token}
                onChange={(event) => setToken(event.target.value)}
                placeholder={t("auth.login.patPlaceholder")}
                autoComplete="off"
                spellCheck={false}
                className="font-mono"
              />
              <p className="text-[10px] leading-relaxed text-muted">{t("auth.login.patHint")}</p>
            </div>
          ) : (
            <div className="grid gap-3">
              <div className="space-y-1.5">
                <label htmlFor="login-email" className="block text-xs font-medium text-secondary">
                  {t("auth.login.emailLabel")}
                </label>
                <Input
                  id="login-email"
                  type="email"
                  value={email}
                  onChange={(event) => setEmail(event.target.value)}
                  placeholder={t("auth.login.emailPlaceholder")}
                  autoComplete="username"
                />
              </div>
              <div className="space-y-1.5">
                <label htmlFor="login-password" className="block text-xs font-medium text-secondary">
                  {t("auth.login.passwordLabel")}
                </label>
                <Input
                  id="login-password"
                  type="password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  placeholder={t("auth.login.passwordPlaceholder")}
                  autoComplete="current-password"
                />
                <p className="text-[10px] leading-relaxed text-muted">
                  {t("auth.login.passwordHint")}
                </p>
              </div>
            </div>
          )}

          {fieldError || errorCode ? (
            <p
              role="alert"
              className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger"
            >
              {fieldError
                ? errorText(t, fieldError)
                : errorText(t, errorCode)}
            </p>
          ) : null}

          <Button
            type="submit"
            variant="primary"
            size="md"
            className="w-full"
            disabled={submitting}
          >
            {submitting ? (
              <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <KeyRound className="size-3.5" aria-hidden="true" />
            )}
            {submitting
              ? t("auth.login.submitting")
              : method === "pat"
                ? t("auth.login.submitPat")
                : t("auth.login.submitPassword")}
          </Button>

          <p className="flex items-start gap-1.5 border-t border-subtle pt-3 text-[10px] leading-relaxed text-muted">
            <ShieldCheck className="mt-0.5 size-3 shrink-0 text-brand" aria-hidden="true" />
            <span>{t("auth.login.keyringNote", { kind: auth.keyring })}</span>
          </p>
        </form>
      </main>
    </div>
  );
}

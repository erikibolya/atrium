import * as React from "react";
import {
  ArrowLeft,
  KeyRound,
  Loader2,
  Mail,
  PlugZap,
  Server,
  ShieldCheck,
  UserPlus,
} from "lucide-react";
import { Button, Input, Select, cn } from "@atrium/ui";

import { useI18n } from "../i18n";
import {
  authErrorKey,
  normalizeServerUrl,
  parseRecoveryLink,
  validateNewPassword,
  validatePatInput,
  validateRecoveryEmail,
  validateRecoveryToken,
  type RecoveryLinkRequest,
} from "./validation";
import { useAuth } from "./AuthContext";
import type { Profile } from "../runtime/types";

type LoginMethod = "pat" | "password";
type AuthView = "login" | "forgot" | "reset" | "invite";

const NEW_PROFILE = "__new__";

interface NoticeMessage {
  key: string;
  params?: Record<string, string | number>;
}

function errorText(
  t: (key: string, params?: Record<string, string | number>) => string,
  code: string | null | undefined,
): string {
  if (!code) return "";
  const key = `auth.login.error.${authErrorKey(code)}`;
  const translated = t(key);
  return translated === key ? t("auth.login.error.generic") : translated;
}

function recoveryErrorText(
  t: (key: string, params?: Record<string, string | number>) => string,
  code: string | null | undefined,
): string {
  if (!code) return "";
  const key = `auth.recovery.error.${authErrorKey(code)}`;
  const translated = t(key);
  return translated === key ? errorText(t, code) : translated;
}

function validateDisplayName(raw: string): string | null {
  const trimmed = raw.trim();
  if (
    trimmed.length === 0 ||
    Array.from(trimmed).length > 120 ||
    /[\u0000-\u001f\u007f]/.test(trimmed)
  ) {
    return "invalid_display_name";
  }
  return null;
}

export function LoginScreen() {
  const { t } = useI18n();
  const auth = useAuth();
  const initialRecovery = React.useRef<RecoveryLinkRequest>(
    parseRecoveryLink(typeof window !== "undefined" ? window.location : null),
  );
  const initialSelection = auth.activeProfileId ?? auth.profiles[0]?.id ?? NEW_PROFILE;
  const [selectedProfileId, setSelectedProfileId] = React.useState<string>(initialSelection);
  const [view, setView] = React.useState<AuthView>(initialRecovery.current.mode);
  const [profileName, setProfileName] = React.useState("");
  const [serverUrl, setServerUrl] = React.useState("");
  const [method, setMethod] = React.useState<LoginMethod>("pat");
  const [token, setToken] = React.useState("");
  const [email, setEmail] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [recoveryToken, setRecoveryToken] = React.useState(initialRecovery.current.token);
  const [displayName, setDisplayName] = React.useState("");
  const [newPassword, setNewPassword] = React.useState("");
  const [confirmPassword, setConfirmPassword] = React.useState("");
  const [successNotice, setSuccessNotice] = React.useState<NoticeMessage | null>(null);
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

  const switchView = (next: AuthView) => {
    setView(next);
    setFieldError(null);
    setErrorCode(null);
    setToken("");
    setPassword("");
    setNewPassword("");
    setConfirmPassword("");
    if (next === "login" || next === "forgot") setRecoveryToken("");
  };

  /** Saves the new-profile form when needed and returns the profile id for a recovery call. */
  const ensureProfileForRecovery = async (): Promise<string | null> => {
    let profileId = selectedProfile?.id;
    if (showNewProfileForm) {
      const invalid = validateNewProfile();
      if (invalid) {
        setFieldError(invalid);
        return null;
      }
      const urlResult = normalizeServerUrl(serverUrl);
      const saved = await auth.saveProfile({
        name: profileName.trim(),
        server_url: urlResult.value!,
      });
      const known = new Set(auth.profiles.map((profile) => profile.id));
      const created =
        saved.profiles.find((profile) => !known.has(profile.id)) ??
        saved.profiles[saved.profiles.length - 1];
      if (!created) {
        setErrorCode("invalid_server_response");
        return null;
      }
      profileId = created.id;
      await auth.setActiveProfile(created.id);
    }
    if (!profileId) {
      setErrorCode("profile_required");
      return null;
    }
    return profileId;
  };

  const submitLogin = async () => {
    setFieldError(null);
    setErrorCode(null);
    setSuccessNotice(null);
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
        const saved = await auth.saveProfile({
          name: profileName.trim(),
          server_url: urlResult.value!,
        });
        const known = new Set(auth.profiles.map((profile) => profile.id));
        const created =
          saved.profiles.find((profile) => !known.has(profile.id)) ??
          saved.profiles[saved.profiles.length - 1];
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

  const submitForgot = async () => {
    setFieldError(null);
    setErrorCode(null);
    setSuccessNotice(null);
    const validated = validateRecoveryEmail(email);
    if (!validated.ok) {
      setFieldError(validated.code ?? "invalid_email");
      return;
    }
    setSubmitting(true);
    try {
      const profileId = await ensureProfileForRecovery();
      if (!profileId) return;
      await auth.requestPasswordReset(profileId, validated.value!);
      setSuccessNotice({ key: "auth.recovery.forgotSuccess" });
    } catch (error) {
      const typed = error as { code?: string };
      setErrorCode(typed.code ?? "generic");
    } finally {
      setSubmitting(false);
    }
  };

  const submitReset = async () => {
    setFieldError(null);
    setErrorCode(null);
    setSuccessNotice(null);
    const tokenCopy = recoveryToken;
    const newPasswordCopy = newPassword;
    const confirmCopy = confirmPassword;
    // Never keep one-time tokens or passwords in controlled inputs after submit.
    setRecoveryToken("");
    setNewPassword("");
    setConfirmPassword("");
    const tokenResult = validateRecoveryToken(tokenCopy);
    if (!tokenResult.ok) {
      setFieldError(tokenResult.code ?? "invalid_token_input");
      return;
    }
    const passwordResult = validateNewPassword(newPasswordCopy);
    if (!passwordResult.ok) {
      setFieldError(passwordResult.code ?? "invalid_password");
      return;
    }
    if (newPasswordCopy !== confirmCopy) {
      setFieldError("password_mismatch");
      return;
    }
    setSubmitting(true);
    try {
      const profileId = await ensureProfileForRecovery();
      if (!profileId) return;
      await auth.resetPassword(profileId, tokenResult.value!, newPasswordCopy);
      setFieldError(null);
      setErrorCode(null);
      setMethod("password");
      setView("login");
      setSuccessNotice({ key: "auth.recovery.resetSuccess" });
    } catch (error) {
      const typed = error as { code?: string };
      setErrorCode(typed.code ?? "generic");
    } finally {
      setSubmitting(false);
    }
  };

  const submitInvite = async () => {
    setFieldError(null);
    setErrorCode(null);
    setSuccessNotice(null);
    const tokenCopy = recoveryToken;
    const nameCopy = displayName.trim();
    const passwordCopy = newPassword;
    const confirmCopy = confirmPassword;
    // Never keep one-time tokens or passwords in controlled inputs after submit.
    setRecoveryToken("");
    setNewPassword("");
    setConfirmPassword("");
    const tokenResult = validateRecoveryToken(tokenCopy);
    if (!tokenResult.ok) {
      setFieldError(tokenResult.code ?? "invalid_token_input");
      return;
    }
    const nameError = validateDisplayName(nameCopy);
    if (nameError) {
      setFieldError(nameError);
      return;
    }
    const passwordResult = validateNewPassword(passwordCopy);
    if (!passwordResult.ok) {
      setFieldError(passwordResult.code ?? "invalid_password");
      return;
    }
    if (passwordCopy !== confirmCopy) {
      setFieldError("password_mismatch");
      return;
    }
    setSubmitting(true);
    try {
      const profileId = await ensureProfileForRecovery();
      if (!profileId) return;
      const account = await auth.acceptInvite(profileId, tokenResult.value!, nameCopy, passwordCopy);
      setDisplayName("");
      setEmail(account.email);
      setMethod("password");
      setFieldError(null);
      setErrorCode(null);
      setView("login");
      setSuccessNotice({
        key: "auth.recovery.inviteSuccess",
        params: { email: account.email },
      });
    } catch (error) {
      const typed = error as { code?: string };
      setErrorCode(typed.code ?? "generic");
    } finally {
      setSubmitting(false);
    }
  };

  const handleSubmit = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (view === "login") {
      await submitLogin();
    } else if (view === "forgot") {
      await submitForgot();
    } else if (view === "reset") {
      await submitReset();
    } else {
      await submitInvite();
    }
  };

  const handleProfileChange = (value: string) => {
    setSelectionTouched(true);
    setSelectedProfileId(value);
    setFieldError(null);
    setErrorCode(null);
    setTestResult(null);
  };

  const headerTitle =
    view === "login"
      ? t("auth.login.title")
      : view === "forgot"
        ? t("auth.recovery.forgotTitle")
        : view === "reset"
          ? t("auth.recovery.resetTitle")
          : t("auth.recovery.inviteTitle");
  const headerSubtitle =
    view === "login"
      ? t("auth.login.subtitle")
      : view === "forgot"
        ? t("auth.recovery.forgotSubtitle")
        : view === "reset"
          ? t("auth.recovery.resetSubtitle")
          : t("auth.recovery.inviteSubtitle");
  const errorSummary =
    fieldError || errorCode ? (
      <p
        role="alert"
        className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger"
      >
        {view === "login"
          ? errorText(t, fieldError ?? errorCode)
          : recoveryErrorText(t, fieldError ?? errorCode)}
      </p>
    ) : null;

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
            <h1 className="text-base font-semibold text-primary">{headerTitle}</h1>
            <p className="mt-1 text-xs leading-relaxed text-secondary">{headerSubtitle}</p>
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
          {successNotice ? (
            <p
              role="status"
              data-slot="auth-success"
              className="rounded-sm border border-success-border bg-success-bg px-2.5 py-2 text-xs text-success"
            >
              {t(successNotice.key, successNotice.params)}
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

          {view === "login" ? (
            <>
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
                  <p className="text-[10px] leading-relaxed text-muted">
                    {t("auth.login.patHint")}
                  </p>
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

              {errorSummary}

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

              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-subtle pt-3">
                <button
                  type="button"
                  onClick={() => switchView("forgot")}
                  className="rounded-sm text-[11px] font-medium text-brand hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  {t("auth.login.forgot")}
                </button>
                <button
                  type="button"
                  onClick={() => switchView("reset")}
                  className="rounded-sm text-[11px] font-medium text-brand hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  {t("auth.recovery.haveToken")}
                </button>
                <button
                  type="button"
                  onClick={() => switchView("invite")}
                  className="rounded-sm text-[11px] font-medium text-brand hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  {t("auth.login.acceptInvite")}
                </button>
              </div>
            </>
          ) : view === "forgot" ? (
            <>
              <div className="space-y-1.5">
                <label htmlFor="recovery-email" className="block text-xs font-medium text-secondary">
                  {t("auth.login.emailLabel")}
                </label>
                <Input
                  id="recovery-email"
                  type="email"
                  value={email}
                  onChange={(event) => setEmail(event.target.value)}
                  placeholder={t("auth.login.emailPlaceholder")}
                  autoComplete="username"
                />
              </div>
              {errorSummary}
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
                  <Mail className="size-3.5" aria-hidden="true" />
                )}
                {submitting
                  ? t("auth.recovery.forgotSubmitting")
                  : t("auth.recovery.forgotSubmit")}
              </Button>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                className="w-full"
                disabled={submitting}
                onClick={() => switchView("reset")}
              >
                {t("auth.recovery.haveToken")}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="w-full"
                disabled={submitting}
                onClick={() => switchView("login")}
              >
                <ArrowLeft className="size-3.5" aria-hidden="true" />
                {t("auth.recovery.back")}
              </Button>
            </>
          ) : view === "reset" ? (
            <>
              <div className="space-y-1.5">
                <label htmlFor="recovery-token" className="block text-xs font-medium text-secondary">
                  {t("auth.recovery.tokenLabel")}
                </label>
                <Input
                  id="recovery-token"
                  type="password"
                  value={recoveryToken}
                  onChange={(event) => setRecoveryToken(event.target.value)}
                  placeholder={t("auth.recovery.tokenPlaceholder")}
                  autoComplete="off"
                  spellCheck={false}
                  className="font-mono"
                />
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1.5">
                  <label htmlFor="recovery-new-password" className="block text-xs font-medium text-secondary">
                    {t("auth.recovery.newPassword")}
                  </label>
                  <Input
                    id="recovery-new-password"
                    type="password"
                    value={newPassword}
                    onChange={(event) => setNewPassword(event.target.value)}
                    autoComplete="new-password"
                  />
                </div>
                <div className="space-y-1.5">
                  <label htmlFor="recovery-confirm-password" className="block text-xs font-medium text-secondary">
                    {t("auth.recovery.confirmPassword")}
                  </label>
                  <Input
                    id="recovery-confirm-password"
                    type="password"
                    value={confirmPassword}
                    onChange={(event) => setConfirmPassword(event.target.value)}
                    autoComplete="new-password"
                  />
                </div>
              </div>
              <p className="text-[10px] leading-relaxed text-muted">
                {t("auth.recovery.passwordHint")}
              </p>
              {errorSummary}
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
                  ? t("auth.recovery.resetSubmitting")
                  : t("auth.recovery.resetSubmit")}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="w-full"
                disabled={submitting}
                onClick={() => switchView("login")}
              >
                <ArrowLeft className="size-3.5" aria-hidden="true" />
                {t("auth.recovery.back")}
              </Button>
            </>
          ) : (
            <>
              <div className="space-y-1.5">
                <label htmlFor="recovery-token" className="block text-xs font-medium text-secondary">
                  {t("auth.recovery.inviteTokenLabel")}
                </label>
                <Input
                  id="recovery-token"
                  type="password"
                  value={recoveryToken}
                  onChange={(event) => setRecoveryToken(event.target.value)}
                  placeholder={t("auth.recovery.tokenPlaceholder")}
                  autoComplete="off"
                  spellCheck={false}
                  className="font-mono"
                />
              </div>
              <div className="space-y-1.5">
                <label htmlFor="recovery-display-name" className="block text-xs font-medium text-secondary">
                  {t("auth.recovery.displayNameLabel")}
                </label>
                <Input
                  id="recovery-display-name"
                  value={displayName}
                  onChange={(event) => setDisplayName(event.target.value)}
                  placeholder={t("auth.recovery.displayNamePlaceholder")}
                  autoComplete="name"
                />
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1.5">
                  <label htmlFor="recovery-new-password" className="block text-xs font-medium text-secondary">
                    {t("auth.recovery.newPassword")}
                  </label>
                  <Input
                    id="recovery-new-password"
                    type="password"
                    value={newPassword}
                    onChange={(event) => setNewPassword(event.target.value)}
                    autoComplete="new-password"
                  />
                </div>
                <div className="space-y-1.5">
                  <label htmlFor="recovery-confirm-password" className="block text-xs font-medium text-secondary">
                    {t("auth.recovery.confirmPassword")}
                  </label>
                  <Input
                    id="recovery-confirm-password"
                    type="password"
                    value={confirmPassword}
                    onChange={(event) => setConfirmPassword(event.target.value)}
                    autoComplete="new-password"
                  />
                </div>
              </div>
              <p className="text-[10px] leading-relaxed text-muted">
                {t("auth.recovery.passwordHint")}
              </p>
              {errorSummary}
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
                  <UserPlus className="size-3.5" aria-hidden="true" />
                )}
                {submitting
                  ? t("auth.recovery.inviteSubmitting")
                  : t("auth.recovery.inviteSubmit")}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="w-full"
                disabled={submitting}
                onClick={() => switchView("login")}
              >
                <ArrowLeft className="size-3.5" aria-hidden="true" />
                {t("auth.recovery.back")}
              </Button>
            </>
          )}

          <p className="flex items-start gap-1.5 border-t border-subtle pt-3 text-[10px] leading-relaxed text-muted">
            <ShieldCheck className="mt-0.5 size-3 shrink-0 text-brand" aria-hidden="true" />
            <span>{t("auth.login.keyringNote", { kind: auth.keyring })}</span>
          </p>
        </form>
      </main>
    </div>
  );
}

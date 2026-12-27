import * as React from "react";
import { KeyRound, LogOut, Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  ThemePicker,
  useToast,
} from "@atrium/ui";

import { useAuth } from "../../lib/auth/AuthContext";
import { authErrorKey, normalizeServerUrl } from "../../lib/auth/validation";
import { useI18n } from "../../lib/i18n";
import type { ModelDefaultsApi } from "../../lib/models/model-defaults";
import { useSettings } from "../../lib/settings/SettingsContext";
import type { NotificationPreferences } from "../../lib/runtime/types";
import { DEFAULT_NOTIFICATION_PREFERENCES } from "../../lib/runtime/types";
import { AiModelsSettings } from "./ai-models-settings";
import { useDesktopUpdates } from "./desktop-updates";
import { version as desktopVersion } from "../../../package.json";

export interface SettingsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAccountChange: (apply: () => void) => void;
  permissionState?: string;
  modelDefaultsApi: ModelDefaultsApi;
}

function FieldRow({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <span className="block text-xs font-medium text-secondary">{label}</span>
      {children}
      {hint ? <p className="text-[10px] leading-relaxed text-muted">{hint}</p> : null}
    </div>
  );
}

function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2 rounded-sm border border-subtle bg-panel-raised px-2.5 py-2 text-xs">
      <input
        type="checkbox"
        aria-label={label}
        className="mt-0.5 size-3.5 accent-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span className="min-w-0">
        <span className="block font-medium text-primary">{label}</span>
        {hint ? <span className="mt-0.5 block text-[10px] leading-relaxed text-muted">{hint}</span> : null}
      </span>
    </label>
  );
}

export function SettingsDialog({
  open,
  onOpenChange,
  onAccountChange,
  permissionState = "unavailable",
  modelDefaultsApi,
}: SettingsDialogProps) {
  const { t } = useI18n();
  const { settings, update } = useSettings();
  const { check } = useDesktopUpdates();
  const auth = useAuth();
  const { toast } = useToast();
  const [tab, setTab] = React.useState("general");
  const [profileName, setProfileName] = React.useState("");
  const [profileUrl, setProfileUrl] = React.useState("");
  const [profileError, setProfileError] = React.useState<string | null>(null);
  const [removeTarget, setRemoveTarget] = React.useState<{ id: string; name: string } | null>(null);
  const [quietStart, setQuietStart] = React.useState(settings.notifications.quiet_hours_start);
  const [quietEnd, setQuietEnd] = React.useState(settings.notifications.quiet_hours_end);
  const [currentPassword, setCurrentPassword] = React.useState("");
  const [newPassword, setNewPassword] = React.useState("");
  const [confirmPassword, setConfirmPassword] = React.useState("");
  const [passwordError, setPasswordError] = React.useState<string | null>(null);
  const [passwordStatus, setPasswordStatus] = React.useState<"idle" | "saving" | "changed">(
    "idle",
  );

  React.useEffect(() => {
    if (!open) {
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
      setPasswordError(null);
      setPasswordStatus("idle");
      return;
    }
    setQuietStart(settings.notifications.quiet_hours_start);
    setQuietEnd(settings.notifications.quiet_hours_end);
  }, [open, settings.notifications.quiet_hours_start, settings.notifications.quiet_hours_end]);

  const session = auth.session;
  const credentialKind = auth.credentialKind ?? session?.principal.kind ?? null;
  const credentialLabel =
    credentialKind === "pat"
      ? t("settings.account.credentialPat")
      : credentialKind === "session"
        ? t("settings.account.credentialSession")
        : (credentialKind ?? "—");
  const canChangePassword = credentialKind === "session";
  const passwordErrorText = (code: string | null): string => {
    if (!code) return "";
    if (code === "changeRequired") return t("settings.account.changeRequired");
    if (code === "passwordMismatch") return t("settings.account.passwordMismatch");
    if (code === "passwordTooShort") return t("settings.account.passwordTooShort");
    const key = `settings.account.changeError.${authErrorKey(code)}`;
    const translated = t(key);
    return translated === key ? t("settings.account.changeError.generic") : translated;
  };

  const handleChangePassword = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setPasswordError(null);
    setPasswordStatus("idle");
    const currentCopy = currentPassword;
    const nextCopy = newPassword;
    const confirmCopy = confirmPassword;
    // Never keep passwords in controlled inputs after submit.
    setCurrentPassword("");
    setNewPassword("");
    setConfirmPassword("");
    if (!currentCopy || !nextCopy) {
      setPasswordError("changeRequired");
      return;
    }
    if (Array.from(nextCopy).length < 12) {
      setPasswordError("passwordTooShort");
      return;
    }
    if (nextCopy !== confirmCopy) {
      setPasswordError("passwordMismatch");
      return;
    }
    setPasswordStatus("saving");
    try {
      await auth.changePassword(currentCopy, nextCopy);
      setPasswordStatus("changed");
      toast({ title: t("settings.account.changed"), variant: "success" });
    } catch (error) {
      setPasswordStatus("idle");
      const code = (error as { code?: string }).code ?? "generic";
      setPasswordError(code);
    }
  };

  const handleSignOut = (revoke: boolean) => {
    onOpenChange(false);
    onAccountChange(() => void auth.logout(revoke));
  };

  const saveNotifications = async (next: NotificationPreferences) => {
    try {
      await update({ notifications: next });
      toast({ title: t("settings.saved"), variant: "success" });
    } catch {
      toast({ title: t("settings.saveFailed"), variant: "danger" });
    }
  };

  const patchNotifications = (partial: Partial<NotificationPreferences>) => {
    void saveNotifications({ ...settings.notifications, ...partial });
  };

  const saveQuietHours = () => {
    const valid = /^([01]\d|2[0-3]):[0-5]\d$/.test(quietStart) && /^([01]\d|2[0-3]):[0-5]\d$/.test(quietEnd);
    if (!valid) {
      toast({ title: t("settings.saveFailed"), description: "HH:MM", variant: "danger" });
      return;
    }
    void saveNotifications({
      ...settings.notifications,
      quiet_hours_start: quietStart,
      quiet_hours_end: quietEnd,
    });
  };

  const handleAddProfile = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setProfileError(null);
    if (!profileName.trim()) {
      setProfileError("invalid_profile");
      return;
    }
    const url = normalizeServerUrl(profileUrl);
    if (!url.ok) {
      setProfileError(url.code ?? "invalid_profile");
      return;
    }
    try {
      await auth.saveProfile({ name: profileName.trim(), server_url: url.value! });
      setProfileName("");
      setProfileUrl("");
      toast({ title: t("settings.saved"), variant: "success" });
    } catch {
      setProfileError("invalid_profile");
    }
  };

  const handleSetActive = async (profileId: string) => {
    try {
      await auth.setActiveProfile(profileId);
      toast({ title: t("shell.toast.profileSwitched"), variant: "success" });
    } catch {
      toast({ title: t("settings.saveFailed"), variant: "danger" });
    }
  };

  const removeProfile = async (id: string) => {
    try {
      await auth.removeProfile(id);
    } catch {
      toast({ title: t("settings.saveFailed"), variant: "danger" });
    }
  };

  const handleRemoveProfile = () => {
    if (!removeTarget) return;
    const { id } = removeTarget;
    setRemoveTarget(null);
    if (id === auth.activeProfileId) {
      onOpenChange(false);
      onAccountChange(() => void removeProfile(id));
    } else {
      void removeProfile(id);
    }
  };

  return (
    <>
      {(profileName || profileUrl || currentPassword || newPassword || confirmPassword ||
        passwordStatus === "saving" || (open && (quietStart !== settings.notifications.quiet_hours_start ||
        quietEnd !== settings.notifications.quiet_hours_end))) && <span hidden data-update-pending="true" />}
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent data-slot="settings-dialog" className="max-h-[90vh] max-w-xl overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("settings.title")}</DialogTitle>
            <DialogDescription>{t("settings.description")}</DialogDescription>
          </DialogHeader>

          <Tabs value={tab} onValueChange={setTab}>
            <TabsList aria-label={t("settings.title")}>
              <TabsTrigger value="general">{t("settings.tab.general")}</TabsTrigger>
              <TabsTrigger value="account">{t("settings.tab.account")}</TabsTrigger>
              <TabsTrigger value="notifications">{t("settings.tab.notifications")}</TabsTrigger>
              <TabsTrigger value="profiles">{t("settings.tab.profiles")}</TabsTrigger>
              <TabsTrigger value="ai-models">{t("settings.tab.aiModels")}</TabsTrigger>
            </TabsList>

            <TabsContent value="general" className="mt-3 space-y-3">
              <FieldRow label={t("settings.language")}>
                <Select
                  aria-label={t("settings.language")}
                  value={settings.locale}
                  onChange={(event) =>
                    void update({ locale: event.target.value as "en" | "cs" })
                  }
                  className="max-w-48"
                >
                  <option value="en">{t("settings.language.en")}</option>
                  <option value="cs">{t("settings.language.cs")}</option>
                </Select>
              </FieldRow>
              <p className="text-xs text-secondary">{t("settings.languageHint")}</p>

              <div className="rounded-sm border border-subtle bg-panel-raised p-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="text-xs font-medium text-secondary">{t("settings.theme")}</p>
                    <p className="mt-0.5 text-[10px] text-muted">{t("settings.themeHint")}</p>
                  </div>
                  <ThemePicker triggerLabel={t("settings.theme")} />
                </div>
              </div>

              <Toggle
                label={t("settings.autostart")}
                hint={t("settings.autostartHint")}
                checked={settings.autostart}
                onChange={(checked) => {
                  void update({ autostart: checked }).catch(() =>
                    toast({ title: t("settings.saveFailed"), variant: "danger" }),
                  );
                }}
              />
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-subtle bg-panel-raised p-2.5">
                <span className="text-xs font-medium text-secondary">Atrium {desktopVersion}</span>
                <Button type="button" variant="secondary" size="sm" onClick={check}>
                  <RefreshCw className="size-3.5" aria-hidden="true" />
                  {t("shell.toast.checkUpdates")}
                </Button>
              </div>
            </TabsContent>

            <TabsContent value="account" className="mt-3 space-y-3">
              {session ? (
                <>
                  <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 rounded-sm border border-subtle bg-panel-raised p-2.5 text-xs">
                    <dt className="text-muted">{t("settings.account.email")}</dt>
                    <dd className="truncate text-primary" data-slot="account-email">
                      {session.account.email}
                    </dd>
                    <dt className="text-muted">{t("settings.account.role")}</dt>
                    <dd className="text-primary" data-slot="account-role">
                      {session.account.global_role}
                    </dd>
                    <dt className="text-muted">{t("settings.account.credential")}</dt>
                    <dd className="text-primary" data-slot="account-credential">
                      {credentialLabel}
                    </dd>
                    <dt className="text-muted">{t("settings.account.profile")}</dt>
                    <dd className="truncate text-secondary">{auth.profile?.name ?? "—"}</dd>
                    <dt className="text-muted">{t("settings.account.server")}</dt>
                    <dd className="truncate font-mono text-[10px] text-secondary">
                      {auth.profile?.server_url ?? "—"}
                    </dd>
                  </dl>

                  <form
                    onSubmit={(event) => void handleChangePassword(event)}
                    className="space-y-2 rounded-sm border border-subtle bg-panel p-2.5"
                    data-slot="account-password-form"
                    noValidate
                  >
                    <div>
                      <p className="text-xs font-medium text-secondary">
                        {t("settings.account.changeTitle")}
                      </p>
                      <p className="mt-0.5 text-[10px] leading-relaxed text-muted">
                        {canChangePassword
                          ? t("settings.account.changeHint")
                          : t("settings.account.changeUnavailable")}
                      </p>
                    </div>
                    {canChangePassword ? (
                      <>
                        <div className="grid gap-2 sm:grid-cols-3">
                          <label className="space-y-1" htmlFor="settings-current-password">
                            <span className="block text-[10px] text-secondary">
                              {t("settings.account.currentPassword")}
                            </span>
                            <Input
                              id="settings-current-password"
                              type="password"
                              value={currentPassword}
                              onChange={(event) => setCurrentPassword(event.target.value)}
                              autoComplete="current-password"
                            />
                          </label>
                          <label className="space-y-1" htmlFor="settings-new-password">
                            <span className="block text-[10px] text-secondary">
                              {t("settings.account.newPassword")}
                            </span>
                            <Input
                              id="settings-new-password"
                              type="password"
                              value={newPassword}
                              onChange={(event) => setNewPassword(event.target.value)}
                              autoComplete="new-password"
                            />
                          </label>
                          <label className="space-y-1" htmlFor="settings-confirm-password">
                            <span className="block text-[10px] text-secondary">
                              {t("settings.account.confirmPassword")}
                            </span>
                            <Input
                              id="settings-confirm-password"
                              type="password"
                              value={confirmPassword}
                              onChange={(event) => setConfirmPassword(event.target.value)}
                              autoComplete="new-password"
                            />
                          </label>
                        </div>
                        {passwordError ? (
                          <p
                            role="alert"
                            data-slot="account-password-error"
                            className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
                          >
                            {passwordErrorText(passwordError)}
                          </p>
                        ) : null}
                        {passwordStatus === "changed" ? (
                          <p
                            role="status"
                            data-slot="account-password-changed"
                            className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
                          >
                            {t("settings.account.changed")}
                          </p>
                        ) : null}
                        <Button
                          type="submit"
                          variant="primary"
                          size="sm"
                          disabled={passwordStatus === "saving"}
                        >
                          <KeyRound className="size-3.5" aria-hidden="true" />
                          {passwordStatus === "saving"
                            ? t("settings.account.saving")
                            : t("settings.account.savePassword")}
                        </Button>
                      </>
                    ) : null}
                  </form>

                  <div className="space-y-2 rounded-sm border border-subtle bg-panel p-2.5">
                    <p className="text-[10px] leading-relaxed text-muted">
                      {t("settings.account.signOutHint")}
                    </p>
                    <div className="flex flex-wrap gap-2">
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        onClick={() => handleSignOut(false)}
                      >
                        <LogOut className="size-3.5" aria-hidden="true" />
                        {t("settings.account.signOut")}
                      </Button>
                      {credentialKind === "pat" ? (
                        <Button
                          type="button"
                          variant="danger"
                          size="sm"
                          onClick={() => handleSignOut(true)}
                        >
                          {t("settings.account.signOutRevoke")}
                        </Button>
                      ) : null}
                    </div>
                  </div>
                </>
              ) : (
                <p className="text-xs text-muted">{t("settings.account.notSignedIn")}</p>
              )}
            </TabsContent>

            <TabsContent value="notifications" className="mt-3 space-y-2.5">
              <p className="text-[11px] text-muted" data-slot="notification-permission">
                {t("settings.notifications.permission", { state: permissionState })}
              </p>
              <Toggle
                label={t("settings.notifications.optIn")}
                hint={t("settings.notifications.optInHint")}
                checked={settings.notifications.enabled}
                onChange={(checked) => patchNotifications({ enabled: checked })}
              />
              <Toggle
                label={t("settings.notifications.mute")}
                checked={settings.notifications.muted}
                onChange={(checked) => patchNotifications({ muted: checked })}
              />
              <Toggle
                label={t("settings.notifications.dnd")}
                checked={settings.notifications.do_not_disturb}
                onChange={(checked) => patchNotifications({ do_not_disturb: checked })}
              />
              <Toggle
                label={t("settings.notifications.quietHours")}
                checked={settings.notifications.quiet_hours_enabled}
                onChange={(checked) => patchNotifications({ quiet_hours_enabled: checked })}
              />
              {settings.notifications.quiet_hours_enabled ? (
                <div className="grid grid-cols-2 gap-2 rounded-sm border border-subtle bg-panel p-2.5">
                  <label className="space-y-1">
                    <span className="block text-[10px] text-secondary">
                      {t("settings.notifications.quietStart")}
                    </span>
                    <Input
                      value={quietStart}
                      onChange={(event) => setQuietStart(event.target.value)}
                      onBlur={saveQuietHours}
                      placeholder="22:00"
                      inputMode="numeric"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="block text-[10px] text-secondary">
                      {t("settings.notifications.quietEnd")}
                    </span>
                    <Input
                      value={quietEnd}
                      onChange={(event) => setQuietEnd(event.target.value)}
                      onBlur={saveQuietHours}
                      placeholder="07:00"
                      inputMode="numeric"
                    />
                  </label>
                </div>
              ) : null}
              <p className="text-[10px] leading-relaxed text-muted">
                {t("settings.notifications.fallback")}
              </p>
            </TabsContent>

            <TabsContent value="ai-models" forceMount hidden={tab !== "ai-models"} className="mt-3 outline-none">
              <AiModelsSettings
                key={JSON.stringify([auth.activeProfileId, session?.account.id, credentialKind])}
                api={modelDefaultsApi}
                session={session}
                active={open && tab === "ai-models"}
              />
            </TabsContent>

            <TabsContent value="profiles" className="mt-3 space-y-3">
              <p className="text-[11px] text-muted">
                {t("settings.profiles.keyring", { kind: auth.keyring })}
              </p>
              {auth.profiles.length === 0 ? (
                <p className="text-xs text-muted">{t("settings.profiles.none")}</p>
              ) : (
                <ul role="list" className="space-y-1.5">
                  {auth.profiles.map((profile) => {
                    const active = profile.id === auth.activeProfileId;
                    return (
                      <li
                        key={profile.id}
                        className="flex items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2.5 py-2"
                      >
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-xs font-medium text-primary">
                            {profile.name}
                          </p>
                          <p className="truncate font-mono text-[10px] text-muted">
                            {profile.server_url}
                          </p>
                        </div>
                        {active ? (
                          <Badge variant="brand">{t("settings.profiles.active")}</Badge>
                        ) : (
                          <Button
                            variant="secondary"
                            size="xs"
                            onClick={() => {
                              onOpenChange(false);
                              onAccountChange(() => void handleSetActive(profile.id));
                            }}
                          >
                            {t("settings.profiles.activate")}
                          </Button>
                        )}
                        <Button
                          variant="ghost"
                          size="xs"
                          aria-label={`${t("settings.profiles.remove")} ${profile.name}`}
                          onClick={() => setRemoveTarget({ id: profile.id, name: profile.name })}
                        >
                          <Trash2 className="size-3" aria-hidden="true" />
                          {t("settings.profiles.remove")}
                        </Button>
                      </li>
                    );
                  })}
                </ul>
              )}

              <form onSubmit={handleAddProfile} className="space-y-2 rounded-sm border border-subtle bg-panel p-2.5">
                <p className="text-xs font-medium text-secondary">{t("settings.profiles.add")}</p>
                <div className="grid gap-2 sm:grid-cols-2">
                  <label className="space-y-1">
                    <span className="block text-[10px] text-secondary">
                      {t("settings.profiles.name")}
                    </span>
                    <Input
                      value={profileName}
                      onChange={(event) => setProfileName(event.target.value)}
                      placeholder={t("auth.login.profileNamePlaceholder")}
                      autoComplete="off"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="block text-[10px] text-secondary">
                      {t("settings.profiles.url")}
                    </span>
                    <Input
                      value={profileUrl}
                      onChange={(event) => setProfileUrl(event.target.value)}
                      placeholder={t("auth.login.serverUrlPlaceholder")}
                      autoComplete="off"
                    />
                  </label>
                </div>
                {profileError ? (
                  <p role="alert" className="text-xs text-danger">
                    {profileError === "invalid_scheme" || profileError === "invalid_url"
                      ? t("auth.login.serverInvalid")
                      : t("auth.login.error.invalid_profile")}
                  </p>
                ) : null}
                <Button type="submit" variant="primary" size="sm">
                  <Plus className="size-3.5" aria-hidden="true" />
                  {t("settings.profiles.save")}
                </Button>
              </form>
            </TabsContent>
          </Tabs>

          <div className="flex justify-end pt-1">
            <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
              {t("settings.close")}
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={removeTarget !== null}
        onOpenChange={(next) => {
          if (!next) setRemoveTarget(null);
        }}
        title={t("settings.profiles.remove")}
        description={
          removeTarget
            ? t("settings.profiles.removeConfirm", { name: removeTarget.name })
            : undefined
        }
        consequences={[t("auth.login.keyringNote", { kind: auth.keyring })]}
        confirmLabel={t("settings.profiles.remove")}
        cancelLabel={t("settings.close")}
        tone="destructive"
        onConfirm={() => void handleRemoveProfile()}
        onCancel={() => setRemoveTarget(null)}
      />
    </>
  );
}

export { DEFAULT_NOTIFICATION_PREFERENCES };

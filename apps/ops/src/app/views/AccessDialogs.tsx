import * as React from "react";
import { KeyRound, ShieldCheck, UserPlus } from "lucide-react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
} from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import type {
  AccountView,
  AgentTokenCreateResponse,
  GlobalRole,
  OpsAdminAccountView,
  PasswordResetCreatedResponse,
  PasswordResetView,
  PatCreateResponse,
} from "../../lib/types";
import { CopyButton, normalizeWireTimestamp, ParityError, splitList } from "../parity";
import { StateBadge, statusLabel } from "../components";
import type { OpsViewProps } from "../view-types";

type Api = OpsViewProps["api"];
type AuthHandler = (error: unknown) => boolean;

export function DialogForm({
  testId,
  title,
  description,
  icon,
  busy,
  onClose,
  children,
  footer,
  maxWidth = "max-w-lg",
}: {
  testId: string;
  title: string;
  description?: string;
  icon?: React.ReactNode;
  busy: boolean;
  onClose: () => void;
  children: React.ReactNode;
  footer?: React.ReactNode;
  maxWidth?: string;
}) {
  const { t } = useOpsI18n();
  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        data-testid={testId}
        showCloseButton={false}
        closeLabel={t("common.close")}
        className={maxWidth}
      >
        <DialogHeader>
          <div className="flex items-start gap-2">
            {icon}
            <div className="grid gap-1">
              <DialogTitle>{title}</DialogTitle>
              {description ? <DialogDescription>{description}</DialogDescription> : null}
            </div>
          </div>
        </DialogHeader>
        {children}
        {footer ? <DialogFooter>{footer}</DialogFooter> : null}
      </DialogContent>
    </Dialog>
  );
}

export function CreateAccountDialog({
  api,
  isOwner,
  onClose,
  onCreated,
  onAuthError,
}: {
  api: Api;
  isOwner: boolean;
  onClose: () => void;
  onCreated: (account: AccountView) => void;
  onAuthError: AuthHandler;
}) {
  const { t } = useOpsI18n();
  const [email, setEmail] = React.useState("");
  const [displayName, setDisplayName] = React.useState("");
  const [password, setPassword] = React.useState("");
  const [globalRole, setGlobalRole] = React.useState<GlobalRole>("member");
  const [errors, setErrors] = React.useState<Record<string, string>>({});
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const nextErrors: Record<string, string> = {};
    const trimmedEmail = email.trim();
    const trimmedName = displayName.trim();
    if (!trimmedEmail) nextErrors.email = t("access.form.required");
    else if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmedEmail)) {
      nextErrors.email = t("access.form.invalidEmail");
    }
    if (!trimmedName) nextErrors.display_name = t("access.form.required");
    if (!password) nextErrors.password = t("access.form.required");
    setErrors(nextErrors);
    if (Object.keys(nextErrors).length > 0) return;
    setBusy(true);
    setSubmitError(undefined);
    try {
      const account = await api.createAccount({
        email: trimmedEmail,
        display_name: trimmedName,
        password,
        global_role: globalRole,
      });
      setPassword("");
      onCreated(account);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  return (
    <DialogForm
      testId="create-account-dialog"
      title={t("access.accounts.createTitle")}
      description={t("access.accounts.createDescription")}
      icon={<UserPlus aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
      busy={busy}
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
            {t("actions.cancel")}
          </Button>
          <Button
            type="submit"
            form="create-account-form"
            variant="primary"
            size="sm"
            disabled={busy}
          >
            {busy ? t("access.accounts.creating") : t("access.accounts.createSubmit")}
          </Button>
        </>
      }
    >
      <form id="create-account-form" onSubmit={(event) => void submit(event)} noValidate className="grid gap-2">
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.email")}</span>
          <Input
            aria-label={t("access.accounts.email")}
            type="email"
            autoComplete="off"
            value={email}
            aria-invalid={errors.email ? "true" : undefined}
            onChange={(event) => setEmail(event.target.value)}
          />
          {errors.email ? <span role="alert" className="text-[11px] text-danger">{errors.email}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.name")}</span>
          <Input
            aria-label={t("access.accounts.name")}
            autoComplete="off"
            value={displayName}
            aria-invalid={errors.display_name ? "true" : undefined}
            onChange={(event) => setDisplayName(event.target.value)}
          />
          {errors.display_name ? (
            <span role="alert" className="text-[11px] text-danger">{errors.display_name}</span>
          ) : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.password")}</span>
          <Input
            aria-label={t("access.accounts.password")}
            type="password"
            autoComplete="new-password"
            value={password}
            aria-invalid={errors.password ? "true" : undefined}
            onChange={(event) => setPassword(event.target.value)}
          />
          {errors.password ? (
            <span role="alert" className="text-[11px] text-danger">{errors.password}</span>
          ) : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.role")}</span>
          <Select
            aria-label={t("access.accounts.role")}
            value={globalRole}
            disabled={busy}
            onChange={(event) => setGlobalRole(event.target.value as GlobalRole)}
          >
            <option value="member">{t("access.role.member")}</option>
            <option value="admin" disabled={!isOwner}>
              {t("access.role.admin")}
            </option>
          </Select>
        </label>
        <p className="m-0 text-[11px] text-muted">{t("access.accounts.ownerBootstrapNote")}</p>
        <ParityError error={submitError} />
      </form>
    </DialogForm>
  );
}

export function EditAccountDialog({
  api,
  account,
  isOwner,
  currentAccountId,
  onClose,
  onUpdated,
  onAuthError,
}: {
  api: Api;
  account: OpsAdminAccountView;
  isOwner: boolean;
  currentAccountId?: string;
  onClose: () => void;
  onUpdated: (account: AccountView) => void;
  onAuthError: AuthHandler;
}) {
  const { t } = useOpsI18n();
  const [displayName, setDisplayName] = React.useState(account.display_name);
  const [globalRole, setGlobalRole] = React.useState<GlobalRole>(account.global_role);
  const [status, setStatus] = React.useState<"active" | "disabled">(account.status);
  const [formError, setFormError] = React.useState<string | undefined>(undefined);
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);
  const self = account.id === currentAccountId;
  const roleLocked = !isOwner || account.global_role === "owner";
  const statusLockedForAccount = account.global_role === "owner" && account.status === "active";

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const trimmedName = displayName.trim();
    if (!trimmedName) {
      setFormError(t("access.form.required"));
      return;
    }
    const patch: {
      display_name?: string;
      global_role?: GlobalRole;
      status?: "active" | "disabled";
    } = {};
    if (trimmedName !== account.display_name) patch.display_name = trimmedName;
    if (globalRole !== account.global_role) patch.global_role = globalRole;
    if (status !== account.status) patch.status = status;
    if (Object.keys(patch).length === 0) {
      setFormError(t("access.form.noChanges"));
      return;
    }
    setFormError(undefined);
    setBusy(true);
    setSubmitError(undefined);
    try {
      const updated = await api.updateAccount(account.id, patch);
      onUpdated(updated);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  return (
    <DialogForm
      testId="edit-account-dialog"
      title={t("access.accounts.editTitle")}
      description={t("access.accounts.editDescription")}
      icon={<ShieldCheck aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
      busy={busy}
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
            {t("actions.cancel")}
          </Button>
          <Button
            type="submit"
            form="edit-account-form"
            variant="primary"
            size="sm"
            disabled={busy}
          >
            {busy ? t("access.accounts.saving") : t("access.accounts.editSubmit")}
          </Button>
        </>
      }
    >
      <form id="edit-account-form" onSubmit={(event) => void submit(event)} noValidate className="grid gap-2">
        <div className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs">
          <div className="font-mono text-[11px] text-primary">{account.email}</div>
          <div className="font-mono text-[10px] text-muted">{account.id}</div>
        </div>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.name")}</span>
          <Input
            aria-label={t("access.accounts.name")}
            value={displayName}
            disabled={busy}
            onChange={(event) => setDisplayName(event.target.value)}
          />
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.role")}</span>
          <Select
            aria-label={t("access.accounts.role")}
            value={globalRole}
            disabled={busy || roleLocked}
            onChange={(event) => setGlobalRole(event.target.value as GlobalRole)}
          >
            {account.global_role === "owner" ? (
              <option value="owner">{t("access.role.owner")}</option>
            ) : null}
            <option value="member">{t("access.role.member")}</option>
            <option value="admin" disabled={!isOwner}>
              {t("access.role.admin")}
            </option>
          </Select>
          {roleLocked ? (
            <span className="text-[11px] text-muted">
              {account.global_role === "owner"
                ? t("access.locked.ownerOnly")
                : t("access.locked.role")}
            </span>
          ) : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.accounts.status")}</span>
          <Select
            aria-label={t("access.accounts.status")}
            value={status}
            disabled={busy}
            onChange={(event) => setStatus(event.target.value as "active" | "disabled")}
          >
            <option value="active">{t("access.status.active")}</option>
            <option
              value="disabled"
              disabled={(self && status !== "disabled") || statusLockedForAccount}
            >
              {t("access.status.disabled")}
            </option>
          </Select>
          {self && status !== "disabled" ? (
            <span className="text-[11px] text-muted">{t("access.locked.self")}</span>
          ) : null}
        </label>
        {formError ? (
          <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
            {formError}
          </div>
        ) : null}
        <ParityError error={submitError} />
      </form>
    </DialogForm>
  );
}

export function PasswordResetDialog({
  api,
  account,
  canMutate,
  onClose,
  onAuthError,
}: {
  api: Api;
  account: OpsAdminAccountView;
  canMutate: boolean;
  onClose: () => void;
  onAuthError: AuthHandler;
}) {
  const { t, formatDateTime } = useOpsI18n();
  const [items, setItems] = React.useState<PasswordResetView[]>([]);
  const [nextCursor, setNextCursor] = React.useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = React.useState(false);
  const [loading, setLoading] = React.useState(true);
  const [loadingMore, setLoadingMore] = React.useState(false);
  const [loadError, setLoadError] = React.useState<unknown>(undefined);
  const [oneTime, setOneTime] = React.useState<PasswordResetCreatedResponse | null>(null);
  const [generating, setGenerating] = React.useState(false);
  const [actionError, setActionError] = React.useState<unknown>(undefined);
  const [revokingId, setRevokingId] = React.useState<string | undefined>(undefined);
  const requestRef = React.useRef(0);
  const mountedRef = React.useRef(true);

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const load = React.useCallback(
    async (cursor?: string) => {
      const requestId = ++requestRef.current;
      if (cursor) setLoadingMore(true);
      else setLoading(true);
      setLoadError(undefined);
      try {
        const page = await api.listPasswordResets(account.id, {
          limit: 50,
          ...(cursor ? { cursor } : {}),
        });
        if (!mountedRef.current || requestId !== requestRef.current) return;
        setItems((previous) => (cursor ? [...previous, ...page.items] : page.items));
        setNextCursor(page.next_cursor);
        setHasMore(page.has_more);
      } catch (caught) {
        if (!mountedRef.current || requestId !== requestRef.current) return;
        if (onAuthError(caught)) {
          onClose();
          return;
        }
        setLoadError(caught);
      } finally {
        if (mountedRef.current && requestId === requestRef.current) {
          setLoading(false);
          setLoadingMore(false);
        }
      }
    },
    [account.id, api, onAuthError, onClose],
  );

  React.useEffect(() => {
    void load();
  }, [load]);

  const generate = async () => {
    if (generating || !canMutate) return;
    setGenerating(true);
    setActionError(undefined);
    try {
      const created = await api.createPasswordReset(account.id);
      if (!mountedRef.current) return;
      setOneTime(created);
      void load();
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setActionError(caught);
    } finally {
      if (mountedRef.current) setGenerating(false);
    }
  };

  const revoke = async (reset: PasswordResetView) => {
    if (revokingId || !canMutate) return;
    setRevokingId(reset.id);
    setActionError(undefined);
    try {
      await api.revokePasswordReset(account.id, reset.id);
      if (!mountedRef.current) return;
      void load();
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setActionError(caught);
    } finally {
      if (mountedRef.current) setRevokingId(undefined);
    }
  };

  return (
    <DialogForm
      testId="password-reset-dialog"
      title={t("access.accounts.passwordResetTitle")}
      description={t("access.accounts.passwordResetDescription")}
      icon={<KeyRound aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
      busy={generating}
      onClose={onClose}
      maxWidth="max-w-2xl"
      footer={
        <Button type="button" variant="secondary" size="sm" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      <div className="grid gap-2">
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs">
          <div className="min-w-0">
            <div className="truncate font-medium text-primary">{account.email}</div>
            <div className="font-mono text-[10px] text-muted">{account.id}</div>
          </div>
          <Button
            type="button"
            variant="primary"
            size="xs"
            disabled={generating || !canMutate}
            title={!canMutate ? t("access.locked.scope") : undefined}
            onClick={() => void generate()}
          >
            <KeyRound aria-hidden="true" className="size-3" />
            {generating ? t("access.accounts.generatingReset") : t("access.accounts.generateReset")}
          </Button>
        </div>

        {oneTime ? (
          <div
            data-testid="password-reset-created"
            className="grid gap-2 rounded-sm border border-warning-border bg-warning-bg/20 p-2"
          >
            <div className="text-xs font-semibold text-primary">
              {t("access.accounts.resetTokenLabel")}
            </div>
            <div role="note" className="text-[11px] text-warning">
              {t("access.shownOnce")}
            </div>
            <div className="grid gap-1">
              <code
                data-testid="password-reset-token"
                className="block break-all rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-primary"
              >
                {oneTime.token}
              </code>
              <CopyButton
                value={oneTime.token}
                label={t("access.copyToken")}
                testId="copy-password-reset-token"
              />
            </div>
            <div className="grid gap-1">
              <div className="text-[11px] text-secondary">{t("access.oneTimeResetUrl")}</div>
              <code
                data-testid="password-reset-url"
                className="block break-all rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-primary"
              >
                {oneTime.reset_url}
              </code>
              <CopyButton
                value={oneTime.reset_url}
                label={t("access.copyLink")}
                testId="copy-password-reset-url"
              />
            </div>
            <div className="text-[11px] text-muted">
              {t("access.accounts.resetList")}: {statusLabel(t, oneTime.password_reset.status)} ·{" "}
              {t("access.invites.expires")}: {formatDateTime(oneTime.password_reset.expires_at)}
            </div>
          </div>
        ) : null}

        <ParityError error={actionError} />

        <section aria-label={t("access.accounts.resetList")} className="grid gap-1">
          <h3 className="m-0 text-[11px] font-semibold uppercase tracking-wide text-secondary">
            {t("access.accounts.resetList")}
          </h3>
          {loading ? (
            <div role="status" className="text-xs text-secondary">
              {t("access.accounts.resetLoading")}
            </div>
          ) : loadError ? (
            <div className="grid gap-1">
              <ParityError error={loadError} />
              <div>
                <Button type="button" variant="secondary" size="xs" onClick={() => void load()}>
                  {t("app.retry")}
                </Button>
              </div>
            </div>
          ) : items.length === 0 ? (
            <div role="status" data-slot="ops-empty" className="text-xs text-muted">
              {t("access.accounts.resetEmpty")}
            </div>
          ) : (
            <div className="overflow-auto">
              <table data-slot="ops-table" aria-label={t("access.accounts.resetList")}>
                <thead>
                  <tr>
                    <th>{t("common.id")}</th>
                    <th>{t("common.status")}</th>
                    <th>{t("access.invites.created")}</th>
                    <th>{t("access.invites.expires")}</th>
                    <th>{t("status.used")}</th>
                    <th>{t("common.revoked")}</th>
                    <th>{t("common.actions")}</th>
                  </tr>
                </thead>
                <tbody>
                  {items.map((reset) => (
                    <tr key={reset.id} data-reset-id={reset.id}>
                      <td className="font-mono text-[10px]">{reset.id}</td>
                      <td>
                        <StateBadge
                          state={reset.status}
                          label={statusLabel(t, reset.status)}
                        />
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(reset.created_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(reset.expires_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {reset.used_at ? formatDateTime(reset.used_at) : t("common.none")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {reset.revoked_at ? formatDateTime(reset.revoked_at) : t("common.none")}
                      </td>
                      <td>
                        <Button
                          type="button"
                          variant="secondary"
                          size="xs"
                          disabled={
                            !canMutate || reset.status !== "pending" || revokingId === reset.id
                          }
                          title={
                            reset.status !== "pending"
                              ? t("access.accounts.resetList")
                              : undefined
                          }
                          onClick={() => void revoke(reset)}
                        >
                          {revokingId === reset.id
                            ? t("access.accounts.revokingReset")
                            : t("access.accounts.revokeReset")}
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {hasMore ? (
            <div>
              <Button
                type="button"
                variant="secondary"
                size="xs"
                disabled={loadingMore}
                onClick={() => void load(nextCursor)}
              >
                {loadingMore ? t("common.loadingMore") : t("common.showMore")}
              </Button>
            </div>
          ) : null}
        </section>
      </div>
    </DialogForm>
  );
}

export function CreatePatDialog({
  api,
  onClose,
  onCreated,
  onAuthError,
}: {
  api: Api;
  onClose: () => void;
  onCreated: (response: PatCreateResponse) => void;
  onAuthError: AuthHandler;
}) {
  const { t } = useOpsI18n();
  const [name, setName] = React.useState("");
  const [scopes, setScopes] = React.useState("ops:read");
  const [projectIds, setProjectIds] = React.useState("");
  const [readOnly, setReadOnly] = React.useState(true);
  const [expiresAt, setExpiresAt] = React.useState("");
  const [errors, setErrors] = React.useState<Record<string, string>>({});
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const nextErrors: Record<string, string> = {};
    const trimmedName = name.trim();
    const parsedScopes = splitList(scopes);
    const parsedProjects = splitList(projectIds);
    const expires = normalizeWireTimestamp(expiresAt);
    if (!trimmedName) nextErrors.name = t("access.form.required");
    if (parsedScopes.length === 0) nextErrors.scopes = t("access.form.invalidList");
    if (parsedProjects.length === 0) nextErrors.project_ids = t("access.form.invalidList");
    if (expires === null) nextErrors.expires_at = t("access.form.invalidTimestamp");
    setErrors(nextErrors);
    if (Object.keys(nextErrors).length > 0) return;
    setBusy(true);
    setSubmitError(undefined);
    try {
      const response = await api.createPat({
        name: trimmedName,
        scopes: parsedScopes,
        project_ids: parsedProjects,
        read_only: readOnly,
        ...(expires ? { expires_at: expires } : {}),
      });
      onCreated(response);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  return (
    <DialogForm
      testId="create-pat-dialog"
      title={t("access.tokens.createPatTitle")}
      description={t("access.tokens.createPatDescription")}
      icon={<KeyRound aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
      busy={busy}
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
            {t("actions.cancel")}
          </Button>
          <Button
            type="submit"
            form="create-pat-form"
            variant="primary"
            size="sm"
            disabled={busy}
          >
            {busy ? t("access.tokens.creating") : t("access.tokens.createPatSubmit")}
          </Button>
        </>
      }
    >
      <form id="create-pat-form" onSubmit={(event) => void submit(event)} noValidate className="grid gap-2">
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.name")}</span>
          <Input
            aria-label={t("access.tokens.name")}
            value={name}
            aria-invalid={errors.name ? "true" : undefined}
            onChange={(event) => setName(event.target.value)}
          />
          {errors.name ? <span role="alert" className="text-[11px] text-danger">{errors.name}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.scopesInput")}</span>
          <Input
            aria-label={t("access.tokens.scopesInput")}
            placeholder={t("access.tokens.scopesPlaceholderPat")}
            value={scopes}
            aria-invalid={errors.scopes ? "true" : undefined}
            onChange={(event) => setScopes(event.target.value)}
          />
          <span className="text-[11px] text-muted">{t("access.tokens.patScopeNote")}</span>
          {errors.scopes ? <span role="alert" className="text-[11px] text-danger">{errors.scopes}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.projectIds")}</span>
          <Input
            aria-label={t("access.tokens.projectIds")}
            placeholder={t("access.tokens.projectIdsPlaceholder")}
            value={projectIds}
            aria-invalid={errors.project_ids ? "true" : undefined}
            onChange={(event) => setProjectIds(event.target.value)}
          />
          {errors.project_ids ? (
            <span role="alert" className="text-[11px] text-danger">{errors.project_ids}</span>
          ) : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.expiresAt")}</span>
          <Input
            aria-label={t("access.tokens.expiresAt")}
            placeholder={t("access.tokens.expiresAtPlaceholder")}
            value={expiresAt}
            aria-invalid={errors.expires_at ? "true" : undefined}
            onChange={(event) => setExpiresAt(event.target.value)}
          />
          {errors.expires_at ? (
            <span role="alert" className="text-[11px] text-danger">{errors.expires_at}</span>
          ) : null}
        </label>
        <label className="flex items-center gap-2 text-xs text-secondary">
          <input
            type="checkbox"
            aria-label={t("access.tokens.readOnlyCheckbox")}
            checked={readOnly}
            disabled={busy}
            onChange={(event) => setReadOnly(event.target.checked)}
          />
          <span>{t("access.tokens.readOnlyCheckbox")}</span>
        </label>
        <p className="m-0 text-[11px] text-muted">{t("access.tokens.ownAccountNote")}</p>
        <ParityError error={submitError} />
      </form>
    </DialogForm>
  );
}

export function CreateAgentTokenDialog({
  api,
  onClose,
  onCreated,
  onAuthError,
}: {
  api: Api;
  onClose: () => void;
  onCreated: (response: AgentTokenCreateResponse) => void;
  onAuthError: AuthHandler;
}) {
  const { t } = useOpsI18n();
  const [name, setName] = React.useState("");
  const [scopes, setScopes] = React.useState("worker:*");
  const [projectIds, setProjectIds] = React.useState("");
  const [workerId, setWorkerId] = React.useState("");
  const [expiresAt, setExpiresAt] = React.useState("");
  const [errors, setErrors] = React.useState<Record<string, string>>({});
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const nextErrors: Record<string, string> = {};
    const trimmedName = name.trim();
    const parsedScopes = splitList(scopes);
    const parsedProjects = splitList(projectIds);
    const expires = normalizeWireTimestamp(expiresAt);
    if (!trimmedName) nextErrors.name = t("access.form.required");
    if (parsedScopes.length === 0) nextErrors.scopes = t("access.form.invalidList");
    if (parsedProjects.length === 0) nextErrors.project_ids = t("access.form.invalidList");
    if (expires === null) nextErrors.expires_at = t("access.form.invalidTimestamp");
    setErrors(nextErrors);
    if (Object.keys(nextErrors).length > 0) return;
    setBusy(true);
    setSubmitError(undefined);
    try {
      const response = await api.createAgentToken({
        name: trimmedName,
        scopes: parsedScopes,
        project_ids: parsedProjects,
        ...(workerId.trim() ? { worker_id: workerId.trim() } : {}),
        ...(expires ? { expires_at: expires } : {}),
      });
      onCreated(response);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setSubmitError(caught);
    } finally {
      setBusy(false);
    }
  };

  return (
    <DialogForm
      testId="create-agent-token-dialog"
      title={t("access.tokens.createAgentTitle")}
      description={t("access.tokens.createAgentDescription")}
      icon={<KeyRound aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
      busy={busy}
      onClose={onClose}
      footer={
        <>
          <Button type="button" variant="secondary" size="sm" disabled={busy} onClick={onClose}>
            {t("actions.cancel")}
          </Button>
          <Button
            type="submit"
            form="create-agent-token-form"
            variant="primary"
            size="sm"
            disabled={busy}
          >
            {busy ? t("access.tokens.creating") : t("access.tokens.createAgentSubmit")}
          </Button>
        </>
      }
    >
      <form
        id="create-agent-token-form"
        onSubmit={(event) => void submit(event)}
        noValidate
        className="grid gap-2"
      >
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.name")}</span>
          <Input
            aria-label={t("access.tokens.name")}
            value={name}
            aria-invalid={errors.name ? "true" : undefined}
            onChange={(event) => setName(event.target.value)}
          />
          {errors.name ? <span role="alert" className="text-[11px] text-danger">{errors.name}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.scopesInput")}</span>
          <Input
            aria-label={t("access.tokens.scopesInput")}
            placeholder={t("access.tokens.scopesPlaceholderAgent")}
            value={scopes}
            aria-invalid={errors.scopes ? "true" : undefined}
            onChange={(event) => setScopes(event.target.value)}
          />
          <span className="text-[11px] text-muted">{t("access.tokens.workerScopeNote")}</span>
          {errors.scopes ? <span role="alert" className="text-[11px] text-danger">{errors.scopes}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.projectIds")}</span>
          <Input
            aria-label={t("access.tokens.projectIds")}
            placeholder={t("access.tokens.projectIdsPlaceholder")}
            value={projectIds}
            aria-invalid={errors.project_ids ? "true" : undefined}
            onChange={(event) => setProjectIds(event.target.value)}
          />
          {errors.project_ids ? (
            <span role="alert" className="text-[11px] text-danger">{errors.project_ids}</span>
          ) : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.workerIdOptional")}</span>
          <Input
            aria-label={t("access.tokens.workerIdOptional")}
            placeholder={t("access.tokens.workerIdPlaceholder")}
            value={workerId}
            onChange={(event) => setWorkerId(event.target.value)}
          />
          <span className="text-[11px] text-muted">{t("access.tokens.workerBindingHint")}</span>
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.tokens.expiresAt")}</span>
          <Input
            aria-label={t("access.tokens.expiresAt")}
            placeholder={t("access.tokens.expiresAtPlaceholder")}
            value={expiresAt}
            aria-invalid={errors.expires_at ? "true" : undefined}
            onChange={(event) => setExpiresAt(event.target.value)}
          />
          {errors.expires_at ? (
            <span role="alert" className="text-[11px] text-danger">{errors.expires_at}</span>
          ) : null}
        </label>
        <ParityError error={submitError} />
      </form>
    </DialogForm>
  );
}

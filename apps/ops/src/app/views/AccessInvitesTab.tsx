import * as React from "react";
import { UserPlus } from "lucide-react";
import { Badge, Button, Input, Select } from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsPermissions } from "../../lib/permissions";
import { usePagedQuery } from "../../lib/use-paged-query";
import type { GlobalRole, InviteCreatedResponse, InviteStatus, InviteView } from "../../lib/types";
import { CopyButton, ParityError } from "../parity";
import { EmptyState, ErrorOrLoading, OpsPanel, StateBadge, statusLabel } from "../components";
import type { OpsViewProps } from "../view-types";
import { DialogForm } from "./AccessDialogs";

const INVITE_STATUSES: InviteStatus[] = ["pending", "accepted", "revoked", "expired"];

function CreateInviteDialog({
  api,
  isOwner,
  onClose,
  onCreated,
  onAuthError,
}: {
  api: OpsViewProps["api"];
  isOwner: boolean;
  onClose: () => void;
  onCreated: () => void;
  onAuthError: (error: unknown) => boolean;
}) {
  const { t, formatDateTime } = useOpsI18n();
  const [email, setEmail] = React.useState("");
  const [globalRole, setGlobalRole] = React.useState<GlobalRole>("member");
  const [expiresDays, setExpiresDays] = React.useState("");
  const [emailError, setEmailError] = React.useState<string | undefined>(undefined);
  const [expiresError, setExpiresError] = React.useState<string | undefined>(undefined);
  const [submitError, setSubmitError] = React.useState<unknown>(undefined);
  const [busy, setBusy] = React.useState(false);
  const [created, setCreated] = React.useState<InviteCreatedResponse | null>(null);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy || created) return;
    const trimmedEmail = email.trim();
    let hasError = false;
    if (!trimmedEmail) {
      setEmailError(t("access.form.required"));
      hasError = true;
    } else if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmedEmail)) {
      setEmailError(t("access.form.invalidEmail"));
      hasError = true;
    } else {
      setEmailError(undefined);
    }
    let expiresInMs: number | undefined;
    const daysRaw = expiresDays.trim();
    if (daysRaw) {
      if (!/^\d+$/.test(daysRaw) || Number(daysRaw) <= 0) {
        setExpiresError(t("access.form.invalidNumber"));
        hasError = true;
      } else {
        expiresInMs = Number(daysRaw) * 86_400_000;
        setExpiresError(undefined);
      }
    } else {
      setExpiresError(undefined);
    }
    if (hasError) return;
    setBusy(true);
    setSubmitError(undefined);
    try {
      const response = await api.createInvite({
        email: trimmedEmail,
        global_role: globalRole,
        ...(expiresInMs !== undefined ? { expires_in_ms: expiresInMs } : {}),
      });
      setCreated(response);
      onCreated();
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

  if (created) {
    return (
      <DialogForm
        testId="invite-created-dialog"
        title={t("access.invites.tokenTitle")}
        description={t("access.invites.createDescription")}
        icon={<UserPlus aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />}
        busy={false}
        onClose={onClose}
        maxWidth="max-w-xl"
        footer={
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            {t("common.close")}
          </Button>
        }
      >
        <div className="grid gap-2">
          <div className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs">
            <div className="font-medium text-primary">{created.invite.email}</div>
            <div className="text-[11px] text-secondary">
              {t(`access.role.${created.invite.global_role}`)} ·{" "}
              {statusLabel(t, created.invite.status)} · {t("access.invites.expires")}:{" "}
              {formatDateTime(created.invite.expires_at)}
            </div>
          </div>
          <div role="note" className="rounded-sm border border-warning-border bg-warning-bg px-2.5 py-2 text-xs text-warning">
            {t("access.shownOnce")}
          </div>
          <div className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2">
            <div className="text-[11px] font-medium text-secondary">
              {t("access.invites.tokenLabel")}
            </div>
            <code
              data-testid="invite-token"
              className="block break-all rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-primary"
            >
              {created.token}
            </code>
            <div>
              <CopyButton
                value={created.token}
                label={t("access.copyToken")}
                testId="copy-invite-token"
              />
            </div>
          </div>
          <div className="grid gap-1 rounded-sm border border-subtle bg-panel-raised p-2">
            <div className="text-[11px] font-medium text-secondary">
              {t("access.invites.acceptUrlLabel")}
            </div>
            <code
              data-testid="invite-accept-url"
              className="block break-all rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-primary"
            >
              {created.accept_url}
            </code>
            <div>
              <CopyButton
                value={created.accept_url}
                label={t("access.copyLink")}
                testId="copy-invite-link"
              />
            </div>
          </div>
        </div>
      </DialogForm>
    );
  }

  return (
    <DialogForm
      testId="create-invite-dialog"
      title={t("access.invites.createTitle")}
      description={t("access.invites.createDescription")}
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
            form="create-invite-form"
            variant="primary"
            size="sm"
            disabled={busy}
          >
            {busy ? t("access.invites.creating") : t("access.invites.create")}
          </Button>
        </>
      }
    >
      <form id="create-invite-form" onSubmit={(event) => void submit(event)} noValidate className="grid gap-2">
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.invites.email")}</span>
          <Input
            aria-label={t("access.invites.email")}
            type="email"
            value={email}
            aria-invalid={emailError ? "true" : undefined}
            onChange={(event) => setEmail(event.target.value)}
          />
          {emailError ? <span role="alert" className="text-[11px] text-danger">{emailError}</span> : null}
        </label>
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.invites.role")}</span>
          <Select
            aria-label={t("access.invites.role")}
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
        <label className="grid gap-1 text-[11px] text-secondary">
          <span>{t("access.invites.expiresInDays")}</span>
          <Input
            aria-label={t("access.invites.expiresInDays")}
            inputMode="numeric"
            placeholder="7"
            value={expiresDays}
            aria-invalid={expiresError ? "true" : undefined}
            onChange={(event) => setExpiresDays(event.target.value)}
          />
          {expiresError ? (
            <span role="alert" className="text-[11px] text-danger">{expiresError}</span>
          ) : null}
          <span className="text-[11px] text-muted">{t("access.invites.roleNote")}</span>
        </label>
        <ParityError error={submitError} />
      </form>
    </DialogForm>
  );
}

function InvitesList({
  api,
  refreshKey,
  onAuthError,
  permissions,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  permissions: OpsPermissions;
}) {
  const { t, formatDateTime } = useOpsI18n();
  const [status, setStatus] = React.useState("");
  const [createOpen, setCreateOpen] = React.useState(false);
  const [revokingId, setRevokingId] = React.useState<string | undefined>(undefined);
  const [actionError, setActionError] = React.useState<unknown>(undefined);
  const [localReloadKey, setLocalReloadKey] = React.useState(0);
  const query = usePagedQuery<InviteView, Record<string, string | number>>(
    (filters, signal) => api.listInvites(filters, signal),
    {
      limit: 50,
      ...(status ? { status } : {}),
    },
    [api, refreshKey, localReloadKey],
    onAuthError,
  );
  const canMutate = permissions.canMutateAdminRoutes;

  const revoke = async (invite: InviteView) => {
    if (!canMutate || revokingId || invite.status !== "pending") return;
    setRevokingId(invite.id);
    setActionError(undefined);
    try {
      await api.revokeInvite(invite.id);
      setLocalReloadKey((key) => key + 1);
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setRevokingId(undefined);
    }
  };

  return (
    <OpsPanel
      data-testid="access-invites"
      title={t("access.invites.title")}
      icon={<UserPlus aria-hidden="true" />}
      bodyClassName="p-0"
      actions={
        <Button
          type="button"
          variant="primary"
          size="xs"
          disabled={!canMutate}
          title={!canMutate ? t("access.locked.scope") : undefined}
          onClick={() => setCreateOpen(true)}
        >
          <UserPlus aria-hidden="true" className="size-3" />
          {t("access.invites.create")}
        </Button>
      }
    >
      <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
        <label className="flex min-w-40 flex-col gap-1 text-[11px] text-muted">
          {t("access.invites.status")}
          <Select
            aria-label={t("access.invites.status")}
            value={status}
            onChange={(event) => setStatus(event.target.value)}
          >
            <option value="">{t("common.all")}</option>
            {INVITE_STATUSES.map((value) => (
              <option key={value} value={value}>
                {statusLabel(t, value)}
              </option>
            ))}
          </Select>
        </label>
        {!canMutate ? (
          <span className="text-[11px] text-muted">{t("access.locked.scope")}</span>
        ) : null}
      </div>
      {actionError ? (
        <div className="p-2">
          <ParityError error={actionError} />
        </div>
      ) : null}
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("access.invites.loading")}
      >
        {query.items.length === 0 ? (
          <EmptyState message={t("access.invites.empty")} />
        ) : (
          <>
            <div className="overflow-auto">
              <table data-slot="ops-table" aria-label={t("access.invites.title")}>
                <thead>
                  <tr>
                    <th>{t("access.invites.email")}</th>
                    <th>{t("access.invites.role")}</th>
                    <th>{t("access.invites.status")}</th>
                    <th>{t("access.invites.expires")}</th>
                    <th>{t("access.invites.created")}</th>
                    <th>{t("access.invites.accepted")}</th>
                    <th>{t("access.invites.revoked")}</th>
                    <th>{t("access.invites.id")}</th>
                    <th>{t("common.actions")}</th>
                  </tr>
                </thead>
                <tbody>
                  {query.items.map((invite) => (
                    <tr key={invite.id} data-invite-id={invite.id}>
                      <td className="text-xs text-primary">{invite.email}</td>
                      <td>
                        <Badge variant={invite.global_role === "member" ? "neutral" : "brand"}>
                          {t(`access.role.${invite.global_role}`)}
                        </Badge>
                      </td>
                      <td>
                        <StateBadge state={invite.status} label={statusLabel(t, invite.status)} />
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(invite.expires_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(invite.created_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {invite.accepted_at ? formatDateTime(invite.accepted_at) : t("common.none")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {invite.revoked_at ? formatDateTime(invite.revoked_at) : t("common.none")}
                      </td>
                      <td className="font-mono text-[10px] text-muted">{invite.id}</td>
                      <td>
                        <Button
                          type="button"
                          variant="secondary"
                          size="xs"
                          disabled={
                            !canMutate || invite.status !== "pending" || revokingId === invite.id
                          }
                          title={
                            !canMutate
                              ? t("access.locked.scope")
                              : invite.status !== "pending"
                                ? t("access.invites.revokeNotAllowed")
                                : undefined
                          }
                          onClick={() => void revoke(invite)}
                        >
                          {revokingId === invite.id
                            ? t("access.invites.revoking")
                            : t("access.invites.revoke")}
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {query.hasMore ? (
              <div className="p-2">
                <Button
                  type="button"
                  variant="secondary"
                  size="xs"
                  disabled={query.loadingMore}
                  onClick={query.loadMore}
                >
                  {query.loadingMore ? t("common.loadingMore") : t("common.showMore")}
                </Button>
              </div>
            ) : null}
          </>
        )}
      </ErrorOrLoading>
      {createOpen ? (
        <CreateInviteDialog
          api={api}
          isOwner={permissions.isOwner}
          onClose={() => setCreateOpen(false)}
          onCreated={() => setLocalReloadKey((key) => key + 1)}
          onAuthError={onAuthError}
        />
      ) : null}
    </OpsPanel>
  );
}

export function InvitesTab({
  api,
  refreshKey,
  onAuthError,
  permissions,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  permissions: OpsPermissions;
}) {
  const { t } = useOpsI18n();
  if (!permissions.canReadAdminRoutes) {
    return (
      <OpsPanel
        data-testid="access-invites-locked"
        title={t("access.tab.invites")}
        icon={<UserPlus aria-hidden="true" />}
      >
        <EmptyState message={t("access.locked.scope")} />
      </OpsPanel>
    );
  }
  return (
    <InvitesList
      api={api}
      refreshKey={refreshKey}
      onAuthError={onAuthError}
      permissions={permissions}
    />
  );
}

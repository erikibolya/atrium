import * as React from "react";
import { ChevronRight, KeyRound, ShieldCheck, Users } from "lucide-react";
import { Badge, Button, Input, Select, Tabs, TabsContent, TabsList, TabsTrigger } from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import { usePagedQuery } from "../../lib/use-paged-query";
import type { OpsPermissions } from "../../lib/permissions";
import { OpsActionSlot } from "../../features/action-slot";
import type {
  AgentTokenCreateResponse,
  OpsAdminAccountView,
  OpsAdminAgentTokenView,
  OpsAdminAuditEventView,
  OpsAdminPatView,
  OpsAdminSessionView,
  PatCreateResponse,
} from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  OpsPanel,
  StateBadge,
} from "../components";
import { OneTimeSecretDialog, ParityError } from "../parity";
import {
  CreateAccountDialog,
  CreateAgentTokenDialog,
  CreatePatDialog,
  EditAccountDialog,
  PasswordResetDialog,
} from "./AccessDialogs";
import { InvitesTab } from "./AccessInvitesTab";

export type AccessTab = "accounts" | "invites" | "pats" | "agentTokens" | "sessions" | "audit";

const TOKEN_STATES = ["active", "revoked", "expired"] as const;
const SESSION_STATES = [
  "active",
  "idle_expired",
  "expired",
  "revoked",
  "account_disabled",
] as const;
const AUDIT_OUTCOMES = ["success", "failure", "denied"] as const;

export function AccessView({
  api,
  permissions,
  refreshKey,
  onAuthError,
  renderAction,
  tab,
  onTabChange,
}: OpsViewProps & { tab: AccessTab; onTabChange: (tab: AccessTab) => void }) {
  const { t } = useOpsI18n();

  return (
    <div data-testid="ops-access" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("access.title")}</h1>
        <span className="text-[11px] text-muted">{t("access.audit.noSecrets")}</span>
      </div>
      <Tabs
        value={tab}
        onValueChange={(value) => onTabChange(value as AccessTab)}
        className="flex min-h-0 flex-1 flex-col gap-2"
      >
        <TabsList aria-label={t("access.tabAria")} className="h-auto flex-wrap">
          <TabsTrigger value="accounts">{t("access.tab.accounts")}</TabsTrigger>
          <TabsTrigger value="invites">{t("access.tab.invites")}</TabsTrigger>
          <TabsTrigger value="pats">{t("access.tab.pats")}</TabsTrigger>
          <TabsTrigger value="agentTokens">{t("access.tab.agentTokens")}</TabsTrigger>
          <TabsTrigger value="sessions">{t("access.tab.sessions")}</TabsTrigger>
          <TabsTrigger value="audit">{t("access.tab.audit")}</TabsTrigger>
        </TabsList>
        <TabsContent value="accounts" className="min-h-32 flex-1 overflow-auto">
          <AccountsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            permissions={permissions}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="invites" className="min-h-32 flex-1 overflow-auto">
          <InvitesTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            permissions={permissions}
          />
        </TabsContent>
        <TabsContent value="pats" className="min-h-32 flex-1 overflow-auto">
          <PatsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            permissions={permissions}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="agentTokens" className="min-h-32 flex-1 overflow-auto">
          <AgentTokensTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            permissions={permissions}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="sessions" className="min-h-32 flex-1 overflow-auto">
          <SessionsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            canMutate={permissions.canMutate}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="audit" className="min-h-32 flex-1 overflow-auto">
          <AuditTab api={api} refreshKey={refreshKey} onAuthError={onAuthError} />
        </TabsContent>
      </Tabs>
    </div>
  );
}

function LoadMoreRow({
  hasMore,
  loadingMore,
  onLoadMore,
}: {
  hasMore: boolean;
  loadingMore: boolean;
  onLoadMore: () => void;
}) {
  const { t } = useOpsI18n();
  if (!hasMore) return <div className="p-2 text-[11px] text-muted">{t("runs.noMore")}</div>;
  return (
    <div className="p-2">
      <Button variant="secondary" size="xs" disabled={loadingMore} onClick={onLoadMore}>
        {loadingMore ? t("common.loadingMore") : t("common.showMore")}
      </Button>
    </div>
  );
}

function AccountsTab({
  api,
  refreshKey,
  onAuthError,
  permissions,
  renderAction,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  permissions: OpsPermissions;
  renderAction?: OpsViewProps["renderAction"];
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const [q, setQ] = React.useState("");
  const [status, setStatus] = React.useState("");
  const [globalRole, setGlobalRole] = React.useState("");
  const [createOpen, setCreateOpen] = React.useState(false);
  const [editAccount, setEditAccount] = React.useState<OpsAdminAccountView | undefined>(undefined);
  const [resetAccount, setResetAccount] = React.useState<OpsAdminAccountView | undefined>(undefined);
  const [togglingId, setTogglingId] = React.useState<string | undefined>(undefined);
  const [actionError, setActionError] = React.useState<unknown>(undefined);
  const canMutate = permissions.canMutateAdminRoutes;
  const canReadAdmin = permissions.canReadAdminRoutes;
  const query = usePagedQuery<OpsAdminAccountView, Record<string, string | number>>(
    (filters, signal) => api.listAccounts(filters, signal),
    {
      limit: 50,
      ...(q.trim() ? { q: q.trim() } : {}),
      ...(status ? { status } : {}),
      ...(globalRole ? { global_role: globalRole } : {}),
    },
    [api, refreshKey],
    onAuthError,
  );

  const editLock = (account: OpsAdminAccountView): string | undefined => {
    if (!canMutate) return t("access.locked.scope");
    if (!permissions.isOwner && account.global_role !== "member") return t("access.locked.role");
    return undefined;
  };

  const statusLock = (account: OpsAdminAccountView): string | undefined => {
    if (!canMutate) return t("access.locked.scope");
    if (!permissions.isOwner && account.global_role !== "member") return t("access.locked.role");
    if (account.id === permissions.accountId && account.status === "active") {
      return t("access.locked.self");
    }
    if (account.global_role === "owner" && account.status === "active") {
      return t("access.locked.ownerOnly");
    }
    return undefined;
  };

  const toggleStatus = async (account: OpsAdminAccountView) => {
    if (statusLock(account) || togglingId) return;
    setTogglingId(account.id);
    setActionError(undefined);
    try {
      await api.updateAccount(account.id, {
        status: account.status === "active" ? "disabled" : "active",
      });
      query.reload();
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setTogglingId(undefined);
    }
  };

  return (
    <>
      <OpsPanel
        data-testid="access-accounts"
        title={t("access.tab.accounts")}
        icon={<Users aria-hidden="true" />}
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
            <Users aria-hidden="true" className="size-3" />
            {t("access.accounts.create")}
          </Button>
        }
      >
        <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
          <label className="flex min-w-48 flex-1 flex-col gap-1 text-[11px] text-muted">
            {t("access.accounts.q")}
            <Input
              aria-label={t("access.accounts.q")}
              placeholder={t("access.accounts.qPlaceholder")}
              value={q}
              onChange={(event) => setQ(event.target.value)}
            />
          </label>
          <label className="flex min-w-32 flex-col gap-1 text-[11px] text-muted">
            {t("access.accounts.status")}
            <Select
              aria-label={t("access.accounts.status")}
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="">{t("common.all")}</option>
              <option value="active">{t("access.status.active")}</option>
              <option value="disabled">{t("access.status.disabled")}</option>
            </Select>
          </label>
          <label className="flex min-w-32 flex-col gap-1 text-[11px] text-muted">
            {t("access.accounts.role")}
            <Select
              aria-label={t("access.accounts.role")}
              value={globalRole}
              onChange={(event) => setGlobalRole(event.target.value)}
            >
              <option value="">{t("common.all")}</option>
              <option value="owner">{t("access.role.owner")}</option>
              <option value="admin">{t("access.role.admin")}</option>
              <option value="member">{t("access.role.member")}</option>
            </Select>
          </label>
        </div>
        {actionError ? (
          <div className="border-b border-subtle p-2">
            <ParityError error={actionError} />
          </div>
        ) : null}
        <ErrorOrLoading
          loading={query.loading}
          error={query.error}
          onRetry={query.reload}
          loadingLabel={t("access.loading")}
        >
          {query.items.length === 0 ? (
            <EmptyState message={t("access.accounts.empty")} />
          ) : (
            <>
              <div className="overflow-auto">
                <table data-slot="ops-table" aria-label={t("access.tab.accounts")}>
                  <thead>
                    <tr>
                      <th>{t("access.accounts.email")}</th>
                      <th>{t("access.accounts.name")}</th>
                      <th>{t("access.accounts.role")}</th>
                      <th>{t("access.accounts.status")}</th>
                      <th>{t("access.accounts.id")}</th>
                      <th>{t("access.accounts.created")}</th>
                      <th>{t("common.actions")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {query.items.map((account) => {
                      const lockedEdit = editLock(account);
                      const lockedStatus = statusLock(account);
                      const toggling = togglingId === account.id;
                      return (
                        <tr key={account.id} data-account-id={account.id}>
                          <td className="text-xs text-primary">{account.email}</td>
                          <td className="text-xs">{account.display_name}</td>
                          <td>
                            <Badge variant={account.global_role === "member" ? "neutral" : "brand"}>
                              {t(`access.role.${account.global_role}`)}
                            </Badge>
                          </td>
                          <td>
                            <StateBadge
                              state={account.status === "active" ? "active" : "revoked"}
                              label={t(`access.status.${account.status}`)}
                            />
                          </td>
                          <td className="font-mono text-[10px] text-muted">{account.id}</td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(account.created_at)}
                          </td>
                          <td>
                            <div className="flex flex-wrap items-center gap-1">
                              <Button
                                type="button"
                                variant="secondary"
                                size="xs"
                                disabled={Boolean(lockedEdit)}
                                title={lockedEdit}
                                onClick={() => setEditAccount(account)}
                              >
                                {t("access.accounts.edit")}
                              </Button>
                              <Button
                                type="button"
                                variant="secondary"
                                size="xs"
                                disabled={!canReadAdmin}
                                title={!canReadAdmin ? t("access.locked.scope") : undefined}
                                onClick={() => setResetAccount(account)}
                              >
                                {t("access.accounts.passwordReset")}
                              </Button>
                              <Button
                                type="button"
                                variant="secondary"
                                size="xs"
                                disabled={Boolean(lockedStatus) || toggling}
                                title={lockedStatus}
                                onClick={() => void toggleStatus(account)}
                              >
                                {toggling
                                  ? t(
                                      account.status === "active"
                                        ? "access.accounts.deactivating"
                                        : "access.accounts.reactivating",
                                    )
                                  : t(
                                      account.status === "active"
                                        ? "access.accounts.deactivate"
                                        : "access.accounts.reactivate",
                                    )}
                              </Button>
                              {renderAction ? (
                                <OpsActionSlot
                                  target={{
                                    kind: "account",
                                    id: account.id,
                                    email: account.email,
                                  }}
                                  canMutate={permissions.canMutate}
                                  renderAction={renderAction}
                                />
                              ) : null}
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
              <LoadMoreRow
                hasMore={query.hasMore}
                loadingMore={query.loadingMore}
                onLoadMore={query.loadMore}
              />
            </>
          )}
        </ErrorOrLoading>
      </OpsPanel>
      {createOpen ? (
        <CreateAccountDialog
          api={api}
          isOwner={permissions.isOwner}
          onClose={() => setCreateOpen(false)}
          onCreated={() => {
            setCreateOpen(false);
            query.reload();
          }}
          onAuthError={onAuthError}
        />
      ) : null}
      {editAccount ? (
        <EditAccountDialog
          key={editAccount.id}
          api={api}
          account={editAccount}
          isOwner={permissions.isOwner}
          currentAccountId={permissions.accountId}
          onClose={() => setEditAccount(undefined)}
          onUpdated={() => {
            setEditAccount(undefined);
            query.reload();
          }}
          onAuthError={onAuthError}
        />
      ) : null}
      {resetAccount ? (
        <PasswordResetDialog
          key={resetAccount.id}
          api={api}
          account={resetAccount}
          canMutate={canMutate}
          onClose={() => setResetAccount(undefined)}
          onAuthError={onAuthError}
        />
      ) : null}
    </>
  );
}

function PatsTab({
  api,
  refreshKey,
  onAuthError,
  permissions,
  renderAction,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  permissions: OpsPermissions;
  renderAction?: OpsViewProps["renderAction"];
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const [status, setStatus] = React.useState("");
  const [accountId, setAccountId] = React.useState("");
  const [createOpen, setCreateOpen] = React.useState(false);
  const [oneTime, setOneTime] = React.useState<{
    titleKey: "access.tokens.patCreatedTitle" | "access.tokens.patRotatedTitle";
    response: PatCreateResponse;
  } | null>(null);
  const [rotatingId, setRotatingId] = React.useState<string | undefined>(undefined);
  const [revokingId, setRevokingId] = React.useState<string | undefined>(undefined);
  const [actionError, setActionError] = React.useState<unknown>(undefined);
  const canManage = permissions.canManageOwnPats;
  const query = usePagedQuery<OpsAdminPatView, Record<string, string | number>>(
    (filters, signal) => api.listPats(filters, signal),
    {
      limit: 50,
      ...(status ? { status } : {}),
      ...(accountId.trim() ? { account_id: accountId.trim() } : {}),
    },
    [api, refreshKey],
    onAuthError,
  );

  const rotate = async (token: OpsAdminPatView) => {
    if (!canManage || rotatingId) return;
    setRotatingId(token.id);
    setActionError(undefined);
    try {
      const response = await api.rotatePat(token.id);
      setOneTime({ titleKey: "access.tokens.patRotatedTitle", response });
      query.reload();
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setRotatingId(undefined);
    }
  };

  const revokeOwn = async (token: OpsAdminPatView) => {
    if (!canManage || revokingId) return;
    setRevokingId(token.id);
    setActionError(undefined);
    try {
      await api.revokeOwnPat(token.id);
      query.reload();
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setRevokingId(undefined);
    }
  };

  return (
    <>
      <OpsPanel
        data-testid="access-pats"
        title={t("access.tab.pats")}
        icon={<KeyRound aria-hidden="true" />}
        bodyClassName="p-0"
        actions={
          <Button
            type="button"
            variant="primary"
            size="xs"
            disabled={!canManage}
            title={!canManage ? t("access.locked.scope") : undefined}
            onClick={() => setCreateOpen(true)}
          >
            <KeyRound aria-hidden="true" className="size-3" />
            {t("access.tokens.createPat")}
          </Button>
        }
      >
        <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
          <label className="flex min-w-32 flex-col gap-1 text-[11px] text-muted">
            {t("access.tokens.status")}
            <Select
              aria-label={t("access.tokens.status")}
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="">{t("common.all")}</option>
              {TOKEN_STATES.map((state) => (
                <option key={state} value={state}>
                  {t(`access.tokens.state.${state}`)}
                </option>
              ))}
            </Select>
          </label>
          <label className="flex min-w-64 flex-1 flex-col gap-1 text-[11px] text-muted">
            {t("access.tokens.account")}
            <Input
              aria-label={t("access.tokens.account")}
              placeholder={t("access.tokens.accountPlaceholder")}
              value={accountId}
              onChange={(event) => setAccountId(event.target.value)}
            />
          </label>
        </div>
        <div className="border-b border-subtle px-2 py-1 text-[11px] text-muted">
          {t("access.tokens.ownAccountNote")}
        </div>
        {actionError ? (
          <div className="border-b border-subtle p-2">
            <ParityError error={actionError} />
          </div>
        ) : null}
        <ErrorOrLoading
          loading={query.loading}
          error={query.error}
          onRetry={query.reload}
          loadingLabel={t("access.loading")}
        >
          {query.items.length === 0 ? (
            <EmptyState message={t("access.tokens.empty")} />
          ) : (
            <>
              <div className="overflow-auto">
                <table data-slot="ops-table" aria-label={t("access.tab.pats")}>
                  <thead>
                    <tr>
                      <th>{t("access.tokens.name")}</th>
                      <th>{t("access.tokens.prefix")}</th>
                      <th>{t("access.tokens.owner")}</th>
                      <th>{t("access.tokens.scopes")}</th>
                      <th>{t("access.tokens.readOnly")}</th>
                      <th>{t("access.tokens.state")}</th>
                      <th>{t("access.tokens.projects")}</th>
                      <th>{t("access.tokens.expires")}</th>
                      <th>{t("access.tokens.lastUsed")}</th>
                      <th>{t("access.tokens.revoked")}</th>
                      <th>{t("access.tokens.created")}</th>
                      <th>{t("common.actions")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {query.items.map((token) => {
                      const own =
                        Boolean(permissions.accountId) && token.account_id === permissions.accountId;
                      const ownActive = own && token.state === "active";
                      return (
                        <tr key={token.id} data-token-id={token.id}>
                          <td>
                            <div className="text-xs font-medium text-primary">{token.name}</div>
                            <div className="font-mono text-[10px] text-muted">{token.id}</div>
                          </td>
                          <td className="font-mono text-[11px]">{token.token_prefix}</td>
                          <td>
                            <div className="text-xs">{token.account_display_name}</div>
                            <div className="text-[10px] text-muted">{token.account_email}</div>
                          </td>
                          <td>
                            <div className="flex flex-wrap gap-1">
                              {token.scopes.map((scope) => (
                                <Badge key={scope} variant="neutral">
                                  {scope}
                                </Badge>
                              ))}
                            </div>
                          </td>
                          <td>
                            <Badge variant={token.read_only ? "warning" : "success"}>
                              {token.read_only
                                ? t("access.tokens.readOnlyYes")
                                : t("access.tokens.readOnlyNo")}
                            </Badge>
                          </td>
                          <td>
                            <StateBadge
                              state={token.state}
                              label={t(`access.tokens.state.${token.state}`)}
                            />
                          </td>
                          <td className="max-w-56 text-[11px]" title={token.project_ids.join(", ")}>
                            {token.projects.length > 0
                              ? token.projects.map((project) => project.name).join(", ")
                              : t("access.tokens.noProjects")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {token.expires_at ? formatDateTime(token.expires_at) : t("common.never")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {token.last_used_at
                              ? formatDateTime(token.last_used_at)
                              : t("common.never")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {token.revoked_at ? formatDateTime(token.revoked_at) : t("common.none")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(token.created_at)}
                          </td>
                          <td>
                            <div className="flex flex-wrap items-center gap-1">
                              {ownActive ? (
                                <>
                                  <Button
                                    type="button"
                                    variant="secondary"
                                    size="xs"
                                    disabled={!canManage || rotatingId === token.id}
                                    title={!canManage ? t("access.locked.scope") : t("access.tokens.rotatePat")}
                                    onClick={() => void rotate(token)}
                                  >
                                    {rotatingId === token.id
                                      ? t("access.tokens.rotating")
                                      : t("access.tokens.rotate")}
                                  </Button>
                                  <Button
                                    type="button"
                                    variant="secondary"
                                    size="xs"
                                    disabled={!canManage || revokingId === token.id}
                                    title={
                                      !canManage
                                        ? t("access.locked.scope")
                                        : t("access.tokens.revokeOwnPat")
                                    }
                                    onClick={() => void revokeOwn(token)}
                                  >
                                    {revokingId === token.id
                                      ? t("access.tokens.revoking")
                                      : t("access.tokens.revokeOwnPat")}
                                  </Button>
                                </>
                              ) : null}
                              {renderAction ? (
                                <OpsActionSlot
                                  target={{
                                    kind: "pat",
                                    id: token.id,
                                    name: token.name,
                                    state: token.state,
                                  }}
                                  canMutate={permissions.canMutate}
                                  renderAction={renderAction}
                                />
                              ) : null}
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
              <LoadMoreRow
                hasMore={query.hasMore}
                loadingMore={query.loadingMore}
                onLoadMore={query.loadMore}
              />
            </>
          )}
        </ErrorOrLoading>
      </OpsPanel>
      {createOpen ? (
        <CreatePatDialog
          api={api}
          onClose={() => setCreateOpen(false)}
          onCreated={(response) => {
            setCreateOpen(false);
            setOneTime({ titleKey: "access.tokens.patCreatedTitle", response });
            query.reload();
          }}
          onAuthError={onAuthError}
        />
      ) : null}
      {oneTime ? (
        <OneTimeSecretDialog
          title={t(oneTime.titleKey)}
          description={`${oneTime.response.pat.name} (${oneTime.response.pat.token_prefix})`}
          fields={[
            {
              label: t("access.tokens.oneTimeTokenLabel"),
              value: oneTime.response.token,
              testId: "one-time-token",
              copyLabel: t("access.copyToken"),
              copyTestId: "copy-one-time-token",
            },
          ]}
          onClose={() => setOneTime(null)}
        />
      ) : null}
    </>
  );
}

function AgentTokensTab({
  api,
  refreshKey,
  onAuthError,
  permissions,
  renderAction,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  permissions: OpsPermissions;
  renderAction?: OpsViewProps["renderAction"];
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const [status, setStatus] = React.useState("");
  const [accountId, setAccountId] = React.useState("");
  const [createOpen, setCreateOpen] = React.useState(false);
  const [oneTime, setOneTime] = React.useState<{
    titleKey: "access.tokens.agentCreatedTitle" | "access.tokens.agentRotatedTitle";
    response: AgentTokenCreateResponse;
  } | null>(null);
  const [rotatingId, setRotatingId] = React.useState<string | undefined>(undefined);
  const [revokingId, setRevokingId] = React.useState<string | undefined>(undefined);
  const [actionError, setActionError] = React.useState<unknown>(undefined);
  const canManage = permissions.canManageAgentTokens;
  const query = usePagedQuery<OpsAdminAgentTokenView, Record<string, string | number>>(
    (filters, signal) => api.listAgentTokens(filters, signal),
    {
      limit: 50,
      ...(status ? { status } : {}),
      ...(accountId.trim() ? { account_id: accountId.trim() } : {}),
    },
    [api, refreshKey],
    onAuthError,
  );

  const rotate = async (token: OpsAdminAgentTokenView) => {
    if (!canManage || token.state !== "active" || rotatingId) return;
    setRotatingId(token.id);
    setActionError(undefined);
    try {
      const response = await api.rotateAgentToken(token.id);
      setOneTime({ titleKey: "access.tokens.agentRotatedTitle", response });
      query.reload();
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setRotatingId(undefined);
    }
  };

  const revoke = async (token: OpsAdminAgentTokenView) => {
    if (!canManage || token.state !== "active" || revokingId) return;
    setRevokingId(token.id);
    setActionError(undefined);
    try {
      await api.revokeAgentTokenAdmin(token.id);
      query.reload();
    } catch (caught) {
      if (onAuthError(caught)) return;
      setActionError(caught);
    } finally {
      setRevokingId(undefined);
    }
  };

  return (
    <>
      <OpsPanel
        data-testid="access-agent-tokens"
        title={t("access.tab.agentTokens")}
        icon={<KeyRound aria-hidden="true" />}
        bodyClassName="p-0"
        actions={
          <Button
            type="button"
            variant="primary"
            size="xs"
            disabled={!canManage}
            title={!canManage ? t("access.locked.scope") : undefined}
            onClick={() => setCreateOpen(true)}
          >
            <KeyRound aria-hidden="true" className="size-3" />
            {t("access.tokens.createAgent")}
          </Button>
        }
      >
        <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
          <label className="flex min-w-32 flex-col gap-1 text-[11px] text-muted">
            {t("access.tokens.status")}
            <Select
              aria-label={t("access.tokens.status")}
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="">{t("common.all")}</option>
              {TOKEN_STATES.map((state) => (
                <option key={state} value={state}>
                  {t(`access.tokens.state.${state}`)}
                </option>
              ))}
            </Select>
          </label>
          <label className="flex min-w-64 flex-1 flex-col gap-1 text-[11px] text-muted">
            {t("access.tokens.account")}
            <Input
              aria-label={t("access.tokens.account")}
              placeholder={t("access.tokens.accountPlaceholder")}
              value={accountId}
              onChange={(event) => setAccountId(event.target.value)}
            />
          </label>
        </div>
        {actionError ? (
          <div className="border-b border-subtle p-2">
            <ParityError error={actionError} />
          </div>
        ) : null}
        <ErrorOrLoading
          loading={query.loading}
          error={query.error}
          onRetry={query.reload}
          loadingLabel={t("access.loading")}
        >
          {query.items.length === 0 ? (
            <EmptyState message={t("access.tokens.empty")} />
          ) : (
            <>
              <div className="overflow-auto">
                <table data-slot="ops-table" aria-label={t("access.tab.agentTokens")}>
                  <thead>
                    <tr>
                      <th>{t("access.tokens.name")}</th>
                      <th>{t("access.tokens.prefix")}</th>
                      <th>{t("access.tokens.creator")}</th>
                      <th>{t("access.tokens.scopes")}</th>
                      <th>{t("access.tokens.worker")}</th>
                      <th>{t("access.tokens.state")}</th>
                      <th>{t("access.tokens.projects")}</th>
                      <th>{t("access.tokens.expires")}</th>
                      <th>{t("access.tokens.lastUsed")}</th>
                      <th>{t("access.tokens.revoked")}</th>
                      <th>{t("access.tokens.created")}</th>
                      <th>{t("common.actions")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {query.items.map((token) => (
                      <tr key={token.id} data-token-id={token.id}>
                        <td>
                          <div className="text-xs font-medium text-primary">{token.name}</div>
                          <div className="font-mono text-[10px] text-muted">{token.id}</div>
                        </td>
                        <td className="font-mono text-[11px]">{token.token_prefix}</td>
                        <td>
                          <div className="text-xs">{token.created_by_display_name}</div>
                          <div className="text-[10px] text-muted">{token.created_by_email}</div>
                        </td>
                        <td>
                          <div className="flex flex-wrap gap-1">
                            {token.scopes.map((scope) => (
                              <Badge key={scope} variant="neutral">
                                {scope}
                              </Badge>
                            ))}
                          </div>
                        </td>
                        <td className="max-w-52 text-[10px]">
                          {token.worker_id ? (
                            <div className="flex flex-col gap-0.5">
                              <Badge variant="brand">{t("access.tokens.workerBound")}</Badge>
                              <span className="font-mono break-all">{token.worker_id}</span>
                            </div>
                          ) : (
                            <span className="text-muted">{t("access.tokens.unbound")}</span>
                          )}
                        </td>
                        <td>
                          <StateBadge
                            state={token.state}
                            label={t(`access.tokens.state.${token.state}`)}
                          />
                        </td>
                        <td className="max-w-56 text-[11px]" title={token.project_ids.join(", ")}>
                          {token.projects.length > 0
                            ? token.projects.map((project) => project.name).join(", ")
                            : t("access.tokens.noProjects")}
                        </td>
                        <td className="whitespace-nowrap text-[11px]">
                          {token.expires_at ? formatDateTime(token.expires_at) : t("common.never")}
                        </td>
                        <td className="whitespace-nowrap text-[11px]">
                          {token.last_used_at
                            ? formatDateTime(token.last_used_at)
                            : t("common.never")}
                        </td>
                        <td className="whitespace-nowrap text-[11px]">
                          {token.revoked_at ? formatDateTime(token.revoked_at) : t("common.none")}
                        </td>
                        <td className="whitespace-nowrap text-[11px]">
                          {formatDateTime(token.created_at)}
                        </td>
                        <td>
                          <div className="flex flex-wrap items-center gap-1">
                            <Button
                              type="button"
                              variant="secondary"
                              size="xs"
                              disabled={
                                !canManage || token.state !== "active" || rotatingId === token.id
                              }
                              title={!canManage ? t("access.locked.scope") : t("access.tokens.rotateAgent")}
                              onClick={() => void rotate(token)}
                            >
                              {rotatingId === token.id
                                ? t("access.tokens.rotating")
                                : t("access.tokens.rotate")}
                            </Button>
                            <Button
                              type="button"
                              variant="secondary"
                              size="xs"
                              disabled={
                                !canManage || token.state !== "active" || revokingId === token.id
                              }
                              title={!canManage ? t("access.locked.scope") : t("access.tokens.revokeAgent")}
                              onClick={() => void revoke(token)}
                            >
                              {revokingId === token.id
                                ? t("access.tokens.revoking")
                                : t("access.tokens.revoke")}
                            </Button>
                            {renderAction ? (
                              <OpsActionSlot
                                target={{
                                  kind: "agent_token",
                                  id: token.id,
                                  name: token.name,
                                  state: token.state,
                                }}
                                canMutate={permissions.canMutate}
                                renderAction={renderAction}
                              />
                            ) : null}
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <LoadMoreRow
                hasMore={query.hasMore}
                loadingMore={query.loadingMore}
                onLoadMore={query.loadMore}
              />
            </>
          )}
        </ErrorOrLoading>
      </OpsPanel>
      {createOpen ? (
        <CreateAgentTokenDialog
          api={api}
          onClose={() => setCreateOpen(false)}
          onCreated={(response) => {
            setCreateOpen(false);
            setOneTime({ titleKey: "access.tokens.agentCreatedTitle", response });
            query.reload();
          }}
          onAuthError={onAuthError}
        />
      ) : null}
      {oneTime ? (
        <OneTimeSecretDialog
          title={t(oneTime.titleKey)}
          description={`${oneTime.response.agent_token.name} (${oneTime.response.agent_token.token_prefix})`}
          fields={[
            {
              label: t("access.tokens.oneTimeTokenLabel"),
              value: oneTime.response.token,
              testId: "one-time-token",
              copyLabel: t("access.copyToken"),
              copyTestId: "copy-one-time-token",
            },
          ]}
          onClose={() => setOneTime(null)}
        />
      ) : null}
    </>
  );
}

function SessionsTab({
  api,
  refreshKey,
  onAuthError,
  canMutate,
  renderAction,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  canMutate: boolean;
  renderAction?: OpsViewProps["renderAction"];
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const [status, setStatus] = React.useState("");
  const [accountId, setAccountId] = React.useState("");
  const query = usePagedQuery<OpsAdminSessionView, Record<string, string | number>>(
    (filters, signal) => api.listSessions(filters, signal),
    {
      limit: 50,
      ...(status ? { status } : {}),
      ...(accountId.trim() ? { account_id: accountId.trim() } : {}),
    },
    [api, refreshKey],
    onAuthError,
  );

  return (
    <OpsPanel
      data-testid="access-sessions"
      title={t("access.tab.sessions")}
      icon={<ShieldCheck aria-hidden="true" />}
      bodyClassName="p-0"
    >
      <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
        <label className="flex min-w-40 flex-col gap-1 text-[11px] text-muted">
          {t("access.sessions.status")}
          <Select
            aria-label={t("access.sessions.status")}
            value={status}
            onChange={(event) => setStatus(event.target.value)}
          >
            <option value="">{t("common.all")}</option>
            {SESSION_STATES.map((state) => (
              <option key={state} value={state}>
                {t(`access.sessions.state.${state}`)}
              </option>
            ))}
          </Select>
        </label>
        <label className="flex min-w-64 flex-1 flex-col gap-1 text-[11px] text-muted">
          {t("access.sessions.account")}
          <Input
            aria-label={t("access.sessions.account")}
            placeholder={t("access.sessions.accountPlaceholder")}
            value={accountId}
            onChange={(event) => setAccountId(event.target.value)}
          />
        </label>
      </div>
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("access.loading")}
      >
        {query.items.length === 0 ? (
          <EmptyState message={t("access.sessions.empty")} />
        ) : (
          <>
            <div className="overflow-auto">
              <table data-slot="ops-table" aria-label={t("access.tab.sessions")}>
                <thead>
                  <tr>
                    <th>{t("access.tab.sessions")}</th>
                    <th>{t("access.sessions.accountLabel")}</th>
                    <th>{t("access.sessions.state")}</th>
                    <th>{t("access.sessions.client")}</th>
                    <th>{t("access.sessions.created")}</th>
                    <th>{t("access.sessions.lastSeen")}</th>
                    <th>{t("access.sessions.expires")}</th>
                    <th>{t("access.sessions.revoked")}</th>
                    {renderAction ? <th>{t("common.actions")}</th> : null}
                  </tr>
                </thead>
                <tbody>
                  {query.items.map((session) => (
                    <tr key={session.id} data-session-id={session.id} data-current={session.current ? "true" : "false"}>
                      <td>
                        <div className="font-mono text-[10px]">{session.id}</div>
                        {session.current ? (
                          <Badge variant="brand">{t("access.sessions.currentBadge")}</Badge>
                        ) : null}
                      </td>
                      <td>
                        <div className="text-xs">{session.account_display_name}</div>
                        <div className="text-[10px] text-muted">{session.account_email}</div>
                        <div className="text-[10px] text-muted">
                          {t(`access.role.${session.account_global_role}`)} ·{" "}
                          {t(`access.status.${session.account_status}`)}
                        </div>
                      </td>
                      <td>
                        <StateBadge
                          state={
                            session.state === "active"
                              ? "active"
                              : session.state === "idle_expired"
                                ? "warning"
                                : "revoked"
                          }
                          label={t(`access.sessions.state.${session.state}`)}
                        />
                      </td>
                      <td className="max-w-64">
                        <div className="truncate font-mono text-[10px] text-secondary">
                          {session.ip_address ?? t("common.none")}
                        </div>
                        <div
                          className="truncate text-[10px] text-muted"
                          title={session.user_agent ?? undefined}
                        >
                          {session.user_agent ?? t("common.none")}
                        </div>
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(session.created_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(session.last_seen_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(session.expires_at)}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {session.revoked_at ? formatDateTime(session.revoked_at) : t("common.none")}
                      </td>
                      {renderAction ? (
                        <td>
                          <OpsActionSlot
                            target={{
                              kind: "session",
                              id: session.id,
                              accountEmail: session.account_email,
                              current: session.current,
                            }}
                            canMutate={canMutate}
                            renderAction={renderAction}
                          />
                        </td>
                      ) : null}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <LoadMoreRow
              hasMore={query.hasMore}
              loadingMore={query.loadingMore}
              onLoadMore={query.loadMore}
            />
          </>
        )}
      </ErrorOrLoading>
    </OpsPanel>
  );
}

function AuditTab({
  api,
  refreshKey,
  onAuthError,
}: {
  api: OpsViewProps["api"];
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const [action, setAction] = React.useState("");
  const [outcome, setOutcome] = React.useState("");
  const [accountId, setAccountId] = React.useState("");
  const [projectId, setProjectId] = React.useState("");
  const [createdAfter, setCreatedAfter] = React.useState("");
  const [createdBefore, setCreatedBefore] = React.useState("");
  const [expandedId, setExpandedId] = React.useState<string | undefined>(undefined);
  const query = usePagedQuery<OpsAdminAuditEventView, Record<string, string | number>>(
    (filters, signal) => api.listAuditEvents(filters, signal),
    {
      limit: 50,
      ...(action.trim() ? { action: action.trim() } : {}),
      ...(outcome ? { outcome } : {}),
      ...(accountId.trim() ? { account_id: accountId.trim() } : {}),
      ...(projectId.trim() ? { project_id: projectId.trim() } : {}),
      ...(createdAfter.trim() ? { created_after: createdAfter.trim() } : {}),
      ...(createdBefore.trim() ? { created_before: createdBefore.trim() } : {}),
    },
    [api, refreshKey],
    onAuthError,
  );

  return (
    <OpsPanel
      data-testid="access-audit"
      title={t("access.tab.audit")}
      icon={<ShieldCheck aria-hidden="true" />}
      bodyClassName="p-0"
    >
      <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
        <label className="flex min-w-44 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.action")}
          <Input
            aria-label={t("access.audit.action")}
            placeholder={t("access.audit.actionPlaceholder")}
            value={action}
            onChange={(event) => setAction(event.target.value)}
          />
        </label>
        <label className="flex min-w-32 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.outcome")}
          <Select
            aria-label={t("access.audit.outcome")}
            value={outcome}
            onChange={(event) => setOutcome(event.target.value)}
          >
            <option value="">{t("common.all")}</option>
            {AUDIT_OUTCOMES.map((value) => (
              <option key={value} value={value}>
                {t(`access.audit.outcome.${value}`)}
              </option>
            ))}
          </Select>
        </label>
        <label className="flex min-w-52 flex-1 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.account")}
          <Input
            aria-label={t("access.audit.account")}
            value={accountId}
            onChange={(event) => setAccountId(event.target.value)}
          />
        </label>
        <label className="flex min-w-52 flex-1 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.project")}
          <Input
            aria-label={t("access.audit.project")}
            value={projectId}
            onChange={(event) => setProjectId(event.target.value)}
          />
        </label>
        <label className="flex min-w-52 flex-1 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.createdAfter")}
          <Input
            aria-label={t("access.audit.createdAfter")}
            placeholder="2026-12-15T00:00:00.000Z"
            value={createdAfter}
            onChange={(event) => setCreatedAfter(event.target.value)}
          />
        </label>
        <label className="flex min-w-52 flex-1 flex-col gap-1 text-[11px] text-muted">
          {t("access.audit.createdBefore")}
          <Input
            aria-label={t("access.audit.createdBefore")}
            placeholder="2026-12-16T00:00:00.000Z"
            value={createdBefore}
            onChange={(event) => setCreatedBefore(event.target.value)}
          />
        </label>
      </div>
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("access.loading")}
      >
        {query.items.length === 0 ? (
          <EmptyState message={t("access.audit.empty")} />
        ) : (
          <>
            <div className="overflow-auto">
              <table data-slot="ops-table" aria-label={t("access.tab.audit")}>
                <thead>
                  <tr>
                    <th>{t("access.audit.seq")}</th>
                    <th>{t("access.audit.time")}</th>
                    <th>{t("access.audit.actor")}</th>
                    <th>{t("access.audit.action")}</th>
                    <th>{t("access.audit.outcome")}</th>
                    <th>{t("access.audit.target")}</th>
                    <th>{t("access.audit.project")}</th>
                    <th>{t("access.audit.requestId")}</th>
                    <th>{t("common.details")}</th>
                  </tr>
                </thead>
                <tbody>
                  {query.items.map((event) => {
                    const expanded = expandedId === event.id;
                    return (
                      <React.Fragment key={event.id}>
                        <tr data-audit-id={event.id}>
                          <td className="font-mono text-[11px]">{event.seq}</td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(event.created_at)}
                          </td>
                          <td className="text-[11px]">
                            <div>{t(`access.audit.actor.${event.actor_type}`)}</div>
                            <div className="font-mono text-[10px] text-muted">
                              {event.account_id ?? event.actor_id ?? event.actor_token_id ?? t("common.none")}
                            </div>
                          </td>
                          <td className="font-mono text-[11px]">{event.action}</td>
                          <td>
                            <StateBadge
                              state={event.outcome}
                              label={t(`access.audit.outcome.${event.outcome}`)}
                            />
                          </td>
                          <td className="font-mono text-[10px]">
                            {event.target ? `${event.target.kind}:${event.target.id}` : t("common.none")}
                          </td>
                          <td className="font-mono text-[10px] text-muted">
                            {event.project_id ?? t("common.none")}
                          </td>
                          <td className="font-mono text-[10px] text-muted">
                            {event.request_id ?? t("common.none")}
                          </td>
                          <td>
                            <Button
                              variant="ghost"
                              size="xs"
                              aria-expanded={expanded}
                              aria-label={`${t("access.audit.openDetail")}: #${event.seq}`}
                              onClick={() => setExpandedId(expanded ? undefined : event.id)}
                            >
                              <ChevronRight
                                aria-hidden="true"
                                className={expanded ? "size-3 rotate-90" : "size-3"}
                              />
                              {t("common.details")}
                            </Button>
                          </td>
                        </tr>
                        {expanded ? (
                          <tr data-testid={`audit-detail-${event.id}`}>
                            <td colSpan={9} className="bg-panel">
                              <pre
                                tabIndex={0}
                                className="m-0 max-h-64 overflow-auto whitespace-pre-wrap rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                              >
                                {JSON.stringify(
                                  {
                                    action: event.action,
                                    outcome: event.outcome,
                                    actor_type: event.actor_type,
                                    actor_id: event.actor_id,
                                    account_id: event.account_id,
                                    actor_token_id: event.actor_token_id,
                                    project_id: event.project_id,
                                    target: event.target,
                                    request_id: event.request_id,
                                    ip_address: event.ip_address,
                                    user_agent: event.user_agent,
                                    metadata: event.metadata,
                                  },
                                  null,
                                  2,
                                )}
                              </pre>
                            </td>
                          </tr>
                        ) : null}
                      </React.Fragment>
                    );
                  })}
                </tbody>
              </table>
            </div>
            <LoadMoreRow
              hasMore={query.hasMore}
              loadingMore={query.loadingMore}
              onLoadMore={query.loadMore}
            />
          </>
        )}
      </ErrorOrLoading>
    </OpsPanel>
  );
}

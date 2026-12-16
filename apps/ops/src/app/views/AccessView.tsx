import * as React from "react";
import { ChevronRight, KeyRound, ShieldCheck, Users } from "lucide-react";
import { Badge, Button, Input, Select, Tabs, TabsContent, TabsList, TabsTrigger } from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import { usePagedQuery } from "../../lib/use-paged-query";
import { OpsActionSlot } from "../../features/action-slot";
import type {
  OpsAdminAccountView,
  OpsAdminAgentTokenView,
  OpsAdminAuditEventView,
  OpsAdminPatView,
  OpsAdminSessionView,
} from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  OpsPanel,
  StateBadge,
} from "../components";

export type AccessTab = "accounts" | "pats" | "agentTokens" | "sessions" | "audit";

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
  initialTab = "accounts",
}: OpsViewProps & { initialTab?: AccessTab }) {
  const { t } = useOpsI18n();
  const [tab, setTab] = React.useState<AccessTab>(initialTab);
  React.useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  return (
    <div data-testid="ops-access" className="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden p-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("access.title")}</h1>
        <span className="text-[11px] text-muted">{t("access.audit.noSecrets")}</span>
      </div>
      <Tabs value={tab} onValueChange={(value) => setTab(value as AccessTab)} className="flex min-h-0 flex-1 flex-col gap-2">
        <TabsList aria-label={t("access.tabAria")}>
          <TabsTrigger value="accounts">{t("access.tab.accounts")}</TabsTrigger>
          <TabsTrigger value="pats">{t("access.tab.pats")}</TabsTrigger>
          <TabsTrigger value="agentTokens">{t("access.tab.agentTokens")}</TabsTrigger>
          <TabsTrigger value="sessions">{t("access.tab.sessions")}</TabsTrigger>
          <TabsTrigger value="audit">{t("access.tab.audit")}</TabsTrigger>
        </TabsList>
        <TabsContent value="accounts" className="min-h-0 flex-1">
          <AccountsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            canMutate={permissions.canMutate}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="pats" className="min-h-0 flex-1">
          <PatsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            canMutate={permissions.canMutate}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="agentTokens" className="min-h-0 flex-1">
          <AgentTokensTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            canMutate={permissions.canMutate}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="sessions" className="min-h-0 flex-1">
          <SessionsTab
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            canMutate={permissions.canMutate}
            renderAction={renderAction}
          />
        </TabsContent>
        <TabsContent value="audit" className="min-h-0 flex-1">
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
  const [q, setQ] = React.useState("");
  const [status, setStatus] = React.useState("");
  const [globalRole, setGlobalRole] = React.useState("");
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

  return (
    <OpsPanel
      data-testid="access-accounts"
      title={t("access.tab.accounts")}
      icon={<Users aria-hidden="true" />}
      bodyClassName="p-0"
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
                    {renderAction ? <th>{t("common.actions")}</th> : null}
                  </tr>
                </thead>
                <tbody>
                  {query.items.map((account) => (
                    <tr key={account.id}>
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
                      {renderAction ? (
                        <td>
                          <OpsActionSlot
                            target={{
                              kind: "account",
                              id: account.id,
                              email: account.email,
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

function PatsTab({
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

  return (
    <OpsPanel
      data-testid="access-pats"
      title={t("access.tab.pats")}
      icon={<KeyRound aria-hidden="true" />}
      bodyClassName="p-0"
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
                    {renderAction ? <th>{t("common.actions")}</th> : null}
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
                        {token.last_used_at ? formatDateTime(token.last_used_at) : t("common.never")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {token.revoked_at ? formatDateTime(token.revoked_at) : t("common.none")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(token.created_at)}
                      </td>
                      {renderAction ? (
                        <td>
                          <OpsActionSlot
                            target={{
                              kind: "pat",
                              id: token.id,
                              name: token.name,
                              state: token.state,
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

function AgentTokensTab({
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

  return (
    <OpsPanel
      data-testid="access-agent-tokens"
      title={t("access.tab.agentTokens")}
      icon={<KeyRound aria-hidden="true" />}
      bodyClassName="p-0"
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
                    {renderAction ? <th>{t("common.actions")}</th> : null}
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
                      <td className="font-mono text-[10px]">{token.worker_id ?? t("common.none")}</td>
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
                        {token.last_used_at ? formatDateTime(token.last_used_at) : t("common.never")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {token.revoked_at ? formatDateTime(token.revoked_at) : t("common.none")}
                      </td>
                      <td className="whitespace-nowrap text-[11px]">
                        {formatDateTime(token.created_at)}
                      </td>
                      {renderAction ? (
                        <td>
                          <OpsActionSlot
                            target={{
                              kind: "agent_token",
                              id: token.id,
                              name: token.name,
                              state: token.state,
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

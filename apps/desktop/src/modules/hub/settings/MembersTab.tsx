import * as React from "react";
import { Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  Input,
  Select,
} from "@atrium/ui";
import type { HubMessageKey } from "../catalog";
import { localizedError } from "../errors";
import { useHubI18n } from "../i18n";
import type { HubApi, MembershipView, ProjectRole } from "../types";

const PROJECT_ROLES: ProjectRole[] = ["manager", "member", "viewer", "tester"];
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export interface MembersTabProps {
  api: HubApi;
  projectId: string;
  canManage: boolean;
}

export function MembersTab({ api, projectId, canManage }: MembersTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [members, setMembers] = React.useState<MembershipView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);
  const [accountId, setAccountId] = React.useState("");
  const [role, setRole] = React.useState<ProjectRole>("member");
  const [addError, setAddError] = React.useState<string | null>(null);
  const [removeTarget, setRemoveTarget] = React.useState<MembershipView | null>(null);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .listMemberships(projectId)
      .then((items) => {
        if (cancelled) return;
        setMembers(items);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setError(caught);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setNotice(null);
    setActionError(null);
  }, [projectId]);

  const handleAdd = () => {
    if (!canManage || pending) return;
    const trimmed = accountId.trim();
    if (!trimmed) {
      setAddError(t("members.accountRequired"));
      return;
    }
    if (!UUID_RE.test(trimmed)) {
      setAddError(t("members.accountInvalid"));
      return;
    }
    setAddError(null);
    setPending("add");
    setActionError(null);
    setNotice(null);
    api
      .addMembership(projectId, { account_id: trimmed, role })
      .then((created) => {
        setMembers((previous) => [created, ...previous]);
        setAccountId("");
        setRole("member");
        setNotice("members.added");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleUpdateRole = (member: MembershipView, nextRole: ProjectRole) => {
    if (!canManage || pending || member.role === nextRole) return;
    setPending(`role-${member.account_id}`);
    setActionError(null);
    setNotice(null);
    api
      .updateMembership(projectId, member.account_id, nextRole)
      .then((updated) => {
        setMembers((previous) =>
          previous.map((item) =>
            item.account_id === updated.account_id ? updated : item,
          ),
        );
        setNotice("members.updated");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleRemove = () => {
    if (!removeTarget || pending) return;
    const target = removeTarget;
    setRemoveTarget(null);
    setPending(`remove-${target.account_id}`);
    setActionError(null);
    setNotice(null);
    api
      .removeMembership(projectId, target.account_id)
      .then(() => {
        setMembers((previous) =>
          previous.filter((item) => item.account_id !== target.account_id),
        );
        setNotice("members.removed");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const memberLabel = (member: MembershipView) =>
    member.account?.display_name ?? member.account?.email ?? member.account_id;

  return (
    <div data-settings-tab="members" className="grid gap-3">
      {!canManage ? (
        <p className="rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
          {t("settings.managerOnly")}
        </p>
      ) : null}
      {notice ? (
        <p
          role="status"
          data-settings-notice={notice}
          className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
        >
          {t(notice)}
        </p>
      ) : null}
      {actionError ? (
        <p
          role="alert"
          className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, actionError)}
        </p>
      ) : null}
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
          {t("members.title")}
        </h3>
        <Badge variant="outline" data-member-count={members.length}>
          {i18n.formatNumber(members.length)}
        </Badge>
        <Button
          variant="ghost"
          size="xs"
          className="ml-auto"
          onClick={() => setReloadKey((key) => key + 1)}
          disabled={loading}
        >
          <RefreshCw className="size-3" aria-hidden="true" />
          {t("common.refresh")}
        </Button>
      </div>

      {canManage ? (
        <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-[1fr_auto_auto] sm:items-end">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-member-account">
            {t("members.accountId")}
            <Input
              id="hub-member-account"
              value={accountId}
              onChange={(event) => setAccountId(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-member-role">
            {t("members.role")}
            <Select
              id="hub-member-role"
              value={role}
              onChange={(event) => setRole(event.target.value as ProjectRole)}
            >
              {PROJECT_ROLES.map((item) => (
                <option key={item} value={item}>
                  {t(`members.role.${item}`)}
                </option>
              ))}
            </Select>
          </label>
          <Button
            variant="primary"
            size="sm"
            onClick={handleAdd}
            disabled={pending !== null}
            data-members-add="true"
          >
            <Plus className="size-3" aria-hidden="true" />
            {pending === "add" ? t("common.working") : t("members.add")}
          </Button>
          {addError ? (
            <p role="alert" className="text-xs text-danger sm:col-span-3">
              {addError}
            </p>
          ) : null}
        </div>
      ) : null}

      {loading && members.length === 0 ? (
        <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
          {t("settings.loading")}
        </p>
      ) : null}
      {error ? (
        <p role="alert" className="rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
          {localizedError(i18n, error)}
        </p>
      ) : null}
      {!loading && !error && members.length === 0 ? (
        <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
          {t("members.empty")}
        </p>
      ) : null}
      {members.length > 0 ? (
        <ul className="grid gap-2" role="list" aria-label={t("members.title")}>
          {members.map((member) => (
            <li
              key={member.account_id}
              data-member-account={member.account_id}
              data-member-role={member.role}
              className="flex flex-wrap items-center gap-2 rounded-md border border-subtle bg-panel p-2 text-xs"
            >
              <div className="min-w-0 flex-1">
                <p className="truncate font-medium text-primary">{memberLabel(member)}</p>
                <p className="truncate font-mono text-[10px] text-muted">
                  {member.account?.email ?? member.account_id}
                </p>
              </div>
              {canManage ? (
                <>
                  <Select
                    aria-label={t("members.roleFor", { name: memberLabel(member) })}
                    value={member.role}
                    disabled={pending !== null}
                    onChange={(event) =>
                      handleUpdateRole(member, event.target.value as ProjectRole)
                    }
                    wrapperClassName="w-32"
                  >
                    {PROJECT_ROLES.map((item) => (
                      <option key={item} value={item}>
                        {t(`members.role.${item}`)}
                      </option>
                    ))}
                  </Select>
                  <Button
                    variant="ghost"
                    size="xs"
                    className="text-danger"
                    onClick={() => setRemoveTarget(member)}
                    disabled={pending !== null}
                    data-member-remove="true"
                  >
                    <Trash2 className="size-3" aria-hidden="true" />
                    {t("members.remove")}
                  </Button>
                </>
              ) : (
                <Badge variant="outline">{t(`members.role.${member.role}`)}</Badge>
              )}
            </li>
          ))}
        </ul>
      ) : null}

      <ConfirmDialog
        open={removeTarget !== null}
        onOpenChange={(open) => {
          if (!open) setRemoveTarget(null);
        }}
        title={t("members.removeTitle")}
        description={
          removeTarget
            ? `${memberLabel(removeTarget)} — ${t("members.removeDesc")}`
            : undefined
        }
        consequences={[t("members.removeConsequence1"), t("members.removeConsequence2")]}
        confirmLabel={t("members.remove")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending !== null}
        onConfirm={handleRemove}
      />
    </div>
  );
}

import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import {
  Archive,
  BookOpen,
  Clock,
  GitCompare,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Power,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  XCircle,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  Textarea,
} from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubPermissions } from "./permissions";
import type {
  HubApi,
  KnowledgeDocumentView,
  KnowledgeHistoryView,
  KnowledgeLifecycleAction,
  KnowledgeScope,
  KnowledgeSearchQuery,
  KnowledgeStatus,
  KnowledgeVersionCompareView,
  UpdateKnowledgeInput,
} from "./types";

export interface KnowledgePanelProps {
  api: HubApi;
  projectId: string;
  permissions: HubPermissions;
  currentAccountId?: string;
}

interface DecisionState {
  kind: "approve" | "reject";
  doc: KnowledgeDocumentView;
}

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

interface KnowledgeFilters {
  q: string;
  status: string;
  scope: "" | KnowledgeScope;
  roleKey: string;
  pinned: boolean;
  archived: boolean;
  reviewAfter: string;
}

const DEFAULT_FILTERS: KnowledgeFilters = {
  q: "",
  status: "",
  scope: "",
  roleKey: "",
  pinned: false,
  archived: false,
  reviewAfter: "",
};

const roleKeys = ["orchestrator", "designer", "programmer", "reviewer", "qa"] as const;

const statusBadgeVariant: Record<
  KnowledgeStatus,
  "success" | "warning" | "neutral" | "danger"
> = {
  active: "success",
  proposed: "warning",
  superseded: "neutral",
  rejected: "danger",
};

function isDefaultFilters(filters: KnowledgeFilters): boolean {
  return (
    !filters.q.trim() &&
    !filters.status &&
    !filters.scope &&
    !filters.roleKey &&
    !filters.pinned &&
    !filters.archived &&
    !filters.reviewAfter
  );
}

function toReviewAfterIso(value: string): string | undefined {
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  if (/^\d{4}-\d{2}-\d{2}$/.test(trimmed)) return `${trimmed}T23:59:59.999Z`;
  const parsed = Date.parse(trimmed);
  return Number.isNaN(parsed) ? trimmed : new Date(parsed).toISOString();
}

function formatValue(value: unknown): string {
  if (value === null || value === undefined) return "—";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

export function KnowledgePanel({
  api,
  projectId,
  permissions,
  currentAccountId,
}: KnowledgePanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [active, setActive] = React.useState<KnowledgeDocumentView[]>([]);
  const [proposed, setProposed] = React.useState<KnowledgeDocumentView[]>([]);
  const [other, setOther] = React.useState<KnowledgeDocumentView[]>([]);
  const teams = useQuery({
    queryKey: [...queryKeys.knowledge(projectId), "teams", currentAccountId],
    queryFn: () => api.listTeams(projectId),
    enabled: [active, proposed, other].some((docs) => docs.some((doc) => doc.team_id)),
    retry: false,
  });
  const teamNames = React.useMemo(
    () => new Map(teams.data?.map((team) => [team.id, team.name])),
    [teams.data],
  );
  const teamLabel = (doc: KnowledgeDocumentView) => doc.team_id
    ? `${t("roles.team")}: ${teamNames.get(doc.team_id) ?? doc.team_id}`
    : t("roles.filterAllTeams");
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [title, setTitle] = React.useState("");
  const [summary, setSummary] = React.useState("");
  const [body, setBody] = React.useState("");
  const [scope, setScope] = React.useState<KnowledgeScope>("project");
  const [roleKey, setRoleKey] = React.useState("programmer");
  const [decision, setDecision] = React.useState<DecisionState | null>(null);
  const [decisionNote, setDecisionNote] = React.useState("");

  const [filters, setFilters] = React.useState<KnowledgeFilters>(DEFAULT_FILTERS);
  const [appliedFilters, setAppliedFilters] = React.useState<KnowledgeFilters>(DEFAULT_FILTERS);

  const [editing, setEditing] = React.useState<KnowledgeDocumentView | null>(null);
  const [editTitle, setEditTitle] = React.useState("");
  const [editSummary, setEditSummary] = React.useState("");
  const [editBody, setEditBody] = React.useState("");
  const [editTags, setEditTags] = React.useState("");
  const [editScope, setEditScope] = React.useState<KnowledgeScope>("project");
  const [editRoleKey, setEditRoleKey] = React.useState("programmer");
  const [editReviewAfter, setEditReviewAfter] = React.useState("");
  const [editError, setEditError] = React.useState<string | null>(null);

  const [superseding, setSuperseding] = React.useState<KnowledgeDocumentView | null>(null);
  const revisingRule = superseding?.stable_key?.startsWith("goal-rule-") === true;
  const [supersedeTitle, setSupersedeTitle] = React.useState("");
  const [supersedeSummary, setSupersedeSummary] = React.useState("");
  const [supersedeBody, setSupersedeBody] = React.useState("");
  const [supersedeNote, setSupersedeNote] = React.useState("");
  const [supersedeError, setSupersedeError] = React.useState<string | null>(null);

  const [historyDoc, setHistoryDoc] = React.useState<KnowledgeDocumentView | null>(null);
  const [historyData, setHistoryData] = React.useState<KnowledgeHistoryView | null>(null);
  const [historyLoading, setHistoryLoading] = React.useState(false);
  const [historyError, setHistoryError] = React.useState<unknown>(null);

  const [compareDoc, setCompareDoc] = React.useState<KnowledgeDocumentView | null>(null);
  const [compareData, setCompareData] = React.useState<KnowledgeVersionCompareView | null>(null);
  const [compareLoading, setCompareLoading] = React.useState(false);
  const [compareError, setCompareError] = React.useState<unknown>(null);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    const load = isDefaultFilters(appliedFilters)
      ? api.listKnowledge(projectId, ["active", "proposed"])
      : api.searchKnowledge(projectId, buildSearchQuery(appliedFilters));
    load
      .then((items) => {
        if (cancelled) return;
        // Strict split by status: a Proposed row is never rendered as Active.
        setActive(items.filter((item) => item.status === "active"));
        setProposed(items.filter((item) => item.status === "proposed"));
        setOther(
          items.filter((item) => item.status !== "active" && item.status !== "proposed"),
        );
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
  }, [api, projectId, reloadKey, appliedFilters]);

  React.useEffect(() => {
    setActive([]);
    setProposed([]);
    setOther([]);
    setNotice(null);
    setActionError(null);
    setFilters(DEFAULT_FILTERS);
    setAppliedFilters(DEFAULT_FILTERS);
  }, [projectId]);

  const upsertDoc = (updated: KnowledgeDocumentView) => {
    const keep = (items: KnowledgeDocumentView[]) =>
      items.filter((item) => item.id !== updated.id &&
        !(updated.status === "active" && item.id === updated.supersedes_id));
    setActive((previous) =>
      updated.status === "active" ? [updated, ...keep(previous)] : keep(previous),
    );
    setProposed((previous) =>
      updated.status === "proposed" ? [updated, ...keep(previous)] : keep(previous),
    );
    setOther((previous) =>
      updated.status === "rejected" || updated.status === "superseded"
        ? [updated, ...keep(previous)]
        : keep(previous),
    );
  };

  const handlePropose = () => {
    if (!title.trim() || !body.trim() || !permissions.canProposeKnowledge) return;
    setPending("propose");
    setActionError(null);
    api
      .proposeKnowledge(projectId, {
        title: title.trim(),
        body: body.trim(),
        scope,
        ...(summary.trim() ? { summary: summary.trim() } : {}),
        ...(scope === "role" ? { role_key: roleKey } : {}),
      })
      .then((created) => {
        // Always land in Proposed, never Active, regardless of server status field.
        if (created.status === "proposed") {
          setProposed((previous) => [created, ...previous]);
        } else if (created.status === "active") {
          // Defensive: server responses are authoritative, but never render it as active from
          // the proposal flow.
          setProposed((previous) => [
            { ...created, status: "proposed" },
            ...previous,
          ]);
        }
        setTitle("");
        setSummary("");
        setBody("");
        setNotice({ key: "knowledge.proposeDone" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleDecision = () => {
    if (!decision) return;
    const { kind, doc } = decision;
    setPending(kind);
    setActionError(null);
    const note = decisionNote.trim();
    const request =
      kind === "approve"
        ? api.approveKnowledge(projectId, doc.id, doc.revision, note || undefined)
        : api.rejectKnowledge(projectId, doc.id, doc.revision, note || undefined);
    request
      .then((updated) => {
        if (kind === "approve" && doc.status === "proposed" && updated.status !== "active") {
          // If server returned a non-active status, never move it into Active.
          upsertDoc({ ...updated, status: "proposed" });
        } else {
          upsertDoc(updated);
        }
        setDecision(null);
        setDecisionNote("");
        setNotice({ key: kind === "approve" ? "knowledge.approveDone" : "knowledge.rejectDone" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const openEdit = (doc: KnowledgeDocumentView) => {
    setEditing(doc);
    setEditTitle(doc.title);
    setEditSummary(doc.summary ?? "");
    setEditBody(doc.body);
    setEditTags((doc.tags ?? []).join(", "));
    setEditScope(doc.scope);
    setEditRoleKey(doc.role_key ?? "programmer");
    setEditReviewAfter(doc.review_after ? doc.review_after.slice(0, 10) : "");
    setEditError(null);
  };

  const handleSaveEdit = () => {
    if (!editing || pending) return;
    if (!editTitle.trim() || !editBody.trim()) {
      setEditError(t("common.error.validation"));
      return;
    }
    if (!permissions.canProposeKnowledge && !permissions.canApproveKnowledge) return;
    setEditError(null);
    setPending("edit");
    setActionError(null);
    setNotice(null);
    const input: UpdateKnowledgeInput = {
      title: editTitle.trim(),
      summary: editSummary.trim() ? editSummary.trim() : null,
      body: editBody.trim(),
      tags: editTags
        .split(",")
        .map((tag) => tag.trim())
        .filter(Boolean),
      scope: editScope,
      role_key: editScope === "role" ? editRoleKey : null,
      review_after: editReviewAfter ? `${editReviewAfter}T00:00:00.000Z` : null,
      expected_revision: editing.revision,
    };
    api
      .updateKnowledge(projectId, editing.id, input)
      .then((updated) => {
        let safe = updated;
        if (editing.status === "proposed" && updated.status !== "proposed") {
          // Editing a proposal must never activate it.
          safe = { ...updated, status: "proposed" };
        }
        upsertDoc(safe);
        setEditing(null);
        setNotice({ key: "knowledge.editSaved" });
      })
      .catch((caught: unknown) => setEditError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const runLifecycle = (
    doc: KnowledgeDocumentView,
    action: KnowledgeLifecycleAction,
    doneKey: HubMessageKey,
  ) => {
    if (!permissions.canApproveKnowledge || pending) return;
    setPending(`${action}-${doc.id}`);
    setActionError(null);
    setNotice(null);
    api
      .knowledgeLifecycleAction(projectId, doc.id, action, doc.revision)
      .then((updated) => {
        upsertDoc(updated);
        setNotice({ key: doneKey });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const openSupersede = (doc: KnowledgeDocumentView) => {
    setSuperseding(doc);
    setSupersedeTitle(doc.title);
    setSupersedeSummary(doc.summary ?? "");
    setSupersedeBody(doc.body);
    setSupersedeNote("");
    setSupersedeError(null);
  };

  const handleSupersede = () => {
    if (!superseding || pending) return;
    if (!supersedeTitle.trim() || !supersedeBody.trim()) {
      setSupersedeError(t("common.error.validation"));
      return;
    }
    if (revisingRule && new TextEncoder().encode(supersedeBody.trim()).length > 1200) {
      setSupersedeError(t("knowledge.ruleTooLong"));
      return;
    }
    setSupersedeError(null);
    setPending("supersede");
    setActionError(null);
    setNotice(null);
    api
      .supersedeKnowledge(projectId, superseding.id, {
        ...(!revisingRule ? {
          title: supersedeTitle.trim(),
          summary: supersedeSummary.trim() || null,
        } : {}),
        body: supersedeBody.trim(),
        ...(supersedeNote.trim() ? { note: supersedeNote.trim() } : {}),
      })
      .then((created) => {
        // Supersede creates a Proposed revision; never render it as active.
        const safe: KnowledgeDocumentView =
          created.status === "proposed" ? created : { ...created, status: "proposed" };
        setProposed((previous) => [safe, ...previous.filter((item) => item.id !== safe.id)]);
        setSuperseding(null);
        setNotice({ key: "knowledge.supersedeDone" });
      })
      .catch((caught: unknown) => setSupersedeError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const openHistory = (doc: KnowledgeDocumentView) => {
    setHistoryDoc(doc);
    setHistoryData(null);
    setHistoryError(null);
    setHistoryLoading(true);
    api
      .getKnowledgeHistory(projectId, doc.id)
      .then((data) => setHistoryData(data))
      .catch((caught: unknown) => setHistoryError(caught))
      .finally(() => setHistoryLoading(false));
  };

  const openCompare = (doc: KnowledgeDocumentView) => {
    setCompareDoc(doc);
    setCompareData(null);
    setCompareError(null);
    setCompareLoading(true);
    api
      .compareKnowledge(projectId, doc.id)
      .then((data) => setCompareData(data))
      .catch((caught: unknown) => setCompareError(caught))
      .finally(() => setCompareLoading(false));
  };

  const applyFilters = () => {
    setAppliedFilters({ ...filters });
  };

  const clearFilters = () => {
    setFilters(DEFAULT_FILTERS);
    setAppliedFilters({ ...DEFAULT_FILTERS });
  };

  const canPropose = permissions.canProposeKnowledge;
  const canApprove = permissions.canApproveKnowledge;
  const canCurate = permissions.canApproveKnowledge;

  const renderActions = (doc: KnowledgeDocumentView) => {
    const canEdit = !doc.stable_key?.startsWith("goal-rule-") && (
      doc.status === "proposed"
        ? canPropose &&
          (canApprove || (currentAccountId !== undefined && doc.created_by === currentAccountId))
        : doc.status === "active" && canApprove);
    if (!canEdit && !canCurate) {
      return (
        <div className="mt-1.5 flex flex-wrap gap-1.5">
          <Button
            variant="ghost"
            size="xs"
            data-knowledge-history={doc.id}
            onClick={() => openHistory(doc)}
          >
            <Clock className="size-3" aria-hidden="true" />
            {t("knowledge.history")}
          </Button>
          <Button
            variant="ghost"
            size="xs"
            data-knowledge-compare={doc.id}
            onClick={() => openCompare(doc)}
          >
            <GitCompare className="size-3" aria-hidden="true" />
            {t("knowledge.compare")}
          </Button>
        </div>
      );
    }
    const archived = Boolean(doc.archived_at);
    const disabled = Boolean(doc.disabled_at);
    return (
      <div className="mt-1.5 flex flex-wrap gap-1.5">
        {canEdit ? (
          <Button
            variant="secondary"
            size="xs"
            data-knowledge-edit={doc.id}
            disabled={pending !== null}
            onClick={() => openEdit(doc)}
          >
            <Pencil className="size-3" aria-hidden="true" />
            {t("knowledge.edit")}
          </Button>
        ) : null}
        {canCurate ? (
          <>
            <Button
              variant="secondary"
              size="xs"
              data-knowledge-pin={doc.id}
              disabled={pending !== null}
              onClick={() =>
                runLifecycle(
                  doc,
                  doc.pinned ? "unpin" : "pin",
                  doc.pinned ? "knowledge.unpinnedDone" : "knowledge.pinnedDone",
                )
              }
            >
              {doc.pinned ? (
                <PinOff className="size-3" aria-hidden="true" />
              ) : (
                <Pin className="size-3" aria-hidden="true" />
              )}
              {doc.pinned ? t("knowledge.unpin") : t("knowledge.pin")}
            </Button>
            <Button
              variant="secondary"
              size="xs"
              data-knowledge-toggle-disabled={doc.id}
              disabled={pending !== null}
              onClick={() =>
                runLifecycle(
                  doc,
                  disabled ? "enable" : "disable",
                  disabled ? "knowledge.enabledDone" : "knowledge.disabledDone",
                )
              }
            >
              <Power className="size-3" aria-hidden="true" />
              {disabled ? t("knowledge.enable") : t("knowledge.disable")}
            </Button>
            <Button
              variant="secondary"
              size="xs"
              data-knowledge-archive={doc.id}
              disabled={pending !== null}
              onClick={() =>
                runLifecycle(
                  doc,
                  archived ? "restore" : "archive",
                  archived ? "knowledge.restoredDone" : "knowledge.archivedDone",
                )
              }
            >
              {archived ? (
                <RotateCcw className="size-3" aria-hidden="true" />
              ) : (
                <Archive className="size-3" aria-hidden="true" />
              )}
              {archived ? t("knowledge.restore") : t("knowledge.archive")}
            </Button>
            {doc.status === "active" || doc.status === "proposed" ? (
              <Button
                variant="secondary"
                size="xs"
                data-knowledge-supersede={doc.id}
                disabled={pending !== null}
                onClick={() => openSupersede(doc)}
              >
                {t("knowledge.supersede")}
              </Button>
            ) : null}
          </>
        ) : null}
        <Button
          variant="ghost"
          size="xs"
          data-knowledge-history={doc.id}
          onClick={() => openHistory(doc)}
        >
          <Clock className="size-3" aria-hidden="true" />
          {t("knowledge.history")}
        </Button>
        <Button
          variant="ghost"
          size="xs"
          data-knowledge-compare={doc.id}
          onClick={() => openCompare(doc)}
        >
          <GitCompare className="size-3" aria-hidden="true" />
          {t("knowledge.compare")}
        </Button>
      </div>
    );
  };

  return (
    <section
      data-hub-view="knowledge"
      aria-label={t("knowledge.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <BookOpen className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("knowledge.title")}</h2>
        <span className="text-xs text-muted">{t("knowledge.proposedNeverActive")}</span>
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-3">
        {notice ? (
          <div
            role="status"
            aria-live="polite"
            data-knowledge-notice={notice.key}
            className="mb-2 rounded-md border border-success-border bg-success-bg px-3 py-2 text-xs text-success"
          >
            {t(notice.key, notice.params)}
          </div>
        ) : null}
        {actionError ? (
          <div
            role="alert"
            data-hub-state={isRevokedError(actionError) ? "revoked" : "error"}
            className="mb-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            {localizedError(i18n, actionError)}
          </div>
        ) : null}

        <form
          role="search"
          aria-label={t("knowledge.filterForm")}
          className="mx-auto mb-3 grid max-w-6xl gap-2 rounded-md border border-subtle bg-panel p-2"
          onSubmit={(event) => {
            event.preventDefault();
            applyFilters();
          }}
        >
          <div className="grid gap-2 sm:grid-cols-[minmax(0,1.4fr)_repeat(3,minmax(0,1fr))]">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-search">
              {t("knowledge.searchLabel")}
              <Input
                id="hub-knowledge-search"
                placeholder={t("knowledge.searchPlaceholder")}
                value={filters.q}
                onChange={(event) => setFilters({ ...filters, q: event.target.value })}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-filter-status">
              {t("knowledge.filterStatus")}
              <Select
                id="hub-knowledge-filter-status"
                value={filters.status}
                onChange={(event) => setFilters({ ...filters, status: event.target.value })}
              >
                <option value="">{t("knowledge.filterStatus.default")}</option>
                <option value="all">{t("knowledge.filterStatus.all")}</option>
                <option value="active">{t("knowledge.active")}</option>
                <option value="proposed">{t("knowledge.proposed")}</option>
                <option value="rejected">{t("knowledge.rejected")}</option>
                <option value="superseded">{t("knowledge.superseded")}</option>
              </Select>
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-filter-scope">
              {t("knowledge.filterScope")}
              <Select
                id="hub-knowledge-filter-scope"
                value={filters.scope}
                onChange={(event) =>
                  setFilters({ ...filters, scope: event.target.value as "" | KnowledgeScope })
                }
              >
                <option value="">{t("knowledge.filterScope.all")}</option>
                <option value="project">{t("knowledge.scope.project")}</option>
                <option value="role">{t("knowledge.scope.role")}</option>
              </Select>
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-filter-role">
              {t("knowledge.filterRole")}
              <Select
                id="hub-knowledge-filter-role"
                value={filters.roleKey}
                onChange={(event) => setFilters({ ...filters, roleKey: event.target.value })}
              >
                <option value="">{t("knowledge.filterRole.all")}</option>
                {roleKeys.map((key) => (
                  <option key={key} value={key}>
                    {t(`knowledge.role.${key}`)}
                  </option>
                ))}
              </Select>
            </label>
          </div>
          <div className="flex flex-wrap items-end gap-3">
            <label className="flex items-center gap-1.5 text-xs text-secondary">
              <input
                type="checkbox"
                checked={filters.pinned}
                onChange={(event) => setFilters({ ...filters, pinned: event.target.checked })}
                className="size-3.5 accent-[var(--atrium-brand)]"
              />
              {t("knowledge.pinnedOnly")}
            </label>
            <label className="flex items-center gap-1.5 text-xs text-secondary">
              <input
                type="checkbox"
                checked={filters.archived}
                onChange={(event) => setFilters({ ...filters, archived: event.target.checked })}
                className="size-3.5 accent-[var(--atrium-brand)]"
              />
              {t("knowledge.includeArchived")}
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-filter-review">
              {t("knowledge.reviewDue")}
              <Input
                id="hub-knowledge-filter-review"
                type="date"
                value={filters.reviewAfter}
                onChange={(event) => setFilters({ ...filters, reviewAfter: event.target.value })}
              />
            </label>
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <Button type="submit" variant="secondary" size="xs" data-knowledge-apply-filters="true">
                {t("knowledge.applyFilters")}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                data-knowledge-clear-filters="true"
                onClick={clearFilters}
              >
                {t("knowledge.clearFilters")}
              </Button>
            </div>
          </div>
        </form>

        {loading && active.length === 0 && proposed.length === 0 && other.length === 0 ? (
          <div role="status" className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary">
            {t("knowledge.loading")}
          </div>
        ) : null}
        {error ? (
          <div
            role="alert"
            data-hub-state={isNetworkError(error) ? "offline" : isRevokedError(error) ? "revoked" : "error"}
            className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            <span>
              {t("knowledge.error")} {localizedError(i18n, error)}
            </span>
            <Button
              variant="secondary"
              size="xs"
              onClick={() => setReloadKey((key) => key + 1)}
              className="motion-reduce:transition-none"
            >
              <RefreshCw className="size-3" aria-hidden="true" />
              {t("common.retry")}
            </Button>
          </div>
        ) : null}

        <div className="mx-auto grid max-w-6xl gap-3 lg:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
          <div
            data-knowledge-section="active"
            aria-label={t("knowledge.active")}
            className="grid content-start gap-2"
          >
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("knowledge.active")}
              </h3>
              <Badge variant="success" data-knowledge-count="active">
                {i18n.formatNumber(active.length)}
              </Badge>
            </div>
            {active.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-4 text-xs text-muted">
                {t("knowledge.emptyActive")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list">
                {active
                  .filter((doc) => doc.status === "active")
                  .map((doc) => (
                    <li key={doc.id}>
                      <KnowledgeDocumentCard doc={doc} team={teamLabel(doc)} />
                      {renderActions(doc)}
                    </li>
                  ))}
              </ul>
            )}
          </div>

          <div
            data-knowledge-section="proposed"
            aria-label={t("knowledge.proposed")}
            className="grid content-start gap-2"
          >
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("knowledge.proposed")}
              </h3>
              <Badge variant="warning" data-knowledge-count="proposed">
                {i18n.formatNumber(proposed.length)}
              </Badge>
            </div>
            {!canApprove ? (
              <p className="rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
                {t("knowledge.humanOnly")}
              </p>
            ) : null}
            {proposed.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-4 text-xs text-muted">
                {t("knowledge.emptyProposed")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list">
                {proposed
                  .filter((doc) => doc.status === "proposed")
                  .map((doc) => (
                    <li key={doc.id}>
                      <KnowledgeDocumentCard doc={doc} team={teamLabel(doc)} />
                      {canApprove ? (
                        <div className="mt-1.5 flex flex-wrap gap-1.5">
                          <Button
                            variant="primary"
                            size="xs"
                            data-knowledge-approve={doc.id}
                            disabled={pending !== null}
                            onClick={() => {
                              setActionError(null);
                              setDecisionNote("");
                              setDecision({ kind: "approve", doc });
                            }}
                            className="motion-reduce:transition-none"
                          >
                            <ShieldCheck className="size-3" aria-hidden="true" />
                            {t("knowledge.approve")}
                          </Button>
                          <Button
                            variant="danger"
                            size="xs"
                            data-knowledge-reject={doc.id}
                            disabled={pending !== null}
                            onClick={() => {
                              setActionError(null);
                              setDecisionNote("");
                              setDecision({ kind: "reject", doc });
                            }}
                            className="motion-reduce:transition-none"
                          >
                            <XCircle className="size-3" aria-hidden="true" />
                            {t("knowledge.reject")}
                          </Button>
                        </div>
                      ) : null}
                      {renderActions(doc)}
                    </li>
                  ))}
              </ul>
            )}
          </div>
        </div>

        {other.length > 0 ? (
          <div
            data-knowledge-section="other"
            aria-label={t("knowledge.other")}
            className="mx-auto mt-3 grid max-w-6xl content-start gap-2"
          >
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("knowledge.other")}
              </h3>
              <Badge variant="neutral" data-knowledge-count="other">
                {i18n.formatNumber(other.length)}
              </Badge>
            </div>
            <ul className="grid gap-2" role="list">
              {other.map((doc) => (
                <li key={doc.id}>
                  <KnowledgeDocumentCard doc={doc} team={teamLabel(doc)} />
                  {renderActions(doc)}
                </li>
              ))}
            </ul>
          </div>
        ) : null}

        {canPropose ? (
          <form
            className="mx-auto mt-4 grid max-w-6xl gap-2 rounded-md border border-subtle bg-panel p-3"
            aria-label={t("knowledge.proposeTitle")}
            data-update-pending={Boolean(title || summary || body)}
            onSubmit={(event) => {
              event.preventDefault();
              handlePropose();
            }}
          >
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("knowledge.proposeTitle")}
            </h3>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-title">
                {t("knowledge.titleField")}
                <Input
                  id="hub-knowledge-title"
                  value={title}
                  onChange={(event) => setTitle(event.target.value)}
                  required
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-summary">
                {t("knowledge.summaryField")}
                <Input
                  id="hub-knowledge-summary"
                  value={summary}
                  onChange={(event) => setSummary(event.target.value)}
                />
              </label>
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-scope">
                {t("knowledge.scope")}
                <Select
                  id="hub-knowledge-scope"
                  value={scope}
                  onChange={(event) => setScope(event.target.value as KnowledgeScope)}
                >
                  <option value="project">{t("knowledge.scope.project")}</option>
                  <option value="role">{t("knowledge.scope.role")}</option>
                </Select>
              </label>
              {scope === "role" ? (
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-role">
                  {t("knowledge.roleKey")}
                  <Select
                    id="hub-knowledge-role"
                    value={roleKey}
                    onChange={(event) => setRoleKey(event.target.value)}
                  >
                    <option value="orchestrator">{t("knowledge.role.orchestrator")}</option>
                    <option value="designer">{t("knowledge.role.designer")}</option>
                    <option value="programmer">{t("knowledge.role.programmer")}</option>
                    <option value="reviewer">{t("knowledge.role.reviewer")}</option>
                    <option value="qa">{t("knowledge.role.qa")}</option>
                  </Select>
                </label>
              ) : null}
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-body">
              {t("knowledge.bodyField")}
              <Textarea
                id="hub-knowledge-body"
                rows={4}
                value={body}
                onChange={(event) => setBody(event.target.value)}
                required
              />
            </label>
            <div>
              <Button
                type="submit"
                variant="primary"
                size="sm"
                disabled={pending !== null || !title.trim() || !body.trim()}
                className="motion-reduce:transition-none"
              >
                <Plus className="size-3.5" aria-hidden="true" />
                {pending === "propose" ? t("common.working") : t("knowledge.propose")}
              </Button>
            </div>
          </form>
        ) : null}
      </div>

      <Dialog
        open={decision !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDecision(null);
            setDecisionNote("");
          }
        }}
      >
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {decision?.kind === "approve" ? t("knowledge.approveTitle") : t("knowledge.rejectTitle")}
            </DialogTitle>
            <DialogDescription>{decision?.doc.title ?? ""}</DialogDescription>
          </DialogHeader>
          {decision?.doc.stable_key?.startsWith("goal-rule-") ? (
            <RuleSource doc={decision.doc} team={teamLabel(decision.doc)} />
          ) : null}
          {decision?.kind === "approve" ? (
            <ul className="list-disc pl-4 text-xs text-secondary">
              <li>{t("knowledge.approveConsequence1")}</li>
              <li>{t("knowledge.approveConsequence2")}</li>
            </ul>
          ) : null}
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-note">
            {t("knowledge.decisionNote")}
            <Textarea
              id="hub-knowledge-note"
              value={decisionNote}
              onChange={(event) => setDecisionNote(event.target.value)}
            />
          </label>
          {actionError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, actionError)}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => {
                setDecision(null);
                setDecisionNote("");
              }}
              disabled={pending !== null}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={decision?.kind === "approve" ? "primary" : "danger"}
              onClick={handleDecision}
              disabled={pending !== null}
              data-knowledge-confirm={decision?.kind}
            >
              {pending !== null
                ? t("common.working")
                : decision?.kind === "approve"
                  ? t("knowledge.approve")
                  : t("knowledge.reject")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={editing !== null}
        onOpenChange={(open) => {
          if (!open) setEditing(null);
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("knowledge.editTitle")}</DialogTitle>
            <DialogDescription>{editing?.title ?? ""}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            {editing?.status === "proposed" ? (
              <p className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-xs text-warning">
                {t("knowledge.editProposedNote")}
              </p>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-title">
              {t("knowledge.titleField")}
              <Input
                id="hub-knowledge-edit-title"
                value={editTitle}
                onChange={(event) => setEditTitle(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-summary">
              {t("knowledge.summaryField")}
              <Input
                id="hub-knowledge-edit-summary"
                value={editSummary}
                onChange={(event) => setEditSummary(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-body">
              {t("knowledge.bodyField")}
              <Textarea
                id="hub-knowledge-edit-body"
                rows={5}
                value={editBody}
                onChange={(event) => setEditBody(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-tags">
              {t("knowledge.tags")}
              <Input
                id="hub-knowledge-edit-tags"
                value={editTags}
                onChange={(event) => setEditTags(event.target.value)}
              />
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-scope">
                {t("knowledge.scope")}
                <Select
                  id="hub-knowledge-edit-scope"
                  value={editScope}
                  onChange={(event) => setEditScope(event.target.value as KnowledgeScope)}
                >
                  <option value="project">{t("knowledge.scope.project")}</option>
                  <option value="role">{t("knowledge.scope.role")}</option>
                </Select>
              </label>
              {editScope === "role" ? (
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-role">
                  {t("knowledge.roleKey")}
                  <Select
                    id="hub-knowledge-edit-role"
                    value={editRoleKey}
                    onChange={(event) => setEditRoleKey(event.target.value)}
                  >
                    <option value="orchestrator">{t("knowledge.role.orchestrator")}</option>
                    <option value="designer">{t("knowledge.role.designer")}</option>
                    <option value="programmer">{t("knowledge.role.programmer")}</option>
                    <option value="reviewer">{t("knowledge.role.reviewer")}</option>
                    <option value="qa">{t("knowledge.role.qa")}</option>
                  </Select>
                </label>
              ) : null}
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-edit-review">
              {t("knowledge.reviewAfter")}
              <Input
                id="hub-knowledge-edit-review"
                type="date"
                value={editReviewAfter}
                onChange={(event) => setEditReviewAfter(event.target.value)}
              />
            </label>
            <span className="text-xs text-muted">{t("knowledge.reviewAfterHint")}</span>
            {editError ? (
              <p role="alert" className="text-xs text-danger">
                {editError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setEditing(null)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveEdit} disabled={pending !== null}>
              {pending === "edit" ? t("common.working") : t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={superseding !== null}
        onOpenChange={(open) => {
          if (!open) setSuperseding(null);
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("knowledge.supersedeTitle")}</DialogTitle>
            <DialogDescription>{t("knowledge.supersedeDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-supersede-title">
              {t("knowledge.titleField")}
              <Input
                id="hub-knowledge-supersede-title"
                readOnly={revisingRule}
                value={supersedeTitle}
                onChange={(event) => setSupersedeTitle(event.target.value)}
              />
            </label>
            {revisingRule && superseding ? <RuleSource doc={superseding} team={teamLabel(superseding)} /> : (
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-supersede-summary">
                {t("knowledge.summaryField")}
                <Input
                  id="hub-knowledge-supersede-summary"
                  value={supersedeSummary}
                  onChange={(event) => setSupersedeSummary(event.target.value)}
                />
              </label>
            )}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-supersede-body">
              {t("knowledge.bodyField")}
              <Textarea
                id="hub-knowledge-supersede-body"
                rows={5}
                value={supersedeBody}
                onChange={(event) => setSupersedeBody(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-supersede-note">
              {t("knowledge.supersedeNote")}
              <Textarea
                id="hub-knowledge-supersede-note"
                rows={2}
                value={supersedeNote}
                onChange={(event) => setSupersedeNote(event.target.value)}
              />
            </label>
            {supersedeError ? (
              <p role="alert" className="text-xs text-danger">
                {supersedeError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setSuperseding(null)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSupersede} disabled={pending !== null}>
              {pending === "supersede" ? t("common.working") : t("knowledge.supersede")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={historyDoc !== null}
        onOpenChange={(open) => {
          if (!open) {
            setHistoryDoc(null);
            setHistoryData(null);
            setHistoryError(null);
          }
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("knowledge.historyTitle")}</DialogTitle>
            <DialogDescription>{historyDoc?.title ?? ""}</DialogDescription>
          </DialogHeader>
          {historyLoading ? (
            <p role="status" className="text-xs text-secondary">
              {t("common.loading")}
            </p>
          ) : null}
          {historyError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, historyError)}
            </p>
          ) : null}
          {historyData ? (
            <div className="grid gap-3 text-xs">
              <div>
                <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                  {t("knowledge.versions")}
                </h4>
                {historyData.versions.length === 0 ? (
                  <p className="text-muted">{t("knowledge.historyEmpty")}</p>
                ) : (
                  <ul className="grid gap-1" data-knowledge-versions="true">
                    {historyData.versions.map((version) => (
                      <li key={version.id} className="rounded-sm border border-subtle bg-panel-raised p-1.5">
                        <span className="font-medium text-primary">
                          {t("knowledge.versionLabel", {
                            version: version.version,
                            status: t(`knowledge.${version.status}`),
                          })}
                        </span>
                        <span className="ml-1.5 text-secondary">{version.title}</span>
                        <p className="mt-0.5 whitespace-pre-wrap break-words text-secondary">
                          {version.body}
                        </p>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
              <div>
                <h4 className="mb-1 text-xs uppercase tracking-wide text-muted">
                  {t("knowledge.history")}
                </h4>
                {historyData.history.length === 0 ? (
                  <p className="text-muted">{t("knowledge.historyEmpty")}</p>
                ) : (
                  <ul className="grid gap-1" data-knowledge-history-list="true">
                    {historyData.history.map((entry, index) => (
                      <li key={`${entry.created_at}-${index}`} className="rounded-sm border border-subtle bg-panel p-1.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <Badge variant="outline">{entry.action}</Badge>
                          <Badge variant={statusBadgeVariant[entry.status_after]}>
                            {t(`knowledge.${entry.status_after}`)}
                          </Badge>
                          <span className="text-muted">v{entry.version}</span>
                          <span className="text-muted">{i18n.formatDate(entry.created_at)}</span>
                        </div>
                        {entry.note ? (
                          <p className="mt-1 whitespace-pre-wrap break-words text-secondary">
                            {entry.note}
                          </p>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
          ) : null}
        </DialogContent>
      </Dialog>

      <Dialog
        open={compareDoc !== null}
        onOpenChange={(open) => {
          if (!open) {
            setCompareDoc(null);
            setCompareData(null);
            setCompareError(null);
          }
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("knowledge.compareTitle")}</DialogTitle>
            <DialogDescription>{compareDoc?.title ?? ""}</DialogDescription>
          </DialogHeader>
          {compareLoading ? (
            <p role="status" className="text-xs text-secondary">
              {t("common.loading")}
            </p>
          ) : null}
          {compareError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, compareError)}
            </p>
          ) : null}
          {compareData ? (
            compareData.identical ? (
              <p className="text-xs text-secondary">{t("knowledge.compareIdentical")}</p>
            ) : (
              <ul className="grid gap-2 text-xs" data-knowledge-compare-changes="true">
                {compareData.changes.map((change) => (
                  <li
                    key={change.field}
                    data-knowledge-change={change.field}
                    className="rounded-sm border border-subtle bg-panel p-2"
                  >
                    <p className="mb-1 font-semibold text-primary">
                      {t("knowledge.compareChange", { field: change.field })}
                    </p>
                    <div className="grid gap-1 sm:grid-cols-2">
                      <div>
                        <p className="text-xs uppercase tracking-wide text-muted">
                          {t("knowledge.compareBefore")}
                        </p>
                        <pre className="whitespace-pre-wrap break-words font-mono text-xs text-danger">
                          {formatValue(change.before)}
                        </pre>
                      </div>
                      <div>
                        <p className="text-xs uppercase tracking-wide text-muted">
                          {t("knowledge.compareAfter")}
                        </p>
                        <pre className="whitespace-pre-wrap break-words font-mono text-xs text-success">
                          {formatValue(change.after)}
                        </pre>
                      </div>
                    </div>
                  </li>
                ))}
              </ul>
            )
          ) : null}
        </DialogContent>
      </Dialog>
    </section>
  );
}

function buildSearchQuery(filters: KnowledgeFilters): KnowledgeSearchQuery {
  const statuses: KnowledgeStatus[] =
    filters.status === "all"
      ? ["active", "proposed", "rejected", "superseded"]
      : filters.status
        ? [filters.status as KnowledgeStatus]
        : ["active", "proposed"];
  return {
    ...(filters.q.trim() ? { q: filters.q.trim() } : {}),
    status: statuses,
    ...(filters.scope ? { scope: filters.scope } : {}),
    ...(filters.roleKey ? { role_key: filters.roleKey } : {}),
    ...(filters.pinned ? { pinned: true } : {}),
    ...(filters.archived ? { include_archived: true } : {}),
    ...(filters.reviewAfter ? { review_after: toReviewAfterIso(filters.reviewAfter) } : {}),
  };
}

interface KnowledgeDisplayProps {
  doc: KnowledgeDocumentView;
  team: string;
}

function RuleSource({ doc, team }: KnowledgeDisplayProps) {
  const { t } = useHubI18n();
  return (
    <section className="grid max-h-60 gap-2 overflow-auto break-words rounded-md border border-subtle bg-panel p-3 text-sm">
      <strong>{t("knowledge.futureRule")} · {doc.role_key ?? t("knowledge.scope.project")}</strong>
      <span title={doc.team_id}>{team}</span>
      <p className="whitespace-pre-wrap">{doc.body}</p>
      {doc.citations.filter((c) => c.kind === "task" && c.label).map((c) => (
        <blockquote className="border-l-2 border-default pl-2 text-secondary" key={c.reference}>
          {t("knowledge.ruleSource")}: {c.label}
        </blockquote>
      ))}
    </section>
  );
}

function KnowledgeDocumentCard({ doc, team }: KnowledgeDisplayProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  return (
    <article
      data-knowledge-doc={doc.id}
      data-knowledge-status={doc.status}
      data-knowledge-pinned={doc.pinned ? "true" : "false"}
      data-knowledge-archived={doc.archived_at ? "true" : "false"}
      data-knowledge-disabled={doc.disabled_at ? "true" : "false"}
      className="rounded-md border border-subtle bg-panel p-2.5 text-xs"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <Badge variant={statusBadgeVariant[doc.status]} data-knowledge-status-badge={doc.status}>
          {t(`knowledge.${doc.status}`)}
        </Badge>
        {doc.stable_key?.startsWith("goal-rule-") && <Badge variant="outline">{t("knowledge.futureRule")}</Badge>}
        <h4 className="min-w-0 flex-1 truncate text-sm font-medium text-primary">{doc.title}</h4>
        {doc.pinned ? (
          <Badge variant="brand" data-knowledge-pinned-badge="true">
            {t("knowledge.pinned")}
          </Badge>
        ) : null}
        {doc.archived_at ? (
          <Badge variant="warning" data-knowledge-archived-badge="true">
            {t("knowledge.archived")}
          </Badge>
        ) : null}
        {doc.disabled_at ? (
          <Badge variant="danger" data-knowledge-disabled-badge="true">
            {t("knowledge.disabled")}
          </Badge>
        ) : null}
        {doc.origin === "curator" ? (
          <Badge variant="info">{t("knowledge.origin.curator")}</Badge>
        ) : null}
      </div>
      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-muted">
        <span>
          {t("knowledge.scope")}: {t(`knowledge.scope.${doc.scope}`)}
        </span>
        {doc.role_key ? <span>{doc.role_key}</span> : null}
        <span className="break-all" title={doc.team_id}>{team}</span>
        {doc.stable_key ? <span className="font-mono">{doc.stable_key}</span> : null}
        <span>{t("knowledge.caps", { version: doc.version, bytes: doc.content_bytes })}</span>
        {doc.review_after ? <span>{t("knowledge.reviewAfter")}: {i18n.formatDate(doc.review_after)}</span> : null}
        <span>{i18n.formatDate(doc.updated_at)}</span>
      </div>
      {doc.tags && doc.tags.length > 0 ? (
        <div className="mt-1 flex flex-wrap gap-1">
          {doc.tags.map((tag) => (
            <Badge key={tag} variant="outline">
              {tag}
            </Badge>
          ))}
        </div>
      ) : null}
      {doc.summary ? <p className="mt-1 text-secondary">{doc.summary}</p> : null}
      <p className="mt-1.5 whitespace-pre-wrap break-words text-primary">{doc.body}</p>
      {doc.citations.length > 0 ? (
        <div className="mt-1.5">
          <p className="text-xs uppercase tracking-wide text-muted">{t("knowledge.citations")}</p>
          <ul className="list-disc pl-4 text-xs text-secondary">
            {doc.citations.map((citation, index) => (
              <li key={`${doc.id}-citation-${index}`} className="break-all">
                <span className="font-mono">{citation.kind}</span>:{" "}
                {citation.label ? `${citation.label} (${citation.reference})` : citation.reference}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {doc.decision_note ? (
        <p className="mt-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-secondary">
          {doc.decision_note}
        </p>
      ) : null}
    </article>
  );
}

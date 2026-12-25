import * as React from "react";
import {
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Badge,
  Button,
  Input,
  Tabs,
  TabsList,
  TabsTrigger,
  cn,
} from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import { useHubI18n } from "./i18n";
import { acceptanceReason } from "./AcceptancePanel";
import { localizedError, isNetworkError } from "./errors";
import { TaskCreateDialog } from "./TaskCreateDialog";
import { Submission } from "./Submission";
import type { HubMessageKey } from "./catalog";
import type {
  BoardCardView,
  BoardChildView,
  BoardQueryParams,
  BoardSnapshotView,
  BoardTab,
  HubApi,
  NeedsAttentionItemView,
  TaskKind,
  TaskStatus,
  TaskView,
} from "./types";
import type { HubPermissions } from "./permissions";

const DEFAULT_TABS: BoardTab[] = ["backlog", "queued", "in_progress", "failed", "done"];

type BoardViewTab = BoardTab | "attention" | "approvals";

const ATTENTION_REASON_KEYS: Record<string, HubMessageKey> = {
  blocked: "board.attention.reason.blocked",
  repeated_failure_signature: "board.attention.reason.repeated_failure_signature",
  attempts_exhausted: "board.attention.reason.attempts_exhausted",
  configuration_failure: "board.attention.reason.configuration_failure",
  configuration_failed: "board.attention.reason.configuration_failed",
  reviewer_config_failed: "board.attention.reason.reviewer_config_failed",
  provider_auth_required: "board.attention.reason.provider_auth_required",
  awaiting_human_review: "board.attention.reason.awaiting_human_review",
  proof_ready: "board.attention.reason.proof_ready",
  design_decision_pending: "board.attention.reason.design_decision_pending",
  merge_conflict: "board.attention.reason.merge_conflict",
  integration_render_attention: "board.attention.reason.integration_render_attention",
  needs_attention: "board.attention.reason.needs_attention",
};

export interface BoardViewProps {
  currentAccountId?: string;
  api: HubApi;
  projectId: string;
  permissions: HubPermissions;
  onSelectTask: (taskId: string) => void;
}

const statusTone: Record<TaskStatus, "neutral" | "info" | "warning" | "success" | "danger"> = {
  backlog: "neutral",
  ready: "info",
  running: "info",
  review: "warning",
  done: "success",
  blocked: "danger",
  cancelled: "neutral",
};

const tabTone: Record<BoardTab, string> = {
  backlog: "border-default text-secondary",
  queued: "border-default text-secondary",
  in_progress: "border-info-border text-info",
  failed: "border-danger-border text-danger",
  done: "border-success-border text-success",
  cancelled: "border-default text-muted",
};

function parsePriorityInput(raw: string): number | undefined {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  if (!/^-?\d+$/.test(trimmed)) return undefined;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? parsed : undefined;
}

export function BoardView({ api, projectId, permissions, onSelectTask, currentAccountId }: BoardViewProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const [activeTab, setActiveTab] = React.useState<BoardViewTab>("queued");
  const [search, setSearch] = React.useState("");
  const [priorityInput, setPriorityInput] = React.useState("");
  const [expandedIds, setExpandedIds] = React.useState<string[]>([]);
  const [expansionTouched, setExpansionTouched] = React.useState(false);
  const [loadingMore, setLoadingMore] = React.useState(false);
  const [extraItems, setExtraItems] = React.useState<BoardCardView[]>([]);
  const [extraNextCursor, setExtraNextCursor] = React.useState<string | undefined>(undefined);
  const [extraHasMore, setExtraHasMore] = React.useState<boolean | null>(null);
  const [pageError, setPageError] = React.useState<unknown>(null);
  const searchInputRef = React.useRef<HTMLInputElement>(null);

  const [createOpen, setCreateOpen] = React.useState(false);
  const [createdNotice, setCreatedNotice] = React.useState(false);
  const [createdHeld, setCreatedHeld] = React.useState(false);
  const [temporaryAgents, setTemporaryAgents] = React.useState(0);

  const trimmedSearch = search.trim();
  const priority = parsePriorityInput(priorityInput);

  React.useEffect(() => {
    if (typeof window === "undefined") return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }
      event.preventDefault();
      searchInputRef.current?.focus();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  const approvalsActive = activeTab === "approvals";
  const boardTab: BoardTab = activeTab === "attention" || approvalsActive ? "queued" : activeTab;
  const attentionActive = activeTab === "attention";

  const query: BoardQueryParams = React.useMemo(
    () => ({
      tab: boardTab,
      ...(trimmedSearch ? { q: trimmedSearch } : {}),
      ...(priority !== undefined ? { priority } : {}),
      ...(expansionTouched ? { expanded: expandedIds } : {}),
    }),
    // expandedIds array identity changes only when toggled; join keeps memo stable.
    [boardTab, trimmedSearch, priority, expansionTouched, expandedIds.join("|")],
  );

  const queryKey = React.useMemo(
    () => [...queryKeys.board(projectId), query] as const,
    [projectId, query],
  );
  const querySignature = React.useMemo(() => JSON.stringify(queryKey), [queryKey]);

  const boardQuery = useQuery({
    queryKey,
    queryFn: () => api.getBoard(projectId, query),
    placeholderData: (previous) => previous?.project_id === projectId ? previous : undefined,
  });
  const snapshot: BoardSnapshotView | null = boardQuery.data ?? null;
  // Shell metadata and legacy snapshots do not advertise a separate Backlog.
  const separateBacklog = typeof snapshot?.counts?.backlog === "number";
  // Include children of collapsed goals and submissions beyond the current board page.
  const approvals = useQuery({
    queryKey: [...queryKeys.board(projectId), "approvals", currentAccountId],
    queryFn: () => api.listProjectTasks(projectId, "backlog"),
    enabled: approvalsActive,
    select: tasks => tasks.filter(task => task.status === "backlog" && task.pending_approver_id),
  });

  React.useEffect(() => {
    let cancelled = false;
    api
      .listTemporaryAgentBoosts(projectId)
      .then((response) => {
        if (!cancelled) setTemporaryAgents(response.active_agents);
      })
      .catch(() => {
        if (!cancelled) setTemporaryAgents(0);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, boardQuery.dataUpdatedAt]);

  const attentionQuery = useQuery({
    queryKey: queryKeys.needsAttention(projectId),
    queryFn: () => api.getNeedsAttention(projectId),
  });
  const attentionItems = React.useMemo(
    () => (attentionQuery.isError ? [] : (attentionQuery.data?.items ?? [])),
    [attentionQuery.isError, attentionQuery.data],
  );
  const attentionCount = attentionQuery.isError ? 0 : (attentionQuery.data?.count ?? 0);
  const attentionByTaskId = React.useMemo(() => {
    const map = new Map<string, NeedsAttentionItemView>();
    for (const item of attentionItems) map.set(item.task_id, item);
    return map;
  }, [attentionItems]);

  React.useEffect(() => {
    setExpandedIds([]);
    setExpansionTouched(false);
    setCreatedNotice(false);
  }, [projectId]);

  // A page belongs to one particular first-page response. Even returning to
  // the same filter can produce a new cursor while an older request is pending.
  const pageGeneration = React.useRef(0);
  React.useLayoutEffect(() => {
    pageGeneration.current += 1;
    setLoadingMore(false);
    setExtraItems([]);
    setExtraNextCursor(undefined);
    setExtraHasMore(null);
    setPageError(null);
  }, [querySignature, boardQuery.dataUpdatedAt]);

  const handleToggleGoal = (cardId: string, currentlyExpanded: boolean) => {
    setExpansionTouched(true);
    setExpandedIds((previous) => {
      if (currentlyExpanded) return previous.filter((id) => id !== cardId);
      return previous.includes(cardId) ? previous : [...previous, cardId];
    });
  };

  const nextCursor = boardQuery.isPlaceholderData
    ? undefined
    : extraHasMore === null ? snapshot?.next_cursor : extraNextCursor;
  const hasMore = extraHasMore === null ? Boolean(snapshot?.has_more) : extraHasMore;

  const handleLoadMore = async () => {
    if (!nextCursor || loadingMore) return;
    const generation = pageGeneration.current;
    setLoadingMore(true);
    try {
      const result = await api.getBoard(projectId, {
        ...query,
        cursor: nextCursor,
      });
      if (generation !== pageGeneration.current) return;
      setExtraItems((previous) => {
        const seen = new Set(previous.map((item) => item.id));
        return [...previous, ...result.items.filter((item) => !seen.has(item.id))];
      });
      setExtraNextCursor(result.next_cursor);
      setExtraHasMore(result.has_more);
      setPageError(null);
    } catch (caught) {
      if (generation === pageGeneration.current) setPageError(caught);
    } finally {
      if (generation === pageGeneration.current) setLoadingMore(false);
    }
  };

  const handleTaskCreated = (task: TaskView) => {
    setCreatedHeld(Boolean(task.pending_approver_id));
    setCreatedNotice(true);
    setActiveTab(task.status === "backlog" && separateBacklog ? "backlog" : "queued");
    setSearch("");
    setPriorityInput("");
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
  };

  const items = React.useMemo(() => {
    // Design Studio studies are decoupled entities, not board tasks (legacy DesignStudy task rows
    // are filtered defensively even if an older server snapshot still contains one).
    const base = (snapshot?.items ?? []).filter((item) => item.kind !== "design_study");
    if (extraItems.length === 0) return base;
    const seen = new Set(base.map((item) => item.id));
    return [
      ...base,
      ...extraItems.filter(
        (item) => item.kind !== "design_study" && !seen.has(item.id),
      ),
    ];
  }, [snapshot?.items, extraItems]);

  const counts = {
    backlog: 0,
    queued: 0,
    in_progress: 0,
    failed: 0,
    done: 0,
    cancelled: 0,
    total: 0,
    ...snapshot?.counts,
  };
  const tabs = separateBacklog ? DEFAULT_TABS : DEFAULT_TABS.filter(tab => tab !== "backlog");
  const tabItems = items.filter((item) => item.tab === boardTab);
  const hasActiveFilter = Boolean(trimmedSearch) || priority !== undefined;
  const legacyBacklog = !separateBacklog && boardTab === "queued" && !hasActiveFilter &&
    !hasMore && !boardQuery.isFetching && tabItems.every(item => item.status === "backlog" && !item.active_child_count);
  const loading = boardQuery.isPending || (boardQuery.isFetching && !snapshot);
  const error = boardQuery.error ?? pageError;
  const canCreate = permissions.canWriteTask && !permissions.readOnlyProject;

  return (
    <section
      data-hub-view="board"
      aria-label={t("hub.nav.board")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-col gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <div className="flex flex-wrap items-center gap-2">
          <Tabs
            value={activeTab}
            onValueChange={(value) => setActiveTab(value as BoardViewTab)}
            className="min-w-0"
          >
            <TabsList aria-label={t("board.tabs.aria")} className="h-auto max-w-full flex-wrap">
              {tabs.map((tab) => (
                <TabsTrigger
                  key={tab}
                  value={tab}
                  data-board-tab={tab}
                  data-tab-count={counts[tab]}
                  aria-label={`${t(`board.tab.${tab}`)}: ${i18n.formatNumber(counts[tab])}`}
                  className="gap-1.5 motion-reduce:transition-none"
                >
                  <span>{t(`board.tab.${tab}`)}</span>
                  <Badge
                    variant={activeTab === tab ? "brand" : "outline"}
                    data-board-tab-badge={tab}
                    className="px-1.5 py-0 text-xs"
                  >
                    {i18n.formatNumber(counts[tab])}
                  </Badge>
                </TabsTrigger>
              ))}
              <TabsTrigger value="approvals" data-board-tab="approvals">
                {t("board.approvals")}
              </TabsTrigger>
              <TabsTrigger
                value="attention"
                data-board-tab="attention"
                data-tab-count={attentionCount}
                aria-label={t("board.attention.badgeAria", {
                  count: i18n.formatNumber(attentionCount),
                })}
                className="gap-1.5 motion-reduce:transition-none"
              >
                <AlertTriangle className="size-3.5 text-warning" aria-hidden="true" />
                <span>{t("board.tab.attention")}</span>
                <Badge
                  variant={activeTab === "attention" ? "warning" : "outline"}
                  data-board-tab-badge="attention"
                  data-board-attention-count={attentionCount}
                  className="px-1.5 py-0 text-xs"
                >
                  {attentionQuery.isError
                    ? i18n.formatNumber(0)
                    : attentionQuery.data
                      ? i18n.formatNumber(attentionCount)
                      : "…"}
                </Badge>
              </TabsTrigger>
            </TabsList>
          </Tabs>
          <div className="relative min-w-40 flex-1 sm:max-w-64">
            <Search
              aria-hidden="true"
              className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-muted"
            />
            <Input
              ref={searchInputRef}
              aria-label={t("board.search.label")}
              placeholder={t("board.search.placeholder")}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className="h-7 w-full pl-7 pr-7"
            />
            {search ? (
              <button
                type="button"
                aria-label={t("board.search.clear")}
                onClick={() => {
                  setSearch("");
                  searchInputRef.current?.focus();
                }}
                className="absolute right-1.5 top-1/2 inline-flex size-5 -translate-y-1/2 items-center justify-center rounded-sm text-muted transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
              >
                <X className="size-3" aria-hidden="true" />
              </button>
            ) : null}
          </div>
          <div className="flex items-center gap-1">
            <label htmlFor="hub-board-priority" className="text-xs text-secondary">
              {t("board.priority.label")}
            </label>
            <Input
              id="hub-board-priority"
              aria-label={t("board.priority.label")}
              inputMode="numeric"
              placeholder={t("board.priority.any")}
              value={priorityInput}
              onChange={(event) => setPriorityInput(event.target.value)}
              className="h-7 w-28"
            />
          </div>
          {hasActiveFilter ? (
            <Button
              variant="ghost"
              size="xs"
              onClick={() => {
                setSearch("");
                setPriorityInput("");
              }}
              className="motion-reduce:transition-none"
            >
              {t("common.clear")}
            </Button>
          ) : null}
          {canCreate ? (
            <Button
              variant="primary"
              size="xs"
              onClick={() => {
                setCreateOpen(true);
              }}
              className="motion-reduce:transition-none"
            >
              <Plus className="size-3.5" aria-hidden="true" />
              {t("board.newTask")}
            </Button>
          ) : null}
          <div className="ml-auto flex items-center gap-2 text-xs text-muted">
            <span className="hidden lg:inline">{t("board.keyboardHint")}</span>
            {temporaryAgents > 0 ? (
              <Badge variant="brand" data-temp-agent-boosts={temporaryAgents}>
                {t("board.temporaryAgents", {
                  count: i18n.formatNumber(temporaryAgents),
                })}
              </Badge>
            ) : null}
            {snapshot ? (
              <span data-board-revision={snapshot.revision}>
                {t("board.snapshotRevision", { revision: snapshot.revision })}
              </span>
            ) : null}
          </div>
        </div>
        {createdNotice ? (
          <p
            role="status"
            data-board-notice="task-created"
            className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
          >
            {t(createdHeld ? "board.approvalPending" : "task.createDone")}
          </p>
        ) : null}
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-2">
        {approvalsActive ? (
          <div className="grid gap-2">
            {approvals.isPending ? <p role="status">{t("common.loading")}</p> : null}
            {approvals.isError ? <p role="alert">{localizedError(i18n, approvals.error)}</p> : null}
            {approvals.data?.length === 0 ? <p>{t("board.empty")}</p> : null}
            {approvals.data?.filter(task =>
              (priority === undefined || priority === task.priority) &&
              `${task.title} ${task.created_by_name ?? ""} ${task.description ?? ""}`.toLowerCase().includes(trimmedSearch.toLowerCase())
            ).map(task => (
              <button type="button" className="grid gap-1 rounded-md border border-warning-border bg-warning-bg p-3 text-left hover:bg-hover"
                key={task.id} onClick={() => onSelectTask(task.id)}>
                <span className="font-medium">{task.title}</span>
                <Submission task={task} account={currentAccountId} />
              </button>
            ))}
          </div>
        ) : attentionActive ? (
          <AttentionPanel
            query={attentionQuery}
            items={attentionItems}
            count={attentionCount}
            onSelectTask={onSelectTask}
            onRetry={() => void attentionQuery.refetch()}
          />
        ) : (
          <>
            {loading && !snapshot ? (
              <div role="status" className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary">
                {t("board.loading")}
              </div>
            ) : null}

            {error ? (
              <div
                role="alert"
                data-hub-state={isNetworkError(error) ? "offline" : "error"}
                className="mb-2 flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
              >
                <span>
                  {isNetworkError(error)
                    ? localizedError(i18n, error)
                    : `${t("board.error")} ${localizedError(i18n, error)}`}
                </span>
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => {
                    setPageError(null);
                    void boardQuery.refetch();
                  }}
                  className="motion-reduce:transition-none"
                >
                  <RefreshCw className="size-3" aria-hidden="true" />
                  {t("common.retry")}
                </Button>
              </div>
            ) : null}

            {!loading && !error && snapshot && tabItems.length === 0 ? (
              <div
                data-hub-state="empty"
                className="rounded-md border border-dashed border-default bg-panel p-6 text-center text-sm text-secondary"
              >
                {hasActiveFilter ? t("board.emptyFiltered") : t("board.empty")}
              </div>
            ) : null}

            {snapshot ? (
              <div className="flex flex-col gap-2">
                <div className="flex items-center gap-2 text-xs text-muted">
                  <span className={cn("inline-flex items-center gap-1 rounded-sm border px-1.5 py-0.5", tabTone[boardTab])}>
                    {t(`board.tab.${boardTab}`)}
                  </span>
                  {boardTab === "cancelled" ? null : (
                    <span data-board-shown={tabItems.length} data-board-total={counts[boardTab]}>
                      {t("board.pagination", {
                        shown: i18n.formatNumber(tabItems.length),
                        total: i18n.formatNumber(counts[boardTab]),
                      })}
                    </span>
                  )}
                  {boardQuery.isFetching ? <span role="status">{t("common.loading")}</span> : null}
                </div>
                {(boardTab === "backlog" || legacyBacklog) && tabItems.length > 0 ? (
                  <p className="text-xs text-secondary">{t("board.backlogOnly")}</p>
                ) : null}
                <ul
                  role="list"
                  aria-label={t(`board.tab.${boardTab}`)}
                  className="grid gap-2"
                  data-board-list={boardTab}
                >
                  {tabItems.map((item) => (
                    <BoardCard
                      account={currentAccountId}
                      key={item.id}
                      api={api}
                      item={item}
                      attention={attentionByTaskId.get(item.id)}
                      childAttention={attentionByTaskId}
                      readOnlyProject={permissions.readOnlyProject}
                      onSelect={() => onSelectTask(item.id)}
                      onToggleGoal={() => handleToggleGoal(item.id, item.expanded)}
                    />
                  ))}
                </ul>
                {hasMore && nextCursor ? (
                  <div>
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => void handleLoadMore()}
                      disabled={loadingMore}
                      className="motion-reduce:transition-none"
                    >
                      {loadingMore ? t("board.loadingMore") : t("board.loadMore")}
                    </Button>
                  </div>
                ) : null}
              </div>
            ) : null}
          </>
        )}
      </div>

      <TaskCreateDialog
        api={api}
        projectId={projectId}
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={handleTaskCreated}
      />
    </section>
  );
}

interface BoardCardProps {
  account?: string;
  api: HubApi;
  item: BoardCardView;
  attention?: NeedsAttentionItemView;
  childAttention: Map<string, NeedsAttentionItemView>;
  readOnlyProject: boolean;
  onSelect: () => void;
  onToggleGoal: () => void;
}

function attentionReasonText(
  t: (key: HubMessageKey, params?: Record<string, string | number>) => string,
  reasons: string[] | undefined,
): string | undefined {
  if (!reasons || reasons.length === 0) return undefined;
  return reasons
    .map((reason) => {
      const key = acceptanceReason(reason) ?? ATTENTION_REASON_KEYS[reason];
      return key ? t(key) : reason.replace(/_/g, " ");
    })
    .join(", ");
}

function attentionCountLabel(
  i18n: ReturnType<typeof useHubI18n>,
  count: number,
): string {
  if (count === 1) return i18n.t("board.attention.countOne", { count: i18n.formatNumber(count) });
  if (i18n.locale === "cs" && count >= 2 && count <= 4) {
    return i18n.t("board.attention.countFew", { count: i18n.formatNumber(count) });
  }
  return i18n.t("board.attention.countOther", { count: i18n.formatNumber(count) });
}

function BoardCard({
  account,
  api,
  item,
  attention,
  childAttention,
  readOnlyProject,
  onSelect,
  onToggleGoal,
}: BoardCardProps) {
  const { t, formatNumber } = useHubI18n();
  const visibleChildren = item.children.filter((child) => child.kind !== "design_study");
  const showChildren = item.is_goal && item.expanded && visibleChildren.length > 0;
  const projectedAttention = attention;
  const needsAttention = item.needs_attention || Boolean(projectedAttention);
  const goalReason = acceptanceReason(item.needs_attention_reason);
  const attentionReason = goalReason ? t(goalReason) :
    item.needs_attention_reason ??
    projectedAttention?.detail ??
    attentionReasonText(t, projectedAttention?.reasons);
  return (
    <li
      data-board-card={item.id}
      data-tab={item.tab}
      data-goal={item.is_goal ? "true" : "false"}
      data-needs-attention={needsAttention || item.attention_child_count > 0 ? "true" : "false"}
      className={cn(
        "rounded-md border bg-panel shadow-[var(--atrium-shadow-panel)] motion-reduce:transition-none",
        item.status === "backlog" && item.pending_approver_id
          ? "border-warning-border border-l-4 bg-warning-bg"
          : needsAttention || item.attention_child_count > 0
          ? "border-warning-border"
          : "border-subtle",
      )}
    >
      <div className="flex items-start gap-2 p-2">
        <button
          type="button"
          onClick={onSelect}
          className="min-w-0 flex-1 rounded-sm text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
        >
          <span className="flex min-w-0 items-center gap-1.5">
            <span className="truncate text-sm font-medium text-primary">{item.title}</span>
            {item.is_goal ? (
              <Badge variant="info" className="shrink-0">
                {t("board.goal")}
              </Badge>
            ) : null}
          </span>
          <span className="mt-1 flex flex-wrap items-center gap-1">
            <Badge variant={statusTone[item.status]}>{t(`status.${item.status}`)}</Badge>
            <Badge variant="outline">{t(`kind.${item.kind}`)}</Badge>
            <Badge variant={item.priority >= 5 ? "warning" : "neutral"}>
              {t("board.priorityValue", { priority: item.priority })}
            </Badge>
            <BoardDeploymentBadge
              api={api}
              taskId={item.id}
              done={item.status === "done" || item.tab === "done"}
            />
            {needsAttention ? (
              <Badge
                variant="warning"
                data-board-attention="true"
                title={attentionReason}
                className="gap-1"
              >
                <AlertTriangle className="size-3" aria-hidden="true" />
                {t("board.needsAttention")}
              </Badge>
            ) : null}
            {item.attention_child_count > 0 ? (
              <Badge variant="warning" data-board-child-attention={item.attention_child_count}>
                {t("board.attentionChildren", {
                  count: formatNumber(item.attention_child_count),
                })}
              </Badge>
            ) : null}
          </span>
          <Submission task={item} account={account} />
          {attentionReason ? (
            <span className="mt-1 block text-xs text-warning" data-board-attention-reason="true">
              {t("board.reason", { reason: attentionReason })}
            </span>
          ) : null}
        </button>
        {item.is_goal ? (
          <Button
            variant="ghost"
            size="xs"
            aria-expanded={item.expanded}
            aria-label={`${item.expanded ? t("board.collapse") : t("board.expand")}: ${item.title}`}
            onClick={onToggleGoal}
            className="shrink-0 motion-reduce:transition-none"
          >
            {item.expanded ? (
              <ChevronDown className="size-3.5" aria-hidden="true" />
            ) : (
              <ChevronRight className="size-3.5" aria-hidden="true" />
            )}
            <span>
              {item.expanded ? t("board.collapse") : t("board.expand")}
            </span>
          </Button>
        ) : null}
      </div>
      {item.is_goal ? (
        <div className="flex flex-wrap items-center gap-2 border-t border-subtle px-2 py-1 text-xs text-secondary">
          <span>
            {t("board.childProgress", {
              open: formatNumber(item.open_child_count),
              total: formatNumber(item.child_count),
            })}
          </span>
          {item.active_child_count > 0 ? (
            <span className="text-info">
              {t("board.activeChildren", {
                count: formatNumber(item.active_child_count),
              })}
            </span>
          ) : null}
          {readOnlyProject ? (
            <span className="text-muted">{t("hub.projects.readOnly")}</span>
          ) : null}
        </div>
      ) : null}
      {showChildren ? (
        <ul
          data-board-children={item.id}
          aria-label={t("board.children")}
          className="space-y-1 border-t border-subtle bg-panel-raised p-2 pl-4"
        >
          {visibleChildren.map((child) => (
            <BoardChild
              account={account}
              key={child.id}
              api={api}
              child={child}
              attention={childAttention.get(child.id)}
            />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

function BoardDeploymentBadge({
  api,
  taskId,
  done,
}: {
  api: HubApi;
  taskId: string;
  done: boolean;
}) {
  const { t } = useHubI18n();
  const deploymentsQuery = useQuery({
    queryKey: queryKeys.taskDeployments(taskId),
    queryFn: () => api.getTaskDeployments(taskId),
    retry: false,
  });
  const summary = deploymentsQuery.data;
  if (!summary) return null;
  const deployedEnvironments = Array.from(
    new Set(
      summary.deployments
        .filter((deployment) => deployment.deployed)
        .map((deployment) => deployment.environment_name),
    ),
  );
  const hasDeployments = summary.deployments.length > 0;
  const show = summary.deployed || summary.checkout_sync_needs_attention || hasDeployments || done;
  if (!show) return null;
  if (summary.deployed) {
    return (
      <span className="inline-flex min-w-0 items-center gap-1" data-board-deployment-wrap="true">
        <Badge variant="success" data-board-deployment="deployed">
          {t("environments.task.deployed")}
        </Badge>
        {deployedEnvironments.length > 0 ? (
          <span
            className="truncate text-xs text-secondary"
            data-board-deployment-environments={deployedEnvironments.join(",")}
            title={deployedEnvironments.join(", ")}
          >
            {deployedEnvironments.join(", ")}
          </span>
        ) : null}
      </span>
    );
  }
  if (summary.checkout_sync_needs_attention) {
    return (
      <span className="inline-flex min-w-0 flex-wrap items-center gap-1">
        <Badge
          variant="warning"
          data-board-deployment="needs_attention"
          title={summary.checkout_sync_message ?? undefined}
        >
          {t("environments.task.notDeployed")}
        </Badge>
        <span className="text-xs text-warning" data-board-deployment-attention="true">
          {t("board.deployment.needsAttention")}
        </span>
      </span>
    );
  }
  return (
    <Badge variant="outline" data-board-deployment="not_deployed">
      {t("environments.task.notDeployed")}
    </Badge>
  );
}

function BoardChild({
  account,
  api,
  child,
  attention,
}: {
  api: HubApi;
  child: BoardChildView;
  account?: string;
  attention?: NeedsAttentionItemView;
}) {
  const { t } = useHubI18n();
  const needsAttention = child.needs_attention || Boolean(attention);
  const goalReason = acceptanceReason(child.needs_attention_reason);
  const attentionReason = goalReason ? t(goalReason) :
    child.needs_attention_reason ??
    attention?.detail ??
    attentionReasonText(t, attention?.reasons);
  return (
    <li
      data-board-child={child.id}
      data-child-status={child.status}
      data-needs-attention={needsAttention ? "true" : "false"}
      className={cn(
        "flex flex-wrap items-center gap-1.5 rounded-sm border px-2 py-1 text-xs motion-reduce:transition-none",
        needsAttention ? "border-warning-border bg-warning-bg/40" : "border-subtle bg-panel",
      )}
    >
      <span className="min-w-0 flex-1 truncate text-primary">{child.title}</span>
      <Submission task={child} account={account} />
      <Badge variant={statusTone[child.status]}>{t(`status.${child.status}`)}</Badge>
      {child.priority !== 0 ? (
        <Badge variant="outline">{t("board.priorityValue", { priority: child.priority })}</Badge>
      ) : null}
      <BoardDeploymentBadge
        api={api}
        taskId={child.id}
        done={child.status === "done"}
      />
      {needsAttention ? (
        <Badge variant="warning" data-board-attention="child" title={attentionReason} className="gap-1">
          <AlertTriangle className="size-3" aria-hidden="true" />
          {t("board.needsAttention")}
        </Badge>
      ) : null}
      {attentionReason ? (
        <span className="w-full text-warning" data-board-attention-reason="true">
          {t("board.reason", { reason: attentionReason })}
        </span>
      ) : null}
    </li>
  );
}

function AttentionPanel({
  query,
  items,
  count,
  onSelectTask,
  onRetry,
}: {
  query: {
    isPending: boolean;
    isError: boolean;
    error: unknown;
    isFetching: boolean;
    data?: { items: NeedsAttentionItemView[]; count: number };
  };
  items: NeedsAttentionItemView[];
  count: number;
  onSelectTask: (taskId: string) => void;
  onRetry: () => void;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const loading = query.isPending || (query.isFetching && !query.data);
  const error = query.isError ? query.error : null;

  return (
    <div className="flex flex-col gap-2" data-board-attention-view="true">
      {loading && !query.data ? (
        <div
          role="status"
          data-hub-state="loading"
          className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary"
        >
          {t("board.attention.loading")}
        </div>
      ) : null}

      {error ? (
        <div
          role="alert"
          data-hub-state={isNetworkError(error) ? "offline" : "error"}
          className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          <span>{`${t("board.attention.error")} ${localizedError(i18n, error)}`}</span>
          <Button
            variant="secondary"
            size="xs"
            onClick={onRetry}
            className="motion-reduce:transition-none"
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("common.retry")}
          </Button>
        </div>
      ) : null}

      {query.data && !error ? (
        <>
          <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
            <span className="inline-flex items-center gap-1 rounded-sm border border-warning-border px-1.5 py-0.5 text-warning">
              <AlertTriangle className="size-3" aria-hidden="true" />
              {attentionCountLabel(i18n, count)}
            </span>
            {query.data.items.length < count ? (
              <span data-board-attention-truncated="true">
                {t("board.attention.truncated", {
                  shown: i18n.formatNumber(query.data.items.length),
                  total: i18n.formatNumber(count),
                })}
              </span>
            ) : null}
            {query.isFetching ? <span role="status">{t("common.loading")}</span> : null}
          </div>

          {items.length === 0 ? (
            <div
              data-hub-state="empty"
              className="rounded-md border border-dashed border-default bg-panel p-6 text-center text-sm text-secondary"
            >
              {t("board.attention.empty")}
            </div>
          ) : (
            <ul
              role="list"
              aria-label={t("board.attention.listAria")}
              data-board-attention-list="true"
              data-board-attention-rendered={items.length}
              className="grid gap-2"
            >
              {items.map((item) => (
                <AttentionItem key={item.task_id} item={item} onSelect={() => onSelectTask(item.task_id)} />
              ))}
            </ul>
          )}
        </>
      ) : null}
    </div>
  );
}

function AttentionItem({
  item,
  onSelect,
}: {
  item: NeedsAttentionItemView;
  onSelect: () => void;
}) {
  const { t } = useHubI18n();
  const reasons = attentionReasonText(t, item.reasons);
  const statusLabel = item.status ? statusText(t, item.status) : undefined;
  const statusBadgeTone = item.status && item.status in statusTone
    ? statusTone[item.status as TaskStatus]
    : "warning";
  return (
    <li
      data-board-attention-item={item.task_id}
      data-attention-status={item.status ?? "unknown"}
      className="rounded-md border border-warning-border bg-warning-bg/40 p-2 motion-reduce:transition-none"
    >
      <button
        type="button"
        onClick={onSelect}
        aria-label={t("board.attention.itemAria", { title: item.title })}
        className="flex w-full flex-col gap-1.5 rounded-sm text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
      >
        <span className="flex min-w-0 items-start gap-2">
          <AlertTriangle
            className="mt-0.5 size-4 shrink-0 text-warning"
            aria-hidden="true"
            data-board-attention-warning="true"
          />
          <span className="min-w-0 flex-1 truncate text-sm font-medium text-primary">
            {item.title}
          </span>
          {item.status ? (
            <Badge variant={statusBadgeTone} data-board-attention-status={item.status}>
              {statusLabel}
            </Badge>
          ) : null}
          <Badge variant="warning" data-board-attention-badge="true" className="gap-1">
            <AlertTriangle className="size-3" aria-hidden="true" />
            {t("board.needsAttention")}
          </Badge>
        </span>
        <span className="flex flex-wrap items-center gap-1 text-xs text-warning">
          {item.priority !== undefined ? (
            <Badge variant="outline">{t("board.priorityValue", { priority: item.priority })}</Badge>
          ) : null}
          {reasons ? (
            <span data-board-attention-reasons="true">
              {t("board.attention.reasons", { reasons })}
            </span>
          ) : null}
        </span>
        {item.detail ? (
          <span
            className="block text-xs text-warning"
            data-board-attention-detail="true"
          >
            {t("board.reason", { reason: item.detail })}
          </span>
        ) : null}
      </button>
    </li>
  );
}

function statusText(
  t: (key: HubMessageKey, params?: Record<string, string | number>) => string,
  status: string,
): string {
  const known: TaskStatus[] = [
    "backlog",
    "ready",
    "running",
    "review",
    "done",
    "blocked",
    "cancelled",
  ];
  if ((known as string[]).includes(status)) {
    return t(`status.${status as TaskStatus}` as HubMessageKey);
  }
  return status.replace(/_/g, " ");
}

/** Small pure helper used by tests/callers for tab labels without i18n context. */
export function boardTabLabelKey(tab: BoardTab): `board.tab.${BoardTab}` {
  return `board.tab.${tab}`;
}

export function boardKindLabelKey(kind: TaskKind): `kind.${TaskKind}` {
  return `kind.${kind}`;
}

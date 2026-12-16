import * as React from "react";
import {
  ChevronDown,
  ChevronRight,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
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
import { localizedError, isNetworkError } from "./errors";
import { TaskCreateDialog } from "./TaskCreateDialog";
import type {
  BoardCardView,
  BoardChildView,
  BoardQueryParams,
  BoardSnapshotView,
  BoardTab,
  HubApi,
  TaskKind,
  TaskStatus,
} from "./types";
import type { HubPermissions } from "./permissions";

const DEFAULT_TABS: BoardTab[] = ["queued", "in_progress", "failed", "done"];

export interface BoardViewProps {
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

export function BoardView({ api, projectId, permissions, onSelectTask }: BoardViewProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const [activeTab, setActiveTab] = React.useState<BoardTab>("queued");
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

  const query: BoardQueryParams = React.useMemo(
    () => ({
      tab: activeTab,
      ...(trimmedSearch ? { q: trimmedSearch } : {}),
      ...(priority !== undefined ? { priority } : {}),
      ...(expansionTouched ? { expanded: expandedIds } : {}),
    }),
    // expandedIds array identity changes only when toggled; join keeps memo stable.
    [activeTab, trimmedSearch, priority, expansionTouched, expandedIds.join("|")],
  );

  const queryKey = React.useMemo(
    () => [...queryKeys.board(projectId), query] as const,
    [projectId, query],
  );
  const querySignature = React.useMemo(() => JSON.stringify(queryKey), [queryKey]);

  const boardQuery = useQuery({
    queryKey,
    queryFn: () => api.getBoard(projectId, query),
    placeholderData: keepPreviousData,
  });
  const snapshot: BoardSnapshotView | null = boardQuery.data ?? null;

  React.useEffect(() => {
    // Reset pagination extras and expansion when switching project.
    setExpandedIds([]);
    setExpansionTouched(false);
    setExtraItems([]);
    setExtraNextCursor(undefined);
    setExtraHasMore(null);
    setPageError(null);
    setCreatedNotice(false);
  }, [projectId]);

  React.useEffect(() => {
    setExtraItems([]);
    setExtraNextCursor(undefined);
    setExtraHasMore(null);
    setPageError(null);
  }, [querySignature]);

  const lastUpdatedAtRef = React.useRef(boardQuery.dataUpdatedAt);
  React.useEffect(() => {
    if (lastUpdatedAtRef.current === boardQuery.dataUpdatedAt) return;
    lastUpdatedAtRef.current = boardQuery.dataUpdatedAt;
    setExtraItems([]);
    setExtraNextCursor(undefined);
    setExtraHasMore(null);
  }, [boardQuery.dataUpdatedAt]);

  const handleToggleGoal = (cardId: string, currentlyExpanded: boolean) => {
    setExpansionTouched(true);
    setExpandedIds((previous) => {
      if (currentlyExpanded) return previous.filter((id) => id !== cardId);
      return previous.includes(cardId) ? previous : [...previous, cardId];
    });
  };

  const nextCursor = extraHasMore === null ? snapshot?.next_cursor : extraNextCursor;
  const hasMore = extraHasMore === null ? Boolean(snapshot?.has_more) : extraHasMore;

  const handleLoadMore = async () => {
    if (!nextCursor || loadingMore) return;
    setLoadingMore(true);
    try {
      const result = await api.getBoard(projectId, {
        ...query,
        cursor: nextCursor,
      });
      setExtraItems((previous) => {
        const seen = new Set(previous.map((item) => item.id));
        return [...previous, ...result.items.filter((item) => !seen.has(item.id))];
      });
      setExtraNextCursor(result.next_cursor);
      setExtraHasMore(result.has_more);
      setPageError(null);
    } catch (caught) {
      setPageError(caught);
    } finally {
      setLoadingMore(false);
    }
  };

  const handleTaskCreated = () => {
    setCreatedNotice(true);
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
  };

  const items = React.useMemo(() => {
    const base = snapshot?.items ?? [];
    if (extraItems.length === 0) return base;
    const seen = new Set(base.map((item) => item.id));
    return [...base, ...extraItems.filter((item) => !seen.has(item.id))];
  }, [snapshot?.items, extraItems]);

  const counts = snapshot?.counts ?? {
    queued: 0,
    in_progress: 0,
    failed: 0,
    done: 0,
    cancelled: 0,
    total: 0,
  };
  const tabItems = items.filter((item) => item.tab === activeTab);
  const hasActiveFilter = Boolean(trimmedSearch) || priority !== undefined;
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
            onValueChange={(value) => setActiveTab(value as BoardTab)}
            className="min-w-0"
          >
            <TabsList aria-label={t("board.tabs.aria")}>
              {DEFAULT_TABS.map((tab) => (
                <TabsTrigger
                  key={tab}
                  value={tab}
                  data-board-tab={tab}
                  data-tab-count={counts[tab]}
                  className="gap-1.5 motion-reduce:transition-none"
                >
                  <span>{t(`board.tab.${tab}`)}</span>
                  <Badge
                    variant={activeTab === tab ? "brand" : "outline"}
                    data-board-tab-badge={tab}
                    className="px-1.5 py-0 text-[10px]"
                  >
                    {i18n.formatNumber(counts[tab])}
                  </Badge>
                </TabsTrigger>
              ))}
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
            {t("task.createDone")}
          </p>
        ) : null}
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-2">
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
              <span className={cn("inline-flex items-center gap-1 rounded-sm border px-1.5 py-0.5", tabTone[activeTab])}>
                {t(`board.tab.${activeTab}`)}
              </span>
              {activeTab === "cancelled" ? null : (
                <span data-board-shown={tabItems.length} data-board-total={counts[activeTab]}>
                  {t("board.pagination", {
                    shown: i18n.formatNumber(tabItems.length),
                    total: i18n.formatNumber(counts[activeTab]),
                  })}
                </span>
              )}
              {boardQuery.isFetching ? <span role="status">{t("common.loading")}</span> : null}
            </div>
            <ul
              role="list"
              aria-label={t(`board.tab.${activeTab}`)}
              className="grid gap-2"
              data-board-list={activeTab}
            >
              {tabItems.map((item) => (
                <BoardCard
                  key={item.id}
                  item={item}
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
  item: BoardCardView;
  readOnlyProject: boolean;
  onSelect: () => void;
  onToggleGoal: () => void;
}

function BoardCard({ item, readOnlyProject, onSelect, onToggleGoal }: BoardCardProps) {
  const { t, formatNumber } = useHubI18n();
  const showChildren = item.is_goal && item.expanded && item.children.length > 0;
  return (
    <li
      data-board-card={item.id}
      data-tab={item.tab}
      data-goal={item.is_goal ? "true" : "false"}
      className={cn(
        "rounded-md border bg-panel shadow-[var(--atrium-shadow-panel)] motion-reduce:transition-none",
        item.needs_attention || item.attention_child_count > 0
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
            {item.needs_attention ? (
              <Badge
                variant="warning"
                data-board-attention="true"
                title={item.needs_attention_reason}
              >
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
          {item.needs_attention_reason ? (
            <span className="mt-1 block text-xs text-warning">
              {t("board.reason", { reason: item.needs_attention_reason })}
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
          {item.children.map((child) => (
            <BoardChild key={child.id} child={child} />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

function BoardChild({ child }: { child: BoardChildView }) {
  const { t } = useHubI18n();
  return (
    <li
      data-board-child={child.id}
      data-child-status={child.status}
      className={cn(
        "flex flex-wrap items-center gap-1.5 rounded-sm border px-2 py-1 text-xs motion-reduce:transition-none",
        child.needs_attention ? "border-warning-border bg-warning-bg/40" : "border-subtle bg-panel",
      )}
    >
      <span className="min-w-0 flex-1 truncate text-primary">{child.title}</span>
      <Badge variant={statusTone[child.status]}>{t(`status.${child.status}`)}</Badge>
      {child.priority !== 0 ? (
        <Badge variant="outline">{t("board.priorityValue", { priority: child.priority })}</Badge>
      ) : null}
      {child.needs_attention ? (
        <Badge variant="warning" data-board-attention="child" title={child.needs_attention_reason}>
          {t("board.needsAttention")}
        </Badge>
      ) : null}
      {child.needs_attention_reason ? (
        <span className="w-full text-warning">
          {t("board.reason", { reason: child.needs_attention_reason })}
        </span>
      ) : null}
    </li>
  );
}

/** Small pure helper used by tests/callers for tab labels without i18n context. */
export function boardTabLabelKey(tab: BoardTab): `board.tab.${BoardTab}` {
  return `board.tab.${tab}`;
}

export function boardKindLabelKey(kind: TaskKind): `kind.${TaskKind}` {
  return `kind.${kind}`;
}

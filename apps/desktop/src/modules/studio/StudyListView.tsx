import * as React from "react";
import { FilePlus2, Plus, RefreshCw, Search } from "lucide-react";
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
import { newIdempotencyKey } from "../../lib/api/idempotency";
import { localizedError, isNetworkError, isRevokedError } from "./errors";
import { studyStateBadge, writeDeniedMessage } from "./helpers";
import { useStudioI18n } from "./i18n";
import type { StudioPermissions } from "./permissions";
import type {
  DesignStudyDetailView,
  DesignStudyStatus,
  StudioApi,
  StudioProjectView,
  StudioRealtimeEvent,
} from "./types";

const STATUS_FILTERS: DesignStudyStatus[] = [
  "draft",
  "brief_ready",
  "generating",
  "rendering",
  "awaiting_decision",
  "failed",
  "approved",
  "rejected",
];

function statusLabelKey(status: DesignStudyStatus) {
  switch (status) {
    case "brief_ready":
      return "studio.state.brief_approved" as const;
    case "awaiting_decision":
      return "studio.state.variants_ready" as const;
    case "failed":
      return "studio.state.generation_failed" as const;
    default:
      return `studio.state.${status}` as const;
  }
}

export interface StudyDraft {
  title: string;
  brief: string;
  submission?: { title: string; brief: string; key: string };
}

export interface StudyListViewProps {
  api: StudioApi;
  project: StudioProjectView;
  permissions: StudioPermissions;
  draft?: StudyDraft;
  onDraftChange: (draft?: StudyDraft) => void;
  onOpenStudy: (studyId: string) => void;
  onStudyCreated?: (study: DesignStudyDetailView) => void;
  subscribeEvents?: (listener: (event: StudioRealtimeEvent) => void) => () => void;
}

export function StudyListView({
  api,
  project,
  permissions,
  draft,
  onDraftChange,
  onOpenStudy,
  onStudyCreated,
  subscribeEvents,
}: StudyListViewProps) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [studies, setStudies] = React.useState<DesignStudyDetailView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [loadingMore, setLoadingMore] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const [nextCursor, setNextCursor] = React.useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = React.useState(false);
  const [search, setSearch] = React.useState("");
  const [statusFilter, setStatusFilter] = React.useState<DesignStudyStatus | "">("");
  const [reloadKey, setReloadKey] = React.useState(0);
  const [createOpen, setCreateOpen] = React.useState(false);
  const { title = "", brief = "" } = draft ?? {};
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<unknown>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);
  const listVersion = React.useRef(0);
  const activeRequest = React.useRef<string | null>(null);

  React.useLayoutEffect(() => {
    setCreating(false);
    return () => { activeRequest.current = null; };
  }, [api, project.id]);

  React.useEffect(() => {
    const version = ++listVersion.current;
    setLoading(true);
    setLoadingMore(false);
    setHasMore(false);
    setNextCursor(undefined);
    setError(null);
    api
      .listStudies(project.id, {
        limit: 50,
        ...(statusFilter ? { status: statusFilter } : {}),
        ...(search.trim() ? { q: search.trim() } : {}),
      })
      .then((page) => {
        if (version !== listVersion.current) return;
        setStudies(page.items);
        setHasMore(Boolean(page.has_more && page.next_cursor));
        setNextCursor(page.next_cursor);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (version !== listVersion.current) return;
        setError(caught);
        setStudies([]);
        setHasMore(false);
        setNextCursor(undefined);
        setLoading(false);
      });
    return () => {
      // Invalidate outstanding pages too, including a failed page from a previous filter.
      ++listVersion.current;
    };
  }, [api, project.id, statusFilter, search, reloadKey]);

  React.useEffect(() => {
    if (!subscribeEvents) return undefined;
    return subscribeEvents((event) => {
      if (!event || typeof event.type !== "string" || !event.type.startsWith("design.")) return;
      if (event.project_id && event.project_id !== project.id) return;
      setReloadKey((key) => key + 1);
    });
  }, [project.id, subscribeEvents]);

  const loadMore = async () => {
    if (!nextCursor || loading || loadingMore) return;
    const version = listVersion.current;
    setLoadingMore(true);
    try {
      const page = await api.listStudies(project.id, {
        limit: 50,
        cursor: nextCursor,
        ...(statusFilter ? { status: statusFilter } : {}),
        ...(search.trim() ? { q: search.trim() } : {}),
      });
      if (version !== listVersion.current) return;
      setStudies((previous) => {
        const seen = new Set(previous.map((study) => study.id));
        return [...previous, ...page.items.filter((study) => !seen.has(study.id))];
      });
      setHasMore(Boolean(page.has_more && page.next_cursor));
      setNextCursor(page.next_cursor);
    } catch (caught) {
      if (version === listVersion.current) setError(caught);
    } finally {
      if (version === listVersion.current) setLoadingMore(false);
    }
  };

  const openDraft = () => {
    setValidationError(null);
    setCreateError(null);
    setCreateOpen(true);
  };

  const submitCreate = async () => {
    if (activeRequest.current || !permissions.canWriteDesign) return;
    if (!title.trim()) {
      setValidationError(t("studio.studies.briefRequired"));
      return;
    }
    if (!brief.trim()) {
      setValidationError(t("studio.studies.briefBodyRequired"));
      return;
    }
    const input = { title: title.trim(), brief: brief.trim() };
    const prior = draft?.submission;
    const key = prior && prior.title === input.title && prior.brief === input.brief
      ? prior.key : newIdempotencyKey();
    activeRequest.current = key;
    onDraftChange({ title, brief, submission: { ...input, key } });
    setValidationError(null);
    setCreateError(null);
    setCreating(true);
    try {
      // The create-study endpoint auto-approves the brief and queues deterministic automatic
      // generation (2-3 variants); no manual Approve brief click is required.
      const snapshot = await api.createStudy(project.id, input, key);
      if (activeRequest.current !== key) return;
      if (snapshot.study.project_id !== project.id || !snapshot.study.id) {
        throw new Error("Invalid study response");
      }
      setCreateOpen(false);
      onDraftChange();
      onStudyCreated?.(snapshot.study);
      onOpenStudy(snapshot.study.id);
    } catch (caught) {
      if (activeRequest.current === key) setCreateError(caught);
    } finally {
      if (activeRequest.current === key) {
        activeRequest.current = null;
        setCreating(false);
      }
    }
  };

  const stateKind = isRevokedError(error)
    ? "revoked"
    : isNetworkError(error)
      ? "offline"
      : "error";
  const filtered = Boolean(search.trim() || statusFilter);

  return (
    <div data-studies-view="true" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div
        role="toolbar"
        aria-label={t("studio.studies.heading")}
        className="flex shrink-0 flex-wrap items-center gap-1.5 border-b border-subtle bg-toolbar px-2 py-1.5"
      >
        <h2 className="text-base font-semibold text-primary">{t("studio.studies.heading")}</h2>
        <div className="relative ml-1 inline-flex items-center">
          <Search className="pointer-events-none absolute left-1.5 size-3 text-muted" aria-hidden="true" />
          <Input
            aria-label={t("studio.studies.searchLabel")}
            placeholder={t("studio.studies.searchPlaceholder")}
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            className="w-44 pl-6"
            data-studies-search="true"
          />
        </div>
        <label htmlFor="studio-status-filter" className="sr-only">
          {t("studio.studies.statusFilter")}
        </label>
        <Select
          id="studio-status-filter"
          aria-label={t("studio.studies.statusFilter")}
          value={statusFilter}
          onChange={(event) => setStatusFilter(event.target.value as DesignStudyStatus | "")}
          wrapperClassName="w-40"
        >
          <option value="">{t("studio.studies.status.all")}</option>
          {STATUS_FILTERS.map((status) => (
            <option key={status} value={status}>
              {t(statusLabelKey(status))}
            </option>
          ))}
        </Select>
        <div className="ml-auto flex items-center gap-1.5">
          {draft && !createOpen ? (
            <span className="text-xs text-secondary">{t("studio.studies.unsent")}</span>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setReloadKey((key) => key + 1)}
            aria-label={t("common.refresh")}
            className="motion-reduce:transition-none"
          >
            <RefreshCw className="size-3.5" aria-hidden="true" />
          </Button>
          {permissions.canWriteDesign ? (
            <Button
              variant="primary"
              size="sm"
              onClick={openDraft}
              data-studies-new="true"
              className="motion-reduce:transition-none"
            >
              <Plus className="size-3.5" aria-hidden="true" />
              {t("studio.studies.new")}
            </Button>
          ) : null}
        </div>
      </div>
      {project.status !== "archived" && !permissions.canWriteDesign && permissions.humanPrincipal ? (
        <p
          data-studies-write-gated="true"
          className="border-b border-subtle bg-panel-raised px-3 py-2 text-sm text-secondary"
        >
          {writeDeniedMessage(i18n, permissions.writeDeniedReason)}
        </p>
      ) : null}

      <div className="min-h-0 flex-1 overflow-auto p-2">
        {loading ? (
          <div role="status" className="flex items-center justify-center p-6 text-xs text-secondary">
            {t("studio.studies.loading")}
          </div>
        ) : error ? (
          <div
            role="alert"
            data-studies-state={stateKind}
            className="grid max-w-md gap-2 rounded-md border border-danger-border bg-panel p-3 text-xs"
          >
            <p className="font-semibold text-primary">
              {stateKind === "revoked"
                ? t("studio.session.revokedTitle")
                : stateKind === "offline"
                  ? t("studio.session.offlineTitle")
                  : t("studio.studies.error")}
            </p>
            <p className="text-secondary">
              {stateKind === "revoked"
                ? t("studio.session.revokedBody")
                : stateKind === "offline"
                  ? t("studio.session.offlineBody")
                  : localizedError(i18n, error)}
            </p>
            <div>
              <Button
                variant="primary"
                size="sm"
                onClick={() => setReloadKey((key) => key + 1)}
                className="motion-reduce:transition-none"
              >
                <RefreshCw className="size-3.5" aria-hidden="true" />
                {t("common.retry")}
              </Button>
            </div>
          </div>
        ) : studies.length === 0 ? (
          <div
            data-studies-state={filtered ? "empty-filtered" : "empty"}
            className="grid max-w-sm gap-2 rounded-md border border-dashed border-default bg-panel p-4 text-xs text-secondary"
          >
            <p className="inline-flex items-center gap-1.5 font-medium text-primary">
              <FilePlus2 className="size-4 text-muted" aria-hidden="true" />
              {filtered ? t("studio.studies.emptyFiltered") : t("studio.studies.empty")}
            </p>
            {!filtered && permissions.canWriteDesign ? (
              <div>
                <Button
                  variant="primary"
                  size="sm"
                  onClick={openDraft}
                  className="motion-reduce:transition-none"
                >
                  <Plus className="size-3.5" aria-hidden="true" />
                  {t("studio.studies.new")}
                </Button>
              </div>
            ) : null}
          </div>
        ) : (
          <div className="grid gap-2">
            <ul className="grid gap-1.5" data-studies-list="true">
              {studies.map((study) => (
                <li key={study.id}>
                  <button
                    type="button"
                    data-study-id={study.id}
                    data-study-state={study.state}
                    aria-label={t("studio.studies.open", { title: study.title })}
                    onClick={() => onOpenStudy(study.id)}
                    className="grid w-full gap-1 rounded-md border border-subtle bg-panel px-2.5 py-2 text-left transition-colors hover:border-default hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
                  >
                    <span className="flex flex-wrap items-center gap-1.5">
                      <span className="min-w-0 text-base font-semibold text-primary [overflow-wrap:anywhere]">{study.title}</span>
                      <Badge variant={studyStateBadge(study.state)}>
                        {t(`studio.state.${study.state}` as const)}
                      </Badge>
                      <span className="ml-auto font-mono text-xs text-muted">
                        {t("studio.studies.revision", { revision: study.revision })}
                      </span>
                    </span>
                    <span className="line-clamp-2 text-sm leading-relaxed text-secondary [overflow-wrap:anywhere]">
                      {study.brief?.trim() ? study.brief : t("studio.studies.noBrief")}
                    </span>
                    <span className="text-xs text-muted">
                      {t("studio.studies.updated", { date: i18n.formatDate(study.updated_at) })}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            {hasMore ? (
              <div>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={loadingMore}
                  onClick={() => void loadMore()}
                  className="motion-reduce:transition-none"
                >
                  {loadingMore ? t("studio.studies.loadingMore") : t("studio.studies.loadMore")}
                </Button>
              </div>
            ) : null}
          </div>
        )}
      </div>

      <Dialog open={createOpen} onOpenChange={(open) => {
        if (!activeRequest.current) setCreateOpen(open);
      }}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("studio.studies.createTitle")}</DialogTitle>
            <DialogDescription>{t("studio.studies.createDesc")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-create-title">
              {t("studio.studies.nameLabel")}
              <Input
                id="studio-create-title"
                value={title}
                disabled={creating}
                onChange={(event) => {
                  onDraftChange({ ...draft, title: event.target.value, brief });
                  setValidationError(null);
                  setCreateError(null);
                }}
                placeholder={t("studio.studies.namePlaceholder")}
                maxLength={200}
                required
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="studio-create-brief">
              {t("studio.studies.briefLabel")}
              <Textarea
                id="studio-create-brief"
                rows={5}
                value={brief}
                disabled={creating}
                onChange={(event) => {
                  onDraftChange({ ...draft, title, brief: event.target.value });
                  setValidationError(null);
                  setCreateError(null);
                }}
                placeholder={t("studio.studies.briefPlaceholder")}
                maxLength={16000}
                required
              />
            </label>
            {validationError ? (
              <p role="alert" className="text-xs text-danger">
                {validationError}
              </p>
            ) : null}
            {createError ? (
              <p role="alert" className="text-xs text-danger">
                {localizedError(i18n, createError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => {
                onDraftChange();
                setCreateOpen(false);
              }}
              disabled={creating}
              className="motion-reduce:transition-none"
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => void submitCreate()}
              disabled={creating}
              className="motion-reduce:transition-none"
            >
              {creating ? t("studio.studies.creating") : t("studio.studies.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

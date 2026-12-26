import * as React from "react";
import { FolderGit2, PenTool, RefreshCw, ShieldAlert } from "lucide-react";
import {
  Badge,
  Button,
  Select,
  ThemeProvider,
  cn,
  type CustomThemeInput,
} from "@atrium/ui";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { WorkspaceHeader } from "../WorkspaceHeader";
import { useStudioI18n, StudioI18nProvider } from "./i18n";
import { deriveStudioPermissions, principalHasScope } from "./permissions";
import { StudyDetail } from "./StudyDetail";
import { StudyListView, type StudyDraft } from "./StudyListView";
import type {
  CreateDesignHandoffResponse,
  StudioApi,
  StudioLocale,
  StudioProjectView,
  StudioRuntimeContext,
  StudioSessionView,
  StudioThemeContext,
  StudioVisualProofComponent,
  StudioVisualProofContext,
} from "./types";

export interface StudioModuleProps {
  /** Injectable design API adapter (fetch transport or test fake). */
  api: StudioApi;
  /** Fallback locale; runtime.locale wins when provided here and in props. */
  locale?: StudioLocale;
  initialProjectId?: string;
  initialStudyId?: string;
  initialVariantId?: string;
  /** Source supplied by the shell; study responses do not include Brief links. */
  briefSource?: { projectId: string; studyId: string; briefId: string; screenId?: string };
  onOpenBrief?: (projectId: string, briefId?: string, screenId?: string) => void;
  /** Injected shell runtime context (preloaded session/projects, navigation, connection slot). */
  runtime?: StudioRuntimeContext;
  /** Injectable theme wrapper/controlled preference for the Studio subtree. */
  theme?: StudioThemeContext;
  /** Optional P5-06 VisualProofCompare component (from @atrium/ui) mounted in the Proof panel. */
  visualProofCompare?: StudioVisualProofComponent;
  /** Optional custom visual proof slot (node or render function). */
  visualProofSlot?: React.ReactNode | ((ctx: StudioVisualProofContext) => React.ReactNode);
  /** Active generation/render fallback refresh in ms (0 disables; default 15 seconds). */
  pollIntervalMs?: number;
  onHandoffCreated?: (response: CreateDesignHandoffResponse) => void;
  /** Notified when the active study snapshot changes (e.g. for shell realtime caches). */
  onStudyUpdated?: (study: import("./types").DesignStudyDetailView) => void;
  className?: string;
}

interface Notice {
  key: "studio.studies.created";
  studyId: string;
}

function ThemeBoundary({
  theme,
  children,
}: {
  theme?: StudioThemeContext;
  children: React.ReactNode;
}) {
  if (theme?.provider) {
    const Provider = theme.provider;
    return <Provider>{children}</Provider>;
  }
  if (theme?.preference) {
    return (
      <ThemeProvider
        defaultTheme={theme.preference}
        customThemes={theme.customThemes as readonly CustomThemeInput[] | undefined}
      >
        {children}
      </ThemeProvider>
    );
  }
  return <>{children}</>;
}

export function StudioModule(props: StudioModuleProps) {
  const {
    api,
    initialProjectId,
    initialStudyId,
    runtime,
    theme,
    visualProofCompare,
    visualProofSlot,
    pollIntervalMs,
    onHandoffCreated,
    onStudyUpdated,
    className,
  } = props;
  const locale = props.locale ?? runtime?.locale ?? "en";

  return (
    <ThemeBoundary theme={theme}>
      <StudioI18nProvider locale={locale}>
        <StudioShell
          key={JSON.stringify([initialProjectId, runtime?.session?.account.id, runtime?.session?.principal.kind])}
          api={api}
          locale={locale}
          initialProjectId={initialProjectId}
          initialStudyId={initialStudyId}
          initialVariantId={props.initialVariantId}
          briefSource={props.briefSource}
          onOpenBrief={props.onOpenBrief}
          runtime={runtime}
          visualProofCompare={visualProofCompare}
          visualProofSlot={visualProofSlot}
          pollIntervalMs={pollIntervalMs ?? 15_000}
          onHandoffCreated={onHandoffCreated}
          onStudyUpdated={onStudyUpdated}
          className={className}
        />
      </StudioI18nProvider>
    </ThemeBoundary>
  );
}

function StudioShell({
  api,
  locale,
  initialProjectId,
  initialStudyId,
  initialVariantId,
  briefSource,
  onOpenBrief,
  runtime,
  visualProofCompare,
  visualProofSlot,
  pollIntervalMs,
  onHandoffCreated,
  onStudyUpdated,
  className,
}: {
  api: StudioApi;
  locale: StudioLocale;
  initialProjectId?: string;
  initialStudyId?: string;
  initialVariantId?: string;
  briefSource?: StudioModuleProps["briefSource"];
  onOpenBrief?: StudioModuleProps["onOpenBrief"];
  runtime?: StudioRuntimeContext;
  visualProofCompare?: StudioVisualProofComponent;
  visualProofSlot?: React.ReactNode | ((ctx: StudioVisualProofContext) => React.ReactNode);
  pollIntervalMs: number;
  onHandoffCreated?: (response: CreateDesignHandoffResponse) => void;
  onStudyUpdated?: StudioModuleProps["onStudyUpdated"];
  className?: string;
}) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const injectedSession = runtime?.session;
  const injectedProjects = runtime?.projects;

  const [session, setSession] = React.useState<StudioSessionView | null | undefined>(
    injectedSession !== undefined ? injectedSession : undefined,
  );
  const [projects, setProjects] = React.useState<StudioProjectView[] | undefined>(
    injectedProjects,
  );
  const [loading, setLoading] = React.useState(
    injectedSession === undefined || injectedProjects === undefined,
  );
  const [bootstrapError, setBootstrapError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [selectedProjectId, setSelectedProjectId] = React.useState<string | undefined>(
    initialProjectId,
  );
  const [selectedStudyId, setSelectedStudyId] = React.useState<string | undefined>(initialStudyId);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  // Keep unsent text in this window only. Study details replace the list, so
  // the list itself cannot own a draft after a user dismisses the dialog.
  const [drafts, setDrafts] = React.useState(() => new Map<string, StudyDraft>());

  React.useEffect(() => {
    resetForRuntime();
    setBootstrapError(null);
    let cancelled = false;

    const load = async () => {
      const needsSession = injectedSession === undefined;
      const needsProjects = injectedProjects === undefined;
      if (!needsSession && !needsProjects) {
        setSession(injectedSession ?? null);
        setProjects(injectedProjects ?? []);
        setLoading(false);
        return;
      }
      setLoading(true);
      try {
        let nextSession = injectedSession;
        if (needsSession) {
          nextSession = await api.getSession();
          if (cancelled) return;
          setSession(nextSession);
        }
        if (!nextSession) {
          if (needsProjects) setProjects([]);
          setLoading(false);
          return;
        }
        if (nextSession.principal.kind === "agent_token") {
          // Agent/worker tokens are denied all design routes; do not call project APIs.
          if (needsProjects) setProjects([]);
          setLoading(false);
          return;
        }
        if (needsProjects) {
          const nextProjects = await api.listProjects();
          if (cancelled) return;
          setProjects(nextProjects);
        }
        setLoading(false);
      } catch (caught) {
        if (cancelled) return;
        setBootstrapError(caught);
        setLoading(false);
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, injectedSession, injectedProjects, reloadKey]);

  function resetForRuntime() {
    setNotice(null);
    if (injectedSession !== undefined) setSession(injectedSession);
    else setSession(undefined);
    if (injectedProjects !== undefined) setProjects(injectedProjects);
    else setProjects(undefined);
    setSelectedStudyId(initialStudyId);
  }

  const projectList = projects ?? [];

  React.useEffect(() => {
    if (initialStudyId) setSelectedStudyId(initialStudyId);
  }, [initialStudyId]);

  const previousInitialProjectRef = React.useRef(initialProjectId);
  React.useEffect(() => {
    if (previousInitialProjectRef.current === initialProjectId) return;
    previousInitialProjectRef.current = initialProjectId;
    if (initialProjectId && projectList.some((project) => project.id === initialProjectId)) {
      setSelectedProjectId(initialProjectId);
    }
  }, [initialProjectId, projectList]);

  React.useEffect(() => {
    setSelectedProjectId((previous) => {
      const candidates = [previous, initialProjectId].filter((id): id is string => Boolean(id));
      for (const candidate of candidates) {
        if (projectList.some((project) => project.id === candidate)) return candidate;
      }
      const active = projectList.find((project) => project.status === "active");
      return active?.id ?? projectList[0]?.id;
    });
  }, [projectList, initialProjectId]);

  const selectedProject =
    projectList.find((project) => project.id === selectedProjectId) ?? projectList[0];
  // An injected token's permissions can change while the account stays the same.
  // Apply them on this render, before the bootstrap effect updates its snapshot.
  const activeSession = injectedSession === undefined ? session : injectedSession;
  const permissions = React.useMemo(
    () => deriveStudioPermissions(activeSession, selectedProject),
    [activeSession, selectedProject],
  );
  const draftKey = JSON.stringify([session?.account.id, session?.principal.kind, selectedProject?.id]);
  const draft = permissions.canWriteDesign ? drafts.get(draftKey) : undefined;
  const dirty = Boolean(draft);
  const onDirtyChange = runtime?.onDraftDirtyChange;
  React.useEffect(() => {
    onDirtyChange?.(dirty);
    return () => onDirtyChange?.(false);
  }, [dirty, onDirtyChange]);

  const openTask = React.useMemo(() => {
    if (runtime?.openTask) {
      return (taskId: string, projectId?: string) =>
        runtime.openTask?.(taskId, projectId ?? selectedProject?.id);
    }
    if (runtime?.openModule) {
      return (taskId: string, projectId?: string) =>
        runtime.openModule?.("hub", { taskId, projectId: projectId ?? selectedProject?.id });
    }
    return undefined;
  }, [runtime, selectedProject?.id]);

  const bootstrapState = isRevokedError(bootstrapError)
    ? "revoked"
    : isNetworkError(bootstrapError)
      ? "offline"
      : "error";

  return (
    <div
      data-studio-module="studio"
      data-update-pending={dirty || undefined}
      data-studio-locale={locale}
      className={cn(
        "flex min-h-0 min-w-0 flex-1 flex-col bg-window text-primary",
        className,
      )}
    >
      <WorkspaceHeader
        workspace="design"
        icon={PenTool}
        heading={t("studio.title")}
        description={runtime?.projectSelectionInShell ? t("studio.subtitle") : undefined}
        actions={runtime?.connectionSlot !== undefined ? runtime.connectionSlot : (
          <span
            data-connection="online"
            title={t("studio.connection")}
            className="inline-flex items-center gap-1 rounded-full border border-success-border bg-success-bg px-1.5 py-0.5 text-sm text-success"
          >
            <span aria-hidden="true" className="size-1.5 rounded-full bg-success" />
            {t("studio.connection.online")}
          </span>
        )}
      >
        {!runtime?.projectSelectionInShell && <div className="flex min-w-0 items-center gap-1.5">
          <FolderGit2 className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
          <label htmlFor="studio-project-switcher" className="sr-only">
            {t("studio.project.label")}
          </label>
          <Select
            id="studio-project-switcher"
            aria-label={t("studio.project.switchLabel")}
            value={selectedProject?.id ?? ""}
            onChange={(event) => {
              if (runtime?.onSelectProject) {
                // The shell may defer this switch for a discard confirmation.
                runtime.onSelectProject(event.target.value);
                return;
              }
              setSelectedProjectId(event.target.value || undefined);
              setSelectedStudyId(undefined);
              setNotice(null);
            }}
            wrapperClassName="w-52"
            disabled={projectList.length === 0}
          >
            {projectList.length === 0 ? (
              <option value="">{t("studio.project.empty")}</option>
            ) : null}
            {projectList.map((project) => (
              <option key={project.id} value={project.id}>
                {project.status === "archived"
                  ? `${project.name} · ${t("studio.project.archived")}`
                  : project.name}
              </option>
            ))}
          </Select>
        </div>}
        {selectedProject?.status === "archived" ? (
          <Badge variant="warning" data-project-archived="true">
            {t("studio.project.archived")}
          </Badge>
        ) : null}
      </WorkspaceHeader>

      {notice && notice.studyId === selectedStudyId ? (
        <div
          role="status"
          aria-live="polite"
          data-studio-notice={notice.key}
          className="border-b border-success-border bg-success-bg px-3 py-1 text-sm text-success"
        >
          {t(notice.key)}
        </div>
      ) : null}
      {selectedProject?.status === "archived" ? (
        <div
          role="status"
          data-studio-readonly="true"
          className="border-b border-warning-border bg-warning-bg px-3 py-1 text-sm text-warning"
        >
          {t("studio.project.readOnly")}
        </div>
      ) : null}

      {loading ? (
        <div
          role="status"
          data-studio-state="loading"
          className="flex flex-1 items-center justify-center p-6 text-xs text-secondary"
        >
          {t("studio.loading")}
        </div>
      ) : bootstrapError ? (
        <div className="flex flex-1 items-center justify-center p-4">
          <div
            role="alert"
            data-studio-state={bootstrapState}
            className="grid max-w-md gap-2 rounded-md border border-danger-border bg-panel p-4 text-sm"
          >
            <h2 className="text-base font-semibold text-primary">
              {bootstrapState === "revoked"
                ? t("studio.session.revokedTitle")
                : bootstrapState === "offline"
                  ? t("studio.session.offlineTitle")
                  : t("common.error.generic")}
            </h2>
            <p className="text-xs text-secondary">
              {bootstrapState === "revoked"
                ? t("studio.session.revokedBody")
                : bootstrapState === "offline"
                  ? t("studio.session.offlineBody")
                  : localizedError(i18n, bootstrapError)}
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
        </div>
      ) : !session ? (
        <div className="flex flex-1 items-center justify-center p-4">
          <div
            role="alert"
            data-studio-state="revoked"
            className="grid max-w-md gap-2 rounded-md border border-danger-border bg-panel p-4 text-sm"
          >
            <h2 className="text-base font-semibold text-primary">
              {t("studio.session.revokedTitle")}
            </h2>
            <p className="text-xs text-secondary">{t("studio.session.revokedBody")}</p>
          </div>
        </div>
      ) : session.principal.kind === "agent_token" ? (
        <div className="flex flex-1 items-center justify-center p-4">
          <div
            role="alert"
            data-studio-state="human-only"
            className="grid max-w-md gap-2 rounded-md border border-warning-border bg-panel p-4 text-sm"
          >
            <h2 className="inline-flex items-center gap-2 text-base font-semibold text-primary">
              <ShieldAlert className="size-4 text-warning" aria-hidden="true" />
              {t("studio.session.humanOnlyTitle")}
            </h2>
            <p className="text-xs text-secondary">{t("studio.session.humanOnlyBody")}</p>
          </div>
        </div>
      ) : projectList.length === 0 || !selectedProject ? (
        <div
          data-studio-state="empty"
          className="m-3 grid gap-2 rounded-md border border-dashed border-default bg-panel p-4 text-sm text-secondary"
        >
          <p>{t("studio.project.empty")}</p>
        </div>
      ) : !permissions.designRead ? (
        <div className="flex flex-1 items-center justify-center p-4">
          <div
            role="alert"
            data-studio-state="forbidden"
            className="grid max-w-md gap-2 rounded-md border border-danger-border bg-panel p-4 text-sm"
          >
            <h2 className="text-base font-semibold text-primary">
              {t("common.error.forbidden")}
            </h2>
            <p className="text-xs text-secondary">
              {session.principal.kind === "pat" && !principalHasScope(session, "design:read")
                ? t("common.error.scope")
                : t("studio.session.humanOnlyBody")}
            </p>
          </div>
        </div>
      ) : selectedStudyId ? (
        <StudyDetail
          key={`${selectedProject.id}:${selectedStudyId}:${permissions.canReadHandoff}`}
          api={api}
          project={selectedProject}
          studyId={selectedStudyId}
          initialVariantId={selectedStudyId === initialStudyId ? initialVariantId : undefined}
          openLinkedBrief={runtime?.openBrief}
          configureDesigner={runtime?.configureDesigner}
          permissions={permissions}
          locale={locale}
          onBack={() => {
            setNotice(null);
            setSelectedStudyId(undefined);
          }}
          briefSource={briefSource}
          onOpenBrief={onOpenBrief}
          {...(openTask ? { onOpenTask: openTask } : {})}
          {...(visualProofCompare ? { visualProofCompare } : {})}
          {...(visualProofSlot !== undefined ? { visualProofSlot } : {})}
          pollIntervalMs={pollIntervalMs}
          {...(onHandoffCreated ? { onHandoffCreated } : {})}
          onStudyUpdated={(study) => {
            if (study.state !== "generating") {
              setNotice((current) => current?.studyId === study.id ? null : current);
            }
            onStudyUpdated?.(study);
          }}
          {...(runtime?.subscribeEvents ? { subscribeEvents: runtime.subscribeEvents } : {})}
        />
      ) : (
        <StudyListView
          key={`${draftKey}:${permissions.canWriteDesign}`}
          api={api}
          project={selectedProject}
          permissions={permissions}
          draft={draft}
          onDraftChange={next => setDrafts(previous => {
            const updated = new Map(previous);
            if (next && (next.title || next.brief)) updated.set(draftKey, next);
            else updated.delete(draftKey);
            return updated;
          })}
          onOpenStudy={(studyId) => {
            setSelectedStudyId(studyId);
          }}
          onStudyCreated={(study) => setNotice(study.state === "generating"
            ? { key: "studio.studies.created", studyId: study.id } : null)}
          {...(runtime?.subscribeEvents ? { subscribeEvents: runtime.subscribeEvents } : {})}
        />
      )}
    </div>
  );
}

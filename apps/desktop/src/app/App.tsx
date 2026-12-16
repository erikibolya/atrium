import * as React from "react";
import {
  Bell,
  ChevronDown,
  ExternalLink,
  FolderGit2,
  Layers,
  Plus,
  Search,
  StopCircle,
} from "lucide-react";
import {
  ActivityRail,
  AppShell,
  CommandPalette,
  CommandPaletteFooter,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPaletteSeparator,
  ConfirmDialog,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  IconButton,
  StatusBar,
  StatusBarItem,
  ThemePicker,
  ThemeProvider,
  TitleBar,
  ToastProvider,
  TooltipProvider,
  useTheme,
  useToast,
} from "@atrium/ui";
import { HubBoard } from "./hub-board";
import { TaskInspector } from "./inspector-panel";
import { ModulePlaceholder } from "./module-placeholder";
import { MODULES, moduleForLabel, moduleForWindowLabel } from "./modules";
import { MOCK_PROJECTS, MOCK_TASKS, type ModuleId } from "./mock-data";
import { resolveWindowLabel, type WindowLabel } from "./window";
import { RuntimeApp } from "./runtime/runtime-app";
import { isTauriRuntime, createTauriRuntime } from "../lib/runtime/tauri";
import type { DesktopRuntime, DesktopSettings } from "../lib/runtime/types";
import type { Locale } from "../lib/i18n";

type ProjectName = (typeof MOCK_PROJECTS)[number];

export interface AppProps {
  /** Override the window label instead of reading the URL (used by tests/storybook). */
  initialLabel?: WindowLabel;
  /**
   * Explicit desktop runtime (Tauri bridge or test fake). When omitted, the real Tauri runtime
   * is used inside a Tauri WebView; plain browser/jsdom renders the offline preview shell.
   */
  runtime?: DesktopRuntime;
  /** Override initial locale (tests/storybook); runtime normally persists locale in settings. */
  locale?: Locale;
  /** Cached settings loaded before React starts (Tauri bootstrap) to avoid theme flicker. */
  initialSettings?: DesktopSettings;
}

export function App({ initialLabel, runtime, locale, initialSettings }: AppProps = {}) {
  const windowLabel =
    initialLabel ??
    (typeof window !== "undefined"
      ? resolveWindowLabel(window.location.search, window.location.hash)
      : "hub");
  const resolvedRuntime = React.useMemo(
    () => runtime ?? (isTauriRuntime() ? createTauriRuntime() : null),
    [runtime],
  );

  if (resolvedRuntime) {
    return (
      <RuntimeApp
        windowLabel={windowLabel}
        runtime={resolvedRuntime}
        locale={locale}
        initialSettings={initialSettings}
      />
    );
  }

  return (
    <ThemeProvider defaultTheme="atrium-dark">
      <TooltipProvider delayDuration={300}>
        <ToastProvider>
          <AtriumDesktopShell windowLabel={windowLabel} />
        </ToastProvider>
      </TooltipProvider>
    </ThemeProvider>
  );
}

function AtriumDesktopShell({ windowLabel }: { windowLabel: WindowLabel }) {
  const { builtInThemes, setPreference } = useTheme();
  const { toast } = useToast();

  const [activeModule, setActiveModule] = React.useState<ModuleId>(
    () => moduleForWindowLabel(windowLabel).id,
  );
  const [selectedTaskId, setSelectedTaskId] = React.useState("task-142");
  const [project, setProject] = React.useState<ProjectName>(MOCK_PROJECTS[0]);
  const [inspectorOpen, setInspectorOpen] = React.useState(true);
  const [commandOpen, setCommandOpen] = React.useState(false);
  const [confirmStopOpen, setConfirmStopOpen] = React.useState(false);

  const selectedTask = MOCK_TASKS.find((task) => task.id === selectedTaskId) ?? MOCK_TASKS[0]!;
  const selectedModule = moduleForLabel(activeModule);

  React.useEffect(() => {
    document.title = selectedModule.id === "hub" ? "Atrium" : selectedModule.productName;
  }, [selectedModule]);

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setCommandOpen(true);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && ["1", "2", "3", "4"].includes(event.key)) {
        const nextModule = ["hub", "design", "capture", "brief"][Number(event.key) - 1];
        if (nextModule) {
          event.preventDefault();
          setActiveModule(moduleForLabel(nextModule).id);
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  const handleSelectModule = (id: string) => {
    setActiveModule(moduleForLabel(id).id);
  };

  const handleNewTask = () => {
    toast({
      title: "New task draft",
      description: "Task creation connects to the Atrium server API in P6-03.",
      variant: "default",
    });
  };

  const handleProjectChange = (next: string) => {
    const nextProject = MOCK_PROJECTS.find((item) => item === next);
    if (!nextProject || nextProject === project) return;
    setProject(nextProject);
    toast({
      title: "Project switched",
      description: `${nextProject} is now the active project (mock).`,
      variant: "success",
    });
  };

  const handleToggleInspector = () => setInspectorOpen((open) => !open);

  const handleConfirmStop = () => {
    setConfirmStopOpen(false);
    toast({
      title: "Stop requested",
      description: selectedTask.run
        ? `Run ${selectedTask.run.id} will stop at the next heartbeat (mock).`
        : "No active run was running (mock).",
      variant: "warning",
    });
  };

  const handlePaletteTheme = (themeId: string, themeName: string) => {
    setPreference(themeId);
    toast({
      title: `Theme set to ${themeName}`,
      description: "Atrium token variables were applied to the document root.",
      variant: "success",
    });
  };

  const railItems = MODULES.map((module) => {
    const Icon = module.icon;
    return {
      id: module.id,
      label: module.label,
      icon: <Icon aria-hidden="true" />,
      shortcut: module.shortcut,
      badge: module.id === "capture" ? 1 : undefined,
      ...(module.windowLabel
        ? { detachLabel: `Detach ${module.label} to a new window` }
        : {}),
    };
  });

  return (
    <>
      <AppShell
        titleBar={
          <TitleBar
            icon={
              <span
                data-slot="brand-mark"
                className="inline-flex size-5 items-center justify-center rounded-sm bg-brand text-on-brand"
              >
                <Layers className="size-3" aria-hidden="true" />
              </span>
            }
            title="Atrium"
            left={
              <>
                <span
                  aria-hidden="true"
                  className="mx-0.5 hidden h-4 w-px bg-subtle sm:inline-block"
                />
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button
                      type="button"
                      aria-label={`Switch project (current: ${project})`}
                      className="inline-flex h-6 max-w-44 items-center gap-1 rounded-sm border border-subtle bg-panel px-1.5 text-xs text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    >
                      <FolderGit2 className="size-3 shrink-0 text-muted" aria-hidden="true" />
                      <span className="truncate">{project}</span>
                      <ChevronDown className="size-3 shrink-0 text-muted" aria-hidden="true" />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start" className="w-52">
                    <DropdownMenuLabel>Project</DropdownMenuLabel>
                    <DropdownMenuRadioGroup value={project} onValueChange={handleProjectChange}>
                      {MOCK_PROJECTS.map((name) => (
                        <DropdownMenuRadioItem key={name} value={name}>
                          {name}
                        </DropdownMenuRadioItem>
                      ))}
                    </DropdownMenuRadioGroup>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      onSelect={() =>
                        toast({
                          title: "Project settings",
                          description: "Project administration lives in Hub settings (P6-03).",
                          variant: "default",
                        })
                      }
                    >
                      Project settings...
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </>
            }
            center={
              <button
                type="button"
                aria-label="Open command palette"
                aria-keyshortcuts="Control+K Meta+K"
                onClick={() => setCommandOpen(true)}
                className="hidden h-6 w-full max-w-md items-center gap-2 rounded-sm border border-subtle bg-panel px-2 text-xs text-muted transition-colors hover:border-default hover:bg-hover hover:text-secondary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring md:flex"
              >
                <Search className="size-3.5 shrink-0" aria-hidden="true" />
                <span className="truncate">Search projects, tasks, runs or run a command...</span>
                <kbd className="ml-auto shrink-0 rounded-sm border border-default bg-toolbar px-1 font-mono text-[10px] text-muted">
                  Ctrl K
                </kbd>
              </button>
            }
            right={
              <>
                <span
                  aria-label="Atrium Teal accent"
                  title="Atrium Teal accent"
                  className="hidden h-7 items-center gap-1.5 rounded-sm border border-default bg-panel-raised px-2 text-xs text-secondary lg:inline-flex"
                >
                  <span aria-hidden="true" className="size-2.5 rounded-full bg-brand" />
                  <span>Atrium Teal</span>
                </span>
                <IconButton
                  label="Notifications, 2 unread"
                  variant="ghost"
                  size="md"
                  className="relative"
                  onClick={() =>
                    toast({
                      title: "Notifications",
                      description:
                        "2 unread: review ready, capture upload failed. Realtime notifications arrive in P6-02.",
                      variant: "info",
                    })
                  }
                >
                  <Bell aria-hidden="true" />
                  <span
                    aria-hidden="true"
                    className="absolute right-1 top-1 size-1.5 rounded-full bg-brand"
                  />
                </IconButton>
                <ThemePicker />
              </>
            }
          />
        }
        activityRail={
          <ActivityRail
            items={railItems}
            activeId={activeModule}
            onSelect={handleSelectModule}
            onDetach={(id) => {
              const module = moduleForLabel(id);
              if (!module.windowLabel) return;
              toast({
                title: `Detach ${module.label} to a new window`,
                description: `Module windows open natively in the Tauri runtime (${module.windowLabel}).`,
                variant: "default",
              });
            }}
            expandLabel="Expand activity rail"
            collapseLabel="Collapse activity rail"
            footer={
              <button
                type="button"
                aria-label="Account: Erik Bolya"
                onClick={() =>
                  toast({
                    title: "Signed in as Erik Bolya",
                    description: "Owner · mock profile. Auth and profiles land in P6-01 integration.",
                    variant: "default",
                  })
                }
                className="flex size-7 items-center justify-center rounded-full border border-default bg-panel-raised text-[10px] font-semibold text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
              >
                EB
              </button>
            }
          />
        }
        inspector={
          inspectorOpen ? (
            <TaskInspector
              task={selectedTask}
              onStopRun={() => setConfirmStopOpen(true)}
              onInspectActions={() =>
                toast({
                  title: "Inspector actions",
                  description: "Pin, copy task link and open in Hub are wired in P6-03.",
                  variant: "default",
                })
              }
            />
          ) : undefined
        }
        statusBar={
          <StatusBar
            left={
              <>
                <StatusBarItem tone="success" dot>
                  Connected
                </StatusBarItem>
                <StatusBarItem className="hidden sm:inline-flex">server: local mock</StatusBarItem>
              </>
            }
            center={
              selectedTask.run ? (
                <StatusBarItem tone="info" dot>
                  {`Run ${selectedTask.run.id} · ${selectedTask.run.phase} · ${selectedTask.run.progress}%`}
                </StatusBarItem>
              ) : (
                <StatusBarItem>No active run</StatusBarItem>
              )
            }
            right={
              <>
                <StatusBarItem tone="warning" dot className="hidden sm:inline-flex">
                  1 draft
                </StatusBarItem>
                <StatusBarItem>Workers 2/3</StatusBarItem>
                <StatusBarItem className="hidden md:inline-flex">v0.1.0-dev</StatusBarItem>
                <StatusBarItem icon={<Layers aria-hidden="true" />}>100%</StatusBarItem>
              </>
            }
          />
        }
      >
        {activeModule === "hub" ? (
          <HubBoard
            selectedTaskId={selectedTaskId}
            onSelectTask={setSelectedTaskId}
            onNewTask={handleNewTask}
            inspectorOpen={inspectorOpen}
            onToggleInspector={handleToggleInspector}
          />
        ) : (
          <ModulePlaceholder
            module={selectedModule}
            onBackToHub={() => setActiveModule("hub")}
          />
        )}
      </AppShell>

      <CommandPalette open={commandOpen} onOpenChange={setCommandOpen}>
        <CommandPaletteInput placeholder="Type a command or search..." />
        <CommandPaletteList>
          <CommandPaletteGroup heading="Navigation">
            {MODULES.map((module) => {
              const Icon = module.icon;
              return (
                <CommandPaletteItem
                  key={module.id}
                  icon={<Icon aria-hidden="true" />}
                  shortcut={module.shortcut}
                  onSelect={() => handleSelectModule(module.id)}
                >
                  {module.id === "hub" ? "Go to Hub" : `Open ${module.productName}`}
                </CommandPaletteItem>
              );
            })}
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading="Open in new window">
            {MODULES.filter((module) => module.windowLabel !== null).map((module, index) => (
              <CommandPaletteItem
                key={`detach-${module.id}`}
                value={`detach new window open in new window ${index}`}
                icon={<ExternalLink aria-hidden="true" />}
                onSelect={() => {
                  toast({
                    title: `Detach ${module.label} to a new window`,
                    description: `Module windows open natively in the Tauri runtime (${module.windowLabel}).`,
                    variant: "default",
                  });
                }}
              >
                {`Detach ${module.productName} to a new window`}
              </CommandPaletteItem>
            ))}
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading="Actions">
            <CommandPaletteItem icon={<Plus aria-hidden="true" />} onSelect={handleNewTask}>
              New task
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<Layers aria-hidden="true" />}
              shortcut="Ctrl I"
              onSelect={handleToggleInspector}
            >
              Toggle inspector
            </CommandPaletteItem>
            {selectedTask.run ? (
              <CommandPaletteItem
                icon={<StopCircle aria-hidden="true" />}
                onSelect={() => setConfirmStopOpen(true)}
              >
                Stop active run
              </CommandPaletteItem>
            ) : null}
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading="Appearance">
            {builtInThemes.map((theme) => (
              <CommandPaletteItem
                key={theme.id}
                icon={
                  <span
                    aria-hidden="true"
                    className="inline-flex size-3.5 rounded-sm border border-default bg-brand"
                  />
                }
                onSelect={() => handlePaletteTheme(theme.id, theme.name)}
              >
                {`Switch to ${theme.name}`}
              </CommandPaletteItem>
            ))}
          </CommandPaletteGroup>
        </CommandPaletteList>
        <CommandPaletteFooter>
          <span>↑↓ Navigate</span>
          <span>Enter Run · Esc Close</span>
        </CommandPaletteFooter>
      </CommandPalette>

      <ConfirmDialog
        open={confirmStopOpen}
        onOpenChange={setConfirmStopOpen}
        tone="destructive"
        title="Stop active run?"
        description={
          selectedTask.run
            ? `Run ${selectedTask.run.id} is ${selectedTask.run.phase} on ${selectedTask.run.worker}.`
            : "Stop the selected task's active run."
        }
        consequences={[
          "The worker lease is revoked and partial changes are discarded.",
          "The task returns to Queued without consuming a task attempt.",
          "No visual proof round is created for the cancelled run.",
        ]}
        confirmLabel="Stop run now"
        cancelLabel="Keep running"
        onConfirm={handleConfirmStop}
        onCancel={() => setConfirmStopOpen(false)}
      />
    </>
  );
}

export default App;

import * as React from "react";
import {
  Camera,
  CircleDashed,
  FolderGit2,
  GitBranch,
  Image as ImageIcon,
  ListFilter,
  PanelRightClose,
  PanelRightOpen,
  Plus,
  Search,
} from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  Input,
  PanelHeader,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Toolbar,
  ToolbarSeparator,
  ToolbarSpacer,
  cn,
} from "@atrium/ui";
import {
  BOARD_COLUMNS,
  MOCK_EVIDENCE,
  MOCK_RUNS,
  MOCK_TASKS,
  columnToneToBadge,
  priorityTone,
  type BoardColumn,
  type MockTask,
} from "./mock-data";

type HubView = "board" | "runs" | "evidence";

const columnDot: Record<BoardColumn["tone"], string> = {
  neutral: "bg-muted",
  info: "bg-info",
  warning: "bg-warning",
  success: "bg-success",
};

export interface HubBoardProps {
  selectedTaskId: string;
  onSelectTask: (taskId: string) => void;
  onNewTask: () => void;
  inspectorOpen: boolean;
  onToggleInspector: () => void;
}

export function HubBoard({
  selectedTaskId,
  onSelectTask,
  onNewTask,
  inspectorOpen,
  onToggleInspector,
}: HubBoardProps) {
  const [view, setView] = React.useState<HubView>("board");
  const [filter, setFilter] = React.useState("");

  const query = filter.trim().toLowerCase();
  const filteredTasks = React.useMemo(() => {
    if (!query) return MOCK_TASKS;
    return MOCK_TASKS.filter((task) =>
      [task.title, task.id, task.branch, task.role, task.priority]
        .join(" ")
        .toLowerCase()
        .includes(query),
    );
  }, [query]);

  const activeCount = MOCK_TASKS.filter((task) => task.column !== "done").length;
  const doneCount = MOCK_TASKS.length - activeCount;

  return (
    <Tabs
      value={view}
      onValueChange={(value) => setView(value as HubView)}
      className="flex min-h-0 flex-1 flex-col"
    >
      <Toolbar label="Hub board actions" className="h-9">
        <TabsList aria-label="Hub views">
          <TabsTrigger value="board">Board</TabsTrigger>
          <TabsTrigger value="runs">Runs</TabsTrigger>
          <TabsTrigger value="evidence">Evidence</TabsTrigger>
        </TabsList>
        <ToolbarSeparator />
        <div className="hidden items-center gap-1.5 px-1 text-xs text-secondary xl:flex">
          <FolderGit2 className="size-3.5 text-muted" aria-hidden="true" />
          <span className="font-medium text-primary">Checkout Revamp</span>
          <span className="text-muted">/</span>
          <span>{activeCount} active</span>
          <span className="text-muted">·</span>
          <span>{doneCount} done</span>
        </div>
        <ToolbarSpacer />
        <div className="relative hidden w-48 lg:block">
          <Search
            className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-muted"
            aria-hidden="true"
          />
          <Input
            aria-label="Filter tasks"
            placeholder="Filter tasks..."
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            className="h-7 pl-7"
          />
        </div>
        <Button
          variant="secondary"
          size="sm"
          className="hidden sm:inline-flex"
          onClick={() => setFilter("")}
          disabled={!filter}
        >
          <ListFilter className="size-3.5" aria-hidden="true" />
          Clear
        </Button>
        <Button variant="primary" size="sm" onClick={onNewTask}>
          <Plus className="size-3.5" aria-hidden="true" />
          New task
        </Button>
        <IconButton
          label={inspectorOpen ? "Hide inspector" : "Show inspector"}
          variant="ghost"
          size="md"
          onClick={onToggleInspector}
        >
          {inspectorOpen ? (
            <PanelRightClose aria-hidden="true" />
          ) : (
            <PanelRightOpen aria-hidden="true" />
          )}
        </IconButton>
      </Toolbar>

      <TabsContent value="board" className="flex min-h-0 flex-1 flex-col">
        <div
          role="region"
          aria-label="Board lanes"
          className="flex min-h-0 flex-1 gap-2 overflow-x-auto bg-canvas p-2"
        >
          {BOARD_COLUMNS.map((column) => {
            const columnTasks = filteredTasks.filter((task) => task.column === column.id);
            return (
              <section
                key={column.id}
                aria-label={`${column.title} column`}
                className="flex min-w-56 flex-1 basis-0 shrink-0 flex-col overflow-hidden rounded-md border border-subtle bg-panel"
              >
                <PanelHeader
                  title={
                    <span className="flex items-center gap-1.5">
                      <span
                        aria-hidden="true"
                        className={cn("size-1.5 shrink-0 rounded-full", columnDot[column.tone])}
                      />
                      {column.title}
                    </span>
                  }
                  actions={
                    <Badge variant={columnToneToBadge(column.tone)}>{columnTasks.length}</Badge>
                  }
                />
                <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-2">
                  {columnTasks.length === 0 ? (
                    <p className="rounded-sm border border-dashed border-default px-2 py-4 text-center text-[10px] text-muted">
                      {query ? "No matching tasks" : "No tasks"}
                    </p>
                  ) : (
                    columnTasks.map((task) => (
                      <TaskCard
                        key={task.id}
                        task={task}
                        selected={task.id === selectedTaskId}
                        onSelect={() => onSelectTask(task.id)}
                      />
                    ))
                  )}
                </div>
              </section>
            );
          })}
        </div>
      </TabsContent>

      <TabsContent value="runs" className="min-h-0 flex-1 overflow-auto bg-canvas p-2">
        <div className="overflow-hidden rounded-md border border-subtle bg-panel">
          <table className="w-full border-collapse text-left text-xs">
            <caption className="sr-only">Recent runs</caption>
            <thead className="bg-panel-raised text-[10px] uppercase tracking-wide text-muted">
              <tr>
                <th scope="col" className="px-2.5 py-1.5 font-semibold">
                  Run
                </th>
                <th scope="col" className="px-2.5 py-1.5 font-semibold">
                  Task
                </th>
                <th scope="col" className="hidden px-2.5 py-1.5 font-semibold md:table-cell">
                  Worker
                </th>
                <th scope="col" className="hidden px-2.5 py-1.5 font-semibold sm:table-cell">
                  Phase
                </th>
                <th scope="col" className="hidden px-2.5 py-1.5 font-semibold sm:table-cell">
                  Elapsed
                </th>
                <th scope="col" className="px-2.5 py-1.5 font-semibold">
                  Status
                </th>
              </tr>
            </thead>
            <tbody>
              {MOCK_RUNS.map((run) => (
                <tr key={run.id} className="border-t border-subtle hover:bg-hover">
                  <td className="px-2.5 py-1.5 font-mono text-[11px] text-primary">{run.id}</td>
                  <td className="px-2.5 py-1.5 text-primary">{run.taskTitle}</td>
                  <td className="hidden px-2.5 py-1.5 font-mono text-[10px] text-muted md:table-cell">
                    {run.worker}
                  </td>
                  <td className="hidden px-2.5 py-1.5 capitalize text-secondary sm:table-cell">
                    {run.phase}
                  </td>
                  <td className="hidden px-2.5 py-1.5 font-mono text-[10px] text-muted sm:table-cell">
                    {run.elapsed}
                  </td>
                  <td className="px-2.5 py-1.5">
                    <Badge variant={run.tone}>{run.status}</Badge>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </TabsContent>

      <TabsContent value="evidence" className="min-h-0 flex-1 overflow-auto bg-canvas p-2">
        <div className="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
          {MOCK_EVIDENCE.map((item) => (
            <article
              key={item.id}
              className="overflow-hidden rounded-md border border-subtle bg-panel"
            >
              <div className="relative flex h-24 items-center justify-center bg-canvas">
                <ImageIcon className="size-6 text-muted" aria-hidden="true" />
                <span
                  aria-hidden="true"
                  className={cn("absolute left-3 top-3 h-2 w-10 rounded-full", item.tone)}
                />
                <span
                  aria-hidden="true"
                  className="absolute bottom-3 right-3 inline-flex items-center gap-1 rounded-sm border border-subtle bg-panel px-1.5 py-0.5 text-[10px] text-muted"
                >
                  <Camera className="size-3" aria-hidden="true" />
                  capture
                </span>
              </div>
              <div className="flex items-start justify-between gap-2 border-t border-subtle p-2">
                <div className="min-w-0">
                  <h3 className="truncate text-xs font-medium text-primary">{item.title}</h3>
                  <p className="mt-0.5 truncate text-[10px] text-muted">{item.meta}</p>
                </div>
                <Badge variant={item.kind === "Proof" ? "success" : "brand"}>{item.kind}</Badge>
              </div>
            </article>
          ))}
        </div>
      </TabsContent>
    </Tabs>
  );
}

function TaskCard({
  task,
  selected,
  onSelect,
}: {
  task: MockTask;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={onSelect}
      className={cn(
        "group flex w-full flex-col gap-1.5 rounded-md border bg-panel-raised p-2 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
        selected ? "border-brand" : "border-subtle hover:border-default hover:bg-hover",
      )}
    >
      <span className="flex items-start justify-between gap-2">
        <span className="text-xs font-medium leading-snug text-primary">{task.title}</span>
        {task.proofCount > 0 ? (
          <span
            aria-label={`${task.proofCount} visual evidence items`}
            className="inline-flex shrink-0 items-center gap-0.5 rounded-full border border-default bg-panel px-1.5 py-0.5 text-[10px] text-secondary"
          >
            <ImageIcon className="size-3 text-brand" aria-hidden="true" />
            {task.proofCount}
          </span>
        ) : null}
      </span>
      <span className="flex items-center gap-1 font-mono text-[10px] text-muted">
        <GitBranch className="size-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{task.branch}</span>
      </span>
      {task.progress !== undefined ? (
        <span className="flex flex-col gap-1">
          <span className="flex items-center justify-between gap-2 text-[10px] text-muted">
            <span className="truncate">
              {task.run ? `Run ${task.run.id} · ${task.run.phase}` : "In progress"}
            </span>
            <span>{task.progress}%</span>
          </span>
          <span className="block h-1 w-full overflow-hidden rounded-full bg-active">
            <span
              className="block h-full rounded-full bg-brand"
              style={{ width: `${task.progress}%` }}
            />
          </span>
        </span>
      ) : null}
      <span className="flex items-center justify-between gap-2">
        <span className="flex min-w-0 items-center gap-1.5">
          <Badge variant={priorityTone(task.priority)}>{task.priority}</Badge>
          <span className="truncate text-[10px] text-muted">{task.role}</span>
        </span>
        <span className="shrink-0 font-mono text-[10px] text-muted">{task.id}</span>
      </span>
    </button>
  );
}

/** Small placeholder used in the Runs/Evidence empty filters (kept exported for tests). */
export function EmptyHint({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-2 rounded-sm border border-dashed border-default px-2 py-3 text-xs text-muted">
      <CircleDashed className="size-3.5" aria-hidden="true" />
      {children}
    </div>
  );
}

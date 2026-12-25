import {
  CheckCircle2,
  Clock,
  Image as ImageIcon,
  Loader2,
  MoreHorizontal,
  Settings,
  StopCircle,
} from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  Inspector,
  cn,
} from "@atrium/ui";
import {
  BOARD_COLUMNS,
  priorityTone,
  type BoardColumnId,
  type BadgeTone,
  type MockTask,
} from "./mock-data";

const statusTone: Record<BoardColumnId, BadgeTone> = {
  queued: "neutral",
  in_progress: "info",
  review: "warning",
  done: "success",
};

function statusLabel(column: BoardColumnId): string {
  return BOARD_COLUMNS.find((item) => item.id === column)?.title ?? column;
}

export interface TaskInspectorProps {
  task: MockTask;
  onStopRun: () => void;
  onInspectActions: () => void;
}

export function TaskInspector({ task, onStopRun, onInspectActions }: TaskInspectorProps) {
  return (
    <Inspector
      title="Inspector"
      icon={<Settings />}
      actions={
        <IconButton label="Inspector actions" variant="ghost" size="xs" onClick={onInspectActions}>
          <MoreHorizontal aria-hidden="true" />
        </IconButton>
      }
      footer={
        <div className="flex items-center justify-between gap-2 text-[10px] text-muted">
          <span className="inline-flex items-center gap-1.5">
            <span aria-hidden="true" className="size-1.5 rounded-full bg-warning" />1 local draft
            queued
          </span>
          <span>mock workspace</span>
        </div>
      }
    >
      <div className="border-b border-subtle p-2.5">
        <div className="flex items-start justify-between gap-2">
          <h2 className="text-xs font-semibold leading-snug text-primary">{task.title}</h2>
          <Badge variant={priorityTone(task.priority)}>{task.priority}</Badge>
        </div>
        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          <Badge variant={statusTone[task.column]}>{statusLabel(task.column)}</Badge>
          <span className="font-mono text-[10px] text-muted">{task.id}</span>
          <span className="text-[10px] text-muted">· {task.role}</span>
        </div>
      </div>

      <section aria-label="Active run" className="border-b border-subtle p-2.5">
        <div className="mb-1.5 flex items-center justify-between gap-2">
          <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            Active run
          </h3>
          {task.run ? (
            <span className="font-mono text-[10px] text-muted">Run {task.run.id}</span>
          ) : null}
        </div>
        {task.run ? (
          <>
            <div className="rounded-sm border border-subtle bg-panel-raised p-2">
              <div className="flex items-center gap-1.5 text-xs text-primary">
                <Loader2 className="size-3.5 animate-spin text-info" aria-hidden="true" />
                <span className="font-medium capitalize">{task.run.phase}</span>
                <span className="ml-auto font-mono text-[10px] text-muted">
                  {task.run.progress}%
                </span>
              </div>
              <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-active">
                <div
                  className="h-full rounded-full bg-brand"
                  style={{ width: `${task.run.progress}%` }}
                />
              </div>
              <div className="mt-2 flex items-center justify-between gap-2 text-[10px] text-muted">
                <span className="truncate font-mono">{task.run.worker}</span>
                <span className="inline-flex shrink-0 items-center gap-1">
                  <Clock className="size-3" aria-hidden="true" />
                  {task.run.elapsed}
                </span>
              </div>
            </div>
            <Button
              variant="secondary"
              size="xs"
              className="mt-2 w-full border-danger-border text-danger hover:bg-danger-bg"
              onClick={onStopRun}
            >
              <StopCircle className="size-3" aria-hidden="true" />
              Stop run
            </Button>
          </>
        ) : (
          <p className="text-xs text-muted">No active run for this task.</p>
        )}
      </section>

      <section aria-label="Acceptance criteria" className="border-b border-subtle p-2.5">
        <h3 className="mb-1.5 text-[10px] font-semibold uppercase tracking-wide text-muted">
          Acceptance criteria
        </h3>
        <ul className="space-y-1.5">
          {task.criteria.map((criterion) => (
            <li
              key={criterion}
              className="flex items-start gap-1.5 text-xs leading-snug text-secondary"
            >
              <CheckCircle2
                className="mt-0.5 size-3.5 shrink-0 text-success"
                aria-hidden="true"
              />
              <span>{criterion}</span>
            </li>
          ))}
        </ul>
      </section>

      <section aria-label="Task details" className="border-b border-subtle p-2.5">
        <h3 className="mb-1.5 text-[10px] font-semibold uppercase tracking-wide text-muted">
          Details
        </h3>
        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1.5 text-xs">
          <dt className="text-muted">Role</dt>
          <dd className="text-right text-primary">{task.role}</dd>
          <dt className="text-muted">Branch</dt>
          <dd className="truncate text-right font-mono text-[10px] text-secondary">
            {task.branch}
          </dd>
          <dt className="text-muted">Budget used</dt>
          <dd className="text-right text-primary">{task.budgetPct}%</dd>
        </dl>
        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-active">
          <div
            className="h-full rounded-full bg-brand"
            style={{ width: `${task.budgetPct}%` }}
          />
        </div>
      </section>

      <section aria-label="Visual evidence" className="p-2.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            Visual evidence
          </h3>
          <Badge variant="brand">
            {task.proofCount} {task.proofCount === 1 ? "round" : "rounds"}
          </Badge>
        </div>
        <div className="mt-2 flex h-20 flex-col items-center justify-center gap-1 rounded-sm border border-dashed border-default bg-canvas text-[10px] text-muted">
          <ImageIcon className="size-4 text-muted" aria-hidden="true" />
          <span>{task.proofCount > 0 ? "Annotated capture preview" : "No visual evidence yet"}</span>
          {task.proofCount > 0 ? (
            <span className="flex items-center gap-1" aria-hidden="true">
              <span className={cn("h-1.5 w-6 rounded-full", task.annotationTone)} />
              <span className={cn("h-1.5 w-3 rounded-full", task.annotationTone)} />
            </span>
          ) : null}
        </div>
      </section>
    </Inspector>
  );
}

import * as React from "react";
import {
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
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubApi, TaskKind, TaskView } from "./types";

const TASK_KINDS: TaskKind[] = ["implementation", "design_study", "audit", "visual_task"];

function parsePriorityInput(raw: string): number | undefined {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  if (!/^-?\d+$/.test(trimmed)) return undefined;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? parsed : undefined;
}

export interface TaskCreateDialogProps {
  api: HubApi;
  projectId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  defaultKind?: TaskKind;
  /** When set, the kind selector is locked to this kind (e.g. audit tasks). */
  lockKind?: TaskKind;
  description?: string;
  onCreated?: (task: TaskView) => void;
}

/**
 * Shared "New task" dialog used by the Board and the Audits panel. Keeps the same field ids,
 * labels and create-task payload as the original board dialog while allowing an audit-locked
 * variant.
 */
export function TaskCreateDialog({
  api,
  projectId,
  open,
  onOpenChange,
  defaultKind = "implementation",
  lockKind,
  description,
  onCreated,
}: TaskCreateDialogProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const initialKind = lockKind ?? defaultKind;
  const [title, setTitle] = React.useState("");
  const [taskDescription, setTaskDescription] = React.useState("");
  const [acceptance, setAcceptance] = React.useState("");
  const [kind, setKind] = React.useState<TaskKind>(initialKind);
  const [priority, setPriority] = React.useState("0");
  const [roleKey, setRoleKey] = React.useState("");
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<unknown>(null);

  const reset = React.useCallback(() => {
    setTitle("");
    setTaskDescription("");
    setAcceptance("");
    setKind(lockKind ?? defaultKind);
    setPriority("0");
    setRoleKey("");
    setCreateError(null);
  }, [defaultKind, lockKind]);

  React.useEffect(() => {
    if (open) reset();
    // Reset only when the dialog opens so background rerenders do not clear a draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const handleCreate = () => {
    if (!title.trim() || creating) return;
    setCreating(true);
    setCreateError(null);
    const parsedPriority = parsePriorityInput(priority);
    api
      .createTask(projectId, {
        title: title.trim(),
        ...(taskDescription.trim() ? { description: taskDescription.trim() } : {}),
        ...(acceptance.trim() ? { acceptance_criteria: acceptance.trim() } : {}),
        kind: lockKind ?? kind,
        priority: parsedPriority ?? 0,
        ...(roleKey.trim() ? { role_key: roleKey.trim() } : {}),
      })
      .then((created) => {
        onOpenChange(false);
        reset();
        onCreated?.(created);
      })
      .catch((caught: unknown) => setCreateError(caught))
      .finally(() => setCreating(false));
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("task.createTitle")}</DialogTitle>
          <DialogDescription>{description ?? t("board.newTask")}</DialogDescription>
        </DialogHeader>
        <div className="grid gap-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-title">
            {t("task.field.title")}
            <Input
              id="hub-new-task-title"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              required
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-description">
            {t("task.createDescription")}
            <Textarea
              id="hub-new-task-description"
              value={taskDescription}
              onChange={(event) => setTaskDescription(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-acceptance">
            {t("task.createAcceptance")}
            <Textarea
              id="hub-new-task-acceptance"
              value={acceptance}
              onChange={(event) => setAcceptance(event.target.value)}
            />
          </label>
          <div className="grid gap-2 sm:grid-cols-3">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-kind">
              {t("task.field.kind")}
              <Select
                id="hub-new-task-kind"
                value={lockKind ?? kind}
                disabled={Boolean(lockKind)}
                onChange={(event) => setKind(event.target.value as TaskKind)}
              >
                {TASK_KINDS.map((item) => (
                  <option key={item} value={item}>
                    {t(`kind.${item}`)}
                  </option>
                ))}
              </Select>
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-priority">
              {t("task.createPriority")}
              <Input
                id="hub-new-task-priority"
                inputMode="numeric"
                value={priority}
                onChange={(event) => setPriority(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-role">
              {t("task.field.role")}
              <Input
                id="hub-new-task-role"
                placeholder={t("task.createRolePlaceholder")}
                value={roleKey}
                onChange={(event) => setRoleKey(event.target.value)}
              />
            </label>
          </div>
          {createError ? (
            <p
              role="alert"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {localizedError(i18n, createError)}
            </p>
          ) : null}
        </div>
        <DialogFooter>
          <Button variant="secondary" onClick={() => onOpenChange(false)} disabled={creating}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            onClick={handleCreate}
            disabled={creating || !title.trim()}
          >
            {creating ? t("common.working") : t("task.create")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

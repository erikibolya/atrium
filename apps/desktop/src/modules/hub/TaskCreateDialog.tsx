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
import { ChevronDown, ChevronUp, Paperclip, X } from "lucide-react";
import { blocksResubmission, localizedError, requireResponseMatch } from "./errors";
import { useHubI18n } from "./i18n";
import type {
  CreateIntakeInput,
  HubApi,
  IntakeAttachmentInput,
  RoleView,
  TaskKind,
  TaskView,
} from "./types";

// Design studies are decoupled Studio entities created via auto-start generation, never tasks.
const TASK_KINDS: TaskKind[] = ["implementation", "audit", "visual_task"];
const MAX_MESSAGE_CHARS = 8_000;
const MAX_CRITERIA_CHARS = 16_000;
const MAX_ATTACHMENTS = 5;
const MAX_ATTACHMENT_BYTES = 5 * 1024 * 1024;
const MAX_TOTAL_ATTACHMENT_BYTES = 10 * 1024 * 1024;

function parsePriorityInput(raw: string): number | undefined {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  if (!/^-?\d+$/.test(trimmed)) return undefined;
  const parsed = Number.parseInt(trimmed, 10);
  return Math.abs(parsed) <= 1_000_000 ? parsed : undefined;
}

function readFileAsBase64(file: File, signal: AbortSignal): Promise<string> {
  if (typeof FileReader !== "undefined") {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      signal.addEventListener("abort", () => reader.abort(), { once: true });
      reader.onerror = reader.onabort = () => reject(new Error("read_failed"));
      reader.onload = () => {
        const result = typeof reader.result === "string" ? reader.result : "";
        const comma = result.indexOf(",");
        resolve(comma >= 0 ? result.slice(comma + 1) : result);
      };
      reader.readAsDataURL(file);
    });
  }
  return file.arrayBuffer().then((buffer) => {
    let binary = "";
    const bytes = new Uint8Array(buffer);
    for (let index = 0; index < bytes.length; index += 1) {
      binary += String.fromCharCode(bytes[index]!);
    }
    return btoa(binary);
  });
}

interface PendingAttachment {
  id: string;
  filename: string;
  size: number;
  /** undefined while reading, null after a failed read. */
  data?: string | null;
}

export interface TaskCreateDialogProps {
  api: HubApi;
  projectId: string;
  canWrite: boolean;
  canQueue: boolean;
  onClose: () => void;
  defaultKind?: TaskKind;
  /** When set, the kind selector is locked to this kind (e.g. audit tasks). */
  lockKind?: TaskKind;
  description?: string;
  onCreated?: (task: TaskView) => void;
}

/**
 * The board mounts a fresh dialog for each submission.
 *
 * Simple mode is one message composer with attachments (no Title field; the server derives the
 * title from the first line). Advanced mode reveals acceptance criteria, role, kind and priority.
 * Submitting with no explicit role creates an orchestrator goal that Aria splits into specialist
 * child tasks; selecting a specialist role creates a direct task for that role.
 */
export function TaskCreateDialog({
  api,
  projectId,
  canWrite,
  canQueue,
  onClose,
  defaultKind = "implementation",
  lockKind,
  description,
  onCreated,
}: TaskCreateDialogProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const initialKind = lockKind ?? defaultKind;
  const [message, setMessage] = React.useState("");
  const [acceptance, setAcceptance] = React.useState("");
  const [kind, setKind] = React.useState<TaskKind>(initialKind);
  const [priority, setPriority] = React.useState("0");
  const [roleKey, setRoleKey] = React.useState("");
  const [roles, setRoles] = React.useState<RoleView[]>([]);
  const [advanced, setAdvanced] = React.useState(false);
  const [attachments, setAttachments] = React.useState<PendingAttachment[]>([]);
  const [localError, setLocalError] = React.useState<string | null>(null);
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<unknown>(null);
  const nextAttachmentId = React.useRef(1);
  const readers = React.useRef(new Map<string, AbortController>());
  const active = React.useRef(false);
  const denied = blocksResubmission(createError);
  const canAttach = canWrite && canQueue && !denied && !creating;

  React.useLayoutEffect(() => {
    active.current = true;
    const pending = readers.current;
    return () => {
      active.current = false;
      for (const reader of pending.values()) reader.abort();
      pending.clear();
    };
  }, []);

  React.useEffect(() => {
    let cancelled = false;
    api
      .listRoles(projectId)
      .then((items) => {
        if (!cancelled) setRoles(items.filter((role) => role.status === "active"));
      })
      .catch(() => {
        if (!cancelled) setRoles([]);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId]);

  const addFiles = (files: File[]) => {
    if (!canAttach || files.length === 0) return;
    setLocalError(null);
    let total = attachments.reduce((sum, item) => sum + item.size, 0);
    let count = attachments.length;
    for (const file of files) {
      if (count >= MAX_ATTACHMENTS) {
        setLocalError(t("task.create.tooManyAttachments", { max: MAX_ATTACHMENTS }));
        break;
      }
      if (file.size > MAX_ATTACHMENT_BYTES) {
        setLocalError(t("task.create.fileTooLarge", { name: file.name, max: 5 }));
        continue;
      }
      if (total + file.size > MAX_TOTAL_ATTACHMENT_BYTES) {
        setLocalError(t("task.create.totalTooLarge", { max: 10 }));
        break;
      }
      const id = `att-${nextAttachmentId.current++}`;
      const filename = file.name || `attachment-${count + 1}`;
      total += file.size;
      count += 1;
      // Reserve count, bytes and display order before the read starts. A
      // removed file or a closed form can never be appended on completion.
      const reader = new AbortController();
      readers.current.set(id, reader);
      setAttachments(previous => [...previous, { id, filename, size: file.size }]);
      const finish = (data: string | null) => {
        if (!readers.current.delete(id)) return;
        setAttachments(previous => previous.map(item => item.id === id ? { ...item, data } : item));
      };
      void readFileAsBase64(file, reader.signal).then(data => finish(data || null), () => finish(null));
    }
  };

  const removeAttachment = (id: string) => {
    if (creating) return;
    readers.current.get(id)?.abort();
    readers.current.delete(id);
    setAttachments((previous) => previous.filter((item) => item.id !== id));
    setLocalError(null);
  };

  const effectiveRole = roleKey.trim().toLowerCase();
  const ariaMode =
    (effectiveRole === "" || effectiveRole === "orchestrator") &&
    (lockKind ?? kind) === "implementation";

  const parsedPriority = parsePriorityInput(priority);
  const invalidPriority = priority.trim() !== "" && parsedPriority === undefined;
  // Match the server's Unicode scalar counts, including supplementary characters.
  const messageTooLong = Array.from(message.trim()).length > MAX_MESSAGE_CHARS;
  const criteriaTooLong = Array.from(acceptance.trim()).length > MAX_CRITERIA_CHARS;
  const failed = attachments.find(item => item.data === null);
  const invalidFields = !canWrite ? t("common.error.forbidden") :
    messageTooLong ? t("task.create.messageTooLong", { max: MAX_MESSAGE_CHARS }) :
    criteriaTooLong ? t("task.create.criteriaTooLong", { max: MAX_CRITERIA_CHARS }) :
    invalidPriority ? t("task.create.invalidPriority") :
    failed ? t("task.create.readError", { name: failed.filename }) : null;
  const validation = invalidFields ?? localError;
  const canSave = !creating && !denied && !invalidFields && Boolean(message.trim());
  const canSend = canSave && canQueue && attachments.every(item => item.data);
  const handleCreate = (backlog = false) => {
    if (!active.current || !canSave || readers.current.size > 0) return;
    if (backlog ? attachments.length > 0 || lockKind : !canSend) return;
    const files: IntakeAttachmentInput[] = [];
    for (const { filename, data } of attachments) {
      if (!data) return;
      files.push({ filename, data_base64: data });
    }
    setCreating(true);
    setCreateError(null);
    setLocalError(null);
    const input: CreateIntakeInput = {
      message: message.trim(),
      ...(acceptance.trim() ? { acceptance_criteria: acceptance.trim() } : {}),
      ...(roleKey.trim() ? { role_key: roleKey.trim() } : {}),
      ...(lockKind || kind !== "implementation" ? { kind: lockKind ?? kind } : {}),
      ...(parsedPriority ? { priority: parsedPriority } : {}),
      ...(files.length > 0 ? { attachments: files } : {}),
    };
    const [first, ...rest] = input.message.split(/\r?\n/);
    const headline = first?.trim() ?? "";
    const title = Array.from(headline).slice(0, 200).join("");
    const result = backlog
      ? api.createTask(projectId, {
          title,
          description: title === headline ? rest.join("\n").trim() || title : input.message,
          kind: input.kind ?? "implementation",
          priority: input.priority,
          acceptance_criteria: input.acceptance_criteria,
          role_key: input.role_key ?? ((input.kind ?? "implementation") === "implementation" ? "orchestrator" : undefined),
        })
      : api.createIntake(projectId, input).then(response => {
          const artifacts = response?.artifacts;
          requireResponseMatch(Array.isArray(artifacts) && artifacts.length === files.length &&
            artifacts.every(item => Boolean(item?.id) && item.project_id === projectId && item.task_id === response.task?.id) &&
            new Set(artifacts.map(item => item.id)).size === files.length);
          return response.task;
        });
    result
      .then((task) => {
        if (!active.current) return;
        requireResponseMatch(Boolean(task?.id) && task.project_id === projectId &&
          task.kind === (input.kind ?? "implementation") && (!backlog || task.status === "backlog"));
        onClose();
        onCreated?.(task);
      })
      .catch((caught: unknown) => setCreateError(caught))
      .finally(() => setCreating(false));
  };

  return (
    <Dialog open onOpenChange={next => { if (!next && !creating) onClose(); }}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto" data-task-intake-dialog="true">
        <DialogHeader>
          <DialogTitle>{t("task.createTitle")}</DialogTitle>
          <DialogDescription>
            {canWrite && !canQueue ? t("task.create.backlogOnly") : description ?? t("task.create.hint")}
          </DialogDescription>
        </DialogHeader>
        <div className="grid gap-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-message">
            {t("task.create.message")}
            <Textarea
              id="hub-new-task-message"
              data-testid="hub-new-task-message"
              rows={6}
              aria-invalid={messageTooLong}
              disabled={creating}
              placeholder={t("task.create.messagePlaceholder")}
              value={message}
              onChange={(event) => setMessage(event.target.value)}
              onPaste={(event) => {
                const files = Array.from(event.clipboardData?.files ?? []);
                if (files.length > 0) {
                  event.preventDefault();
                  addFiles(files);
                }
              }}
            />
          </label>

          {attachments.length > 0 ? (
            <ul className="flex flex-wrap gap-2" aria-label={t("task.create.attachments")}>
              {attachments.map((attachment) => (
                <li
                  key={attachment.id}
                  data-testid="hub-new-task-attachment"
                  className="flex max-w-full items-center gap-2 rounded-md border border-subtle bg-panel-raised px-2 py-1 text-xs"
                >
                  <Paperclip className="size-3 text-muted" aria-hidden="true" />
                  <span className="max-w-52 truncate text-primary">{attachment.filename}</span>
                  <span className="text-xs text-muted" aria-live="polite">
                    {attachment.data === undefined ? t("task.create.reading")
                      : `${i18n.formatNumber(Math.max(1, Math.round(attachment.size / 1024)))} KiB`}
                  </span>
                  <button
                    type="button"
                    disabled={creating}
                    aria-label={t("task.create.removeAttachment", { name: attachment.filename })}
                    onClick={() => removeAttachment(attachment.id)}
                    className="rounded-sm text-muted hover:text-danger focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                  >
                    <X className="size-3" aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          ) : null}

          <div className="flex flex-wrap items-center gap-2">
            <label
              htmlFor="hub-new-task-attachments"
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-subtle bg-panel px-2.5 py-1.5 text-xs text-secondary hover:border-brand-border hover:text-primary"
            >
              <Paperclip className="size-3" aria-hidden="true" />
              {t("task.create.attach")}
              <input
                disabled={!canAttach}
                id="hub-new-task-attachments"
                data-testid="hub-new-task-attachments-input"
                type="file"
                multiple
                accept="image/*,.pdf,.txt,.md,.json,.log,.zip,.csv"
                className="sr-only"
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  event.target.value = "";
                  addFiles(files);
                }}
              />
            </label>
            <span className="text-xs text-muted">
              {t("task.create.attachmentsCounter", {
                count: attachments.length,
                max: MAX_ATTACHMENTS,
                mib: 10,
              })}
            </span>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              className="ml-auto"
              data-testid="hub-new-task-advanced-toggle"
              aria-expanded={advanced}
              disabled={creating}
              onClick={() => setAdvanced((value) => !value)}
            >
              {advanced ? (
                <ChevronUp className="size-3" aria-hidden="true" />
              ) : (
                <ChevronDown className="size-3" aria-hidden="true" />
              )}
              {t("task.create.advanced")}
            </Button>
          </div>

          {advanced ? (
            <div
              data-testid="hub-new-task-advanced-panel"
              className="grid gap-2 rounded-md border border-subtle bg-panel-raised p-2.5"
            >
              <label
                className="grid gap-1 text-xs text-secondary"
                htmlFor="hub-new-task-acceptance"
              >
                {t("task.createAcceptance")}
                <Textarea
                  id="hub-new-task-acceptance"
                  value={acceptance}
                  aria-invalid={criteriaTooLong}
                  disabled={creating}
                  onChange={(event) => setAcceptance(event.target.value)}
                />
              </label>
              <div className="grid gap-2 sm:grid-cols-3">
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-role">
                  {t("task.field.role")}
                  <Select
                    id="hub-new-task-role"
                    value={roleKey}
                    disabled={creating}
                    onChange={(event) => setRoleKey(event.target.value)}
                  >
                    <option value="">{t("task.create.roleAria")}</option>
                    {roles
                      .filter((role) => role.key !== "orchestrator")
                      .map((role) => (
                        <option key={role.key} value={role.key}>
                          {role.name} ({role.key})
                        </option>
                      ))}
                  </Select>
                </label>
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-kind">
                  {t("task.field.kind")}
                  <Select
                    id="hub-new-task-kind"
                    value={lockKind ?? kind}
                    disabled={creating || Boolean(lockKind)}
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
                    aria-invalid={invalidPriority}
                    disabled={creating}
                    onChange={(event) => setPriority(event.target.value)}
                  />
                </label>
              </div>
            </div>
          ) : null}

          {validation ? (
            <p
              role="alert"
              data-testid="hub-new-task-validation-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {validation}
            </p>
          ) : null}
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
          <Button variant="secondary" onClick={onClose} disabled={creating}>
            {t("common.cancel")}
          </Button>
          {!lockKind && !attachments.length && (
            <Button variant="secondary" disabled={!canSave}
              onClick={() => handleCreate(true)}>
              {t("task.create.backlog")}
            </Button>
          )}
          <Button
            variant="primary"
            data-testid="hub-new-task-send"
            onClick={() => handleCreate()}
            disabled={!canSend}
          >
            {creating
              ? t("common.working")
              : ariaMode && !lockKind
                ? t("task.create.sendAria")
                : t("task.create")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

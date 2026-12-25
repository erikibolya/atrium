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
import { localizedError } from "./errors";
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
const MAX_ATTACHMENTS = 5;
const MAX_ATTACHMENT_BYTES = 5 * 1024 * 1024;
const MAX_TOTAL_ATTACHMENT_BYTES = 10 * 1024 * 1024;

function parsePriorityInput(raw: string): number | undefined {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  if (!/^-?\d+$/.test(trimmed)) return undefined;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) ? parsed : undefined;
}

function readFileAsBase64(file: File): Promise<string> {
  if (typeof FileReader !== "undefined") {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(new Error("read_failed"));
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

interface PendingAttachment extends IntakeAttachmentInput {
  id: string;
  size: number;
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
 * Unified "Talk to Aria" intake dialog used by the Board and the Audits panel.
 *
 * Simple mode is one message composer with attachments (no Title field; the server derives the
 * title from the first line). Advanced mode reveals acceptance criteria, role, kind and priority.
 * Submitting with no explicit role creates an orchestrator goal that Aria splits into specialist
 * child tasks; selecting a specialist role creates a direct task for that role.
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
  const fileInputRef = React.useRef<HTMLInputElement>(null);

  const reset = React.useCallback(() => {
    setMessage("");
    setAcceptance("");
    setKind(lockKind ?? defaultKind);
    setPriority("0");
    setRoleKey("");
    setAdvanced(false);
    setAttachments([]);
    setLocalError(null);
    setCreateError(null);
    if (fileInputRef.current) fileInputRef.current.value = "";
  }, [defaultKind, lockKind]);

  React.useEffect(() => {
    if (open) reset();
    // Reset only when the dialog opens so background rerenders do not clear a draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  React.useEffect(() => {
    if (!open) return;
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
  }, [api, open, projectId]);

  const addFiles = React.useCallback(
    async (files: File[]) => {
      if (files.length === 0) return;
      setLocalError(null);
      const accepted: PendingAttachment[] = [];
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
        try {
          const dataBase64 = await readFileAsBase64(file);
          accepted.push({
            id: `att-${nextAttachmentId.current++}`,
            filename: file.name || `attachment-${count + 1}`,
            size: file.size,
            data_base64: dataBase64,
          });
          total += file.size;
          count += 1;
        } catch {
          setLocalError(t("task.create.readError", { name: file.name }));
        }
      }
      if (accepted.length > 0) {
        setAttachments((previous) => [...previous, ...accepted]);
      }
      if (fileInputRef.current) fileInputRef.current.value = "";
    },
    [attachments, t],
  );

  const removeAttachment = (id: string) => {
    setAttachments((previous) => previous.filter((item) => item.id !== id));
  };

  const effectiveRole = roleKey.trim().toLowerCase();
  const ariaMode =
    (effectiveRole === "" || effectiveRole === "orchestrator") &&
    (lockKind ?? kind) === "implementation";

  const handleCreate = (backlog = false) => {
    if (!message.trim() || creating) return;
    if (backlog && (attachments.length || lockKind)) return;
    setCreating(true);
    setCreateError(null);
    setLocalError(null);
    const parsedPriority = parsePriorityInput(priority);
    const input: CreateIntakeInput = {
      message: message.trim(),
      ...(advanced && acceptance.trim() ? { acceptance_criteria: acceptance.trim() } : {}),
      ...(advanced && roleKey.trim() ? { role_key: roleKey.trim() } : {}),
      ...(lockKind ? { kind: lockKind } : advanced ? { kind } : {}),
      ...(advanced && parsedPriority !== undefined ? { priority: parsedPriority } : {}),
      ...(attachments.length > 0
        ? {
            attachments: attachments.map(({ filename, data_base64 }) => ({
              filename,
              data_base64,
            })),
          }
        : {}),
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
      : api.createIntake(projectId, input).then(response => response.task);
    result
      .then((task) => {
        onOpenChange(false);
        reset();
        onCreated?.(task);
      })
      .catch((caught: unknown) => setCreateError(caught))
      .finally(() => setCreating(false));
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto" data-task-intake-dialog="true">
        <DialogHeader>
          <DialogTitle>{t("task.createTitle")}</DialogTitle>
          <DialogDescription>{description ?? t("task.create.hint")}</DialogDescription>
        </DialogHeader>
        <div className="grid gap-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-message">
            {t("task.create.message")}
            <Textarea
              id="hub-new-task-message"
              data-testid="hub-new-task-message"
              rows={6}
              placeholder={t("task.create.messagePlaceholder")}
              value={message}
              onChange={(event) => setMessage(event.target.value)}
              onPaste={(event) => {
                const files = Array.from(event.clipboardData?.files ?? []);
                if (files.length > 0) {
                  event.preventDefault();
                  void addFiles(files);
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
                  <span className="text-xs text-muted">
                    {i18n.formatNumber(Math.max(1, Math.round(attachment.size / 1024)))} KiB
                  </span>
                  <button
                    type="button"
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
                ref={fileInputRef}
                id="hub-new-task-attachments"
                data-testid="hub-new-task-attachments-input"
                type="file"
                multiple
                accept="image/*,.pdf,.txt,.md,.json,.log,.zip,.csv"
                className="sr-only"
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  void addFiles(files);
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
                  onChange={(event) => setAcceptance(event.target.value)}
                />
              </label>
              <div className="grid gap-2 sm:grid-cols-3">
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-role">
                  {t("task.field.role")}
                  <Select
                    id="hub-new-task-role"
                    value={roleKey}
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
              </div>
            </div>
          ) : null}

          {localError ? (
            <p
              role="alert"
              data-testid="hub-new-task-validation-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {localError}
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
          <Button variant="secondary" onClick={() => onOpenChange(false)} disabled={creating}>
            {t("common.cancel")}
          </Button>
          {!lockKind && !attachments.length && (
            <Button variant="secondary" disabled={creating || !message.trim()}
              onClick={() => handleCreate(true)}>
              {t("task.create.backlog")}
            </Button>
          )}
          <Button
            variant="primary"
            data-testid="hub-new-task-send"
            onClick={() => handleCreate()}
            disabled={creating || !message.trim()}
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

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
import { verifiedRaster } from "../../lib/api/raster";
import { blocksResubmission, localizedError } from "./errors";
import { taskSubmission } from "./taskSubmission";
import { useHubI18n } from "./i18n";
import { targetRoles, type TaskTarget } from "./taskTarget";
import { HubApiError } from "./types";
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
  file: File;
  filename: string;
  size: number;
  /** undefined while reading, null after a failed read. */
  data?: string | null;
}

// Decode only bounded static rasters matching the original local file. A file
// without preview support still participates in the normal attachment flow.
function AttachmentPreview({ file, data, label }: { file: File; data: string; label: string }) {
  const [url, setUrl] = React.useState<string>();
  React.useEffect(() => {
    if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) return;
    let disposed = false;
    let preview: string | undefined;
    async function prepare() {
      const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", await file.arrayBuffer()));
      if (disposed) return;
      const hash = Array.from(digest, value => value.toString(16).padStart(2, "0")).join("");
      const blob = await verifiedRaster(data, {
        size_bytes: file.size, mime: file.type, sha256: `sha256:${hash}`,
      }, MAX_ATTACHMENT_BYTES);
      if (disposed) return;
      preview = URL.createObjectURL(blob);
      setUrl(preview);
    }
    void prepare().catch(() => undefined);
    return () => {
      disposed = true;
      if (preview) URL.revokeObjectURL(preview);
    };
  }, [file, data]);
  return url ? <img src={url} alt={label} className="size-10 shrink-0 rounded-sm object-contain"
    onError={() => setUrl(undefined)} /> : null;
}

export interface TaskCreateDialogProps {
  api: HubApi;
  target?: TaskTarget;
  checkingTeam?: boolean;
  canReadProject?: boolean;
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
  target = { mode: "implicit" },
  checkingTeam,
  canReadProject,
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
  // Capture the route before accepting any text or files. Directory refreshes
  // may suspend this draft, but can never change its destination.
  const [origin] = React.useState({ api, projectId, route: target.mode, lockKind });
  const { route } = origin;
  const [team, setTeam] = React.useState(target.team);
  const teamId = team?.id;
  const choosing = route === "choose" && !team;
  const changed = origin.api !== api || origin.projectId !== projectId || origin.lockKind !== lockKind ||
    target.blocked || route !== target.mode ||
    (route === "choose" ? !!team && !target.choices?.some(item => item.id === teamId)
      : target.team?.id !== teamId);
  const ready = !changed && !choosing;
  const initialKind = lockKind ?? defaultKind;
  const [message, setMessage] = React.useState("");
  const [acceptance, setAcceptance] = React.useState("");
  const [kind, setKind] = React.useState<TaskKind>(initialKind);
  const [priority, setPriority] = React.useState("0");
  // Empty string selects the default. Null requires a deliberate new choice.
  const [roleKey, setRoleKey] = React.useState<string | null>("");
  const [roles, setRoles] = React.useState<RoleView[]>();
  const [roleRevision, refreshRoles] = React.useReducer(n => n + 1, 0);
  const [advanced, setAdvanced] = React.useState(false);
  const [attachments, setAttachments] = React.useState<PendingAttachment[]>([]);
  const [localError, setLocalError] = React.useState<string | null>(null);
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<unknown>(null);
  const nextAttachmentId = React.useRef(1);
  const readers = React.useRef(new Map<string, AbortController>());
  const active = React.useRef(false);
  const busy = React.useRef(false);
  const [attempt, setAttempt] = React.useState<{
    submission: ReturnType<typeof taskSubmission>;
    canQueue: boolean;
    canReadProject?: boolean;
  }>();
  const [checkFailed, setCheckFailed] = React.useState(false);
  const [invalidated, setInvalidated] = React.useState(false);
  const current = React.useRef<ReturnType<typeof taskSubmission> | undefined>(undefined);
  const discard = React.useCallback(() => {
    current.current?.discard();
    current.current = undefined;
    setAttempt(undefined);
  }, []);
  const invalidate = React.useCallback(() => {
    discard();
    setInvalidated(true);
    setCreating(false);
    setMessage("");
    setAcceptance("");
    setRoleKey("");
    setPriority("");
    setAttachments([]);
  }, [discard]);
  const scopeChanged = !!attempt && (!ready || !canWrite || attempt.canQueue !== canQueue ||
    attempt.canReadProject !== canReadProject);
  React.useLayoutEffect(() => {
    if (scopeChanged) invalidate();
  }, [scopeChanged, invalidate]);
  React.useEffect(() => {
    if (!attempt) return;
    let timer: ReturnType<typeof setTimeout>;
    const checkDeadline = () => {
      clearTimeout(timer);
      if (current.current !== attempt.submission) return;
      const remaining = attempt.submission.remaining();
      if (remaining <= 0) invalidate();
      else timer = setTimeout(checkDeadline, Math.ceil(remaining));
    };
    checkDeadline();
    window.addEventListener("focus", checkDeadline);
    document.addEventListener("visibilitychange", checkDeadline);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("focus", checkDeadline);
      document.removeEventListener("visibilitychange", checkDeadline);
    };
  }, [attempt, invalidate]);
  const frozen = creating || !!attempt || invalidated;
  const denied = !!attempt || invalidated || blocksResubmission(createError);
  const canAttach = ready && canWrite && canQueue && !denied && !creating;

  React.useLayoutEffect(() => {
    active.current = true;
    const pending = readers.current;
    return () => {
      active.current = false;
      current.current?.discard();
      current.current = undefined;
      for (const reader of pending.values()) reader.abort();
      pending.clear();
    };
  }, []);

  React.useEffect(() => {
    if (canReadProject === false || !ready || !canWrite || invalidated) {
      setRoles([]);
      return;
    }
    let cancelled = false;
    // Standalone callers predate the Board filter. Resolve their implicit
    // default for role visibility without changing the legacy POST shape.
    const roleTeam = canReadProject === undefined && !teamId
      ? api.listTeams?.(projectId)?.then(teams => {
          const defaults = teams.filter(item => item.project_id === projectId && item.is_default && !item.archived_at);
          return defaults.length === 1 ? defaults[0]?.id : undefined;
        }).catch(() => undefined)
      : teamId;
    Promise.all([api.listRoles(projectId), roleTeam])
      .then(([items, id]) => {
        if (!cancelled) setRoles(targetRoles(items, projectId, id));
      })
      .catch(error => {
        if (cancelled) return;
        setRoles([]);
        if (roleRevision && blocksResubmission(error)) setCreateError(error);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, teamId, ready, canReadProject, canWrite, invalidated, roleRevision]);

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
      setAttachments(previous => [...previous, { id, file, filename, size: file.size }]);
      const finish = (data: string | null) => {
        if (!readers.current.delete(id)) return;
        setAttachments(previous => previous.map(item => item.id === id ? { ...item, data } : item));
      };
      void readFileAsBase64(file, reader.signal).then(data => finish(data || null), () => finish(null));
    }
  };

  const removeAttachment = (id: string) => {
    if (frozen) return;
    readers.current.get(id)?.abort();
    readers.current.delete(id);
    setAttachments((previous) => previous.filter((item) => item.id !== id));
    setLocalError(null);
  };

  const needsRole = roleKey !== "" && !roles?.some(role => role.key === roleKey);
  const ariaDefault = (lockKind ?? kind) === "implementation";
  const ariaMode = roleKey === "" && ariaDefault;

  const parsedPriority = parsePriorityInput(priority);
  const invalidPriority = priority.trim() !== "" && parsedPriority === undefined;
  // Match the server's Unicode scalar counts, including supplementary characters.
  const messageTooLong = Array.from(message.trim()).length > MAX_MESSAGE_CHARS;
  const criteriaTooLong = Array.from(acceptance.trim()).length > MAX_CRITERIA_CHARS;
  const failed = attachments.find(item => item.data === null);
  const invalidFields = changed ? t("task.create.teamChanged") :
    !canWrite ? t("common.error.forbidden") :
    needsRole ? t("task.create.roleUnavailable") :
    messageTooLong ? t("task.create.messageTooLong", { max: MAX_MESSAGE_CHARS }) :
    criteriaTooLong ? t("task.create.criteriaTooLong", { max: MAX_CRITERIA_CHARS }) :
    invalidPriority ? t("task.create.invalidPriority") :
    failed ? t("task.create.readError", { name: failed.filename }) : null;
  const validation = invalidFields ?? localError;
  const canSave = ready && !checkingTeam && !creating && !denied && !invalidFields && Boolean(message.trim());
  const canSend = canSave && canQueue && attachments.every(item => item.data);
  const canCheck = !!attempt?.submission.check && !scopeChanged && !invalidated &&
    !checkingTeam && !creating;
  const run = React.useCallback(async (submission: ReturnType<typeof taskSubmission>, checking: boolean) => {
    if (!active.current || busy.current || current.current !== submission) return;
    const send = checking ? submission.check : submission.create;
    if (!send) return;
    const live = () => {
      if (!active.current || current.current !== submission) return false;
      if (submission.remaining() > 0) return true;
      invalidate();
      return false;
    };
    if (!live()) return;
    busy.current = true;
    setCreating(true);
    setLocalError(null);
    setCreateError(null);
    try {
      const task = await send();
      if (!live() || !task) return;
      submission.discard();
      onClose();
      onCreated?.(task);
    } catch (caught) {
      if (!live()) return;
      if (caught instanceof HubApiError && (caught.status === 401 || caught.status === 403)) {
        if (checking) invalidate();
        else {
          discard();
          setAttachments([]);
          setCreateError(caught);
        }
      } else if (checking) {
        // A 404 may precede the original commit. Only a manual lookup can retry.
        setCheckFailed(true);
      } else if (caught instanceof HubApiError && caught.status >= 400 && caught.status < 500 &&
        caught.status !== 408 && caught.code !== "network_error" && caught.code !== "idempotency_conflict") {
        discard();
        if (roleKey && caught.status === 422 && caught.code === "validation_failed" &&
          Array.isArray(caught.issues) && caught.issues.some(issue => issue?.location === "body" &&
            issue.path === "/role_key" && issue.code === "invalid_reference")) {
          setRoleKey(null);
          setRoles(undefined);
          setAdvanced(true);
          refreshRoles();
        } else setCreateError(caught);
      }
    } finally {
      busy.current = false;
      if (active.current) setCreating(false);
    }
  }, [discard, invalidate, onClose, onCreated, roleKey]);
  const handleCreate = (backlog = false) => {
    if (!active.current || busy.current || !canSave || readers.current.size > 0) return;
    if (backlog ? attachments.length > 0 || lockKind : !canSend) return;
    const files: IntakeAttachmentInput[] = [];
    for (const { filename, data } of attachments) {
      if (!data) return;
      files.push({ filename, data_base64: data });
    }
    const input: CreateIntakeInput = {
      message: message.trim(),
      ...(teamId ? { team_id: teamId } : {}),
      ...(acceptance.trim() ? { acceptance_criteria: acceptance.trim() } : {}),
      ...(roleKey?.trim() ? { role_key: roleKey.trim() } : {}),
      ...(lockKind || kind !== "implementation" ? { kind: lockKind ?? kind } : {}),
      ...(parsedPriority ? { priority: parsedPriority } : {}),
      ...(files.length > 0 ? { attachments: files } : {}),
    };
    const submission = taskSubmission(api, projectId, input, backlog);
    current.current = submission;
    setAttempt({ submission, canQueue, canReadProject });
    void run(submission, false);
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
          {choosing ? (
            <label className="grid gap-1 text-xs text-secondary">
              {t("task.create.team")}
              <Select value="" disabled={changed || checkingTeam} aria-label={t("task.create.team")}
                onChange={event => setTeam(target.choices?.find(item => item.id === event.target.value))}>
                <option disabled value="">{t("task.create.chooseTeam")}</option>
                {target.choices?.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
              </Select>
            </label>
          ) : (
            <p className="text-sm font-medium text-primary [overflow-wrap:anywhere]" data-task-target="true">
              {t("task.create.team")}: {team
                ? route === "default" ? t("task.create.defaultTeam", { name: team.name }) : team.name
                : t("task.create.implicit")}
            </p>
          )}
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-message">
            {t("task.create.message")}
            <Textarea
              id="hub-new-task-message"
              data-testid="hub-new-task-message"
              rows={6}
              aria-invalid={messageTooLong}
              disabled={frozen || choosing}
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
                  {attachment.data && <AttachmentPreview file={attachment.file} data={attachment.data}
                    label={t("task.create.preview", { name: attachment.filename })} />}
                  <span className="max-w-52 truncate text-primary">{attachment.filename}</span>
                  <span className="text-xs text-muted" aria-live="polite">
                    {attachment.data === undefined ? t("task.create.reading")
                      : `${i18n.formatNumber(Math.max(1, Math.round(attachment.size / 1024)))} KiB`}
                  </span>
                  <button
                    type="button"
                    disabled={frozen}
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
              disabled={creating || choosing}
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
                  disabled={frozen}
                  onChange={(event) => setAcceptance(event.target.value)}
                />
              </label>
              <div className="grid gap-2 sm:grid-cols-3">
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-task-role">
                  {t("task.field.role")}
                  <Select
                    id="hub-new-task-role"
                    value={needsRole ? ":choose:" : roleKey ?? ""}
                    aria-invalid={needsRole}
                    disabled={creating || denied || !ready || !canWrite || checkingTeam || !roles}
                    onChange={({ target: { value } }) => {
                      if (value === "" || roles?.some(role => role.key === value)) setRoleKey(value);
                    }}
                  >
                    {needsRole && <option disabled value=":choose:">{t("task.create.chooseRole")}</option>}
                    <option value="">{t(ariaDefault ? "task.create.roleAria" : "task.create.roleDefault")}</option>
                    {roles?.map((role) => (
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
                    disabled={frozen || Boolean(lockKind)}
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
                    disabled={frozen}
                    onChange={(event) => setPriority(event.target.value)}
                  />
                </label>
              </div>
            </div>
          ) : null}

          {checkingTeam && <span role="status" className="text-xs text-muted">{t("common.loading")}</span>}
          {validation ? (
            <p
              role="alert"
              data-testid="hub-new-task-validation-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {validation}
            </p>
          ) : null}
          {(attempt || invalidated) && !creating && (
            <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
              {t(invalidated ? "task.create.checkUnavailable" : checkFailed ? "task.create.checkFailed" : "task.create.uncertain")}
            </p>
          )}
          {createError ? (
            <p
              role="alert"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {localizedError(i18n, createError)}
            </p>
          ) : null}
        </div>
        <DialogFooter className="flex-wrap">
          <Button variant="secondary" onClick={onClose} disabled={creating}>
            {t("common.cancel")}
          </Button>
          {(attempt?.submission.check || invalidated) && !creating && (
            <Button variant="primary" disabled={!canCheck} onClick={() => {
              if (canCheck && attempt) void run(attempt.submission, true);
            }}>
              {t("task.create.check")}
            </Button>
          )}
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

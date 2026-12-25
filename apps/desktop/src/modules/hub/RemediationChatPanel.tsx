import * as React from "react";
import { MessageSquare, Send, X } from "lucide-react";
import { Badge, Button, Textarea } from "@atrium/ui";

import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubApi, RemediationChatStatus, RemediationChatView } from "./types";

const MAX_CHAT_CHARS = 4000;

export interface RemediationChatPanelProps {
  api: HubApi;
  projectId: string;
  taskId: string;
  canWrite: boolean;
  onUseGuidance?: (text: string) => void;
}

function statusLabel(
  t: ReturnType<typeof useHubI18n>["t"],
  status: RemediationChatStatus,
): string {
  switch (status) {
    case "active":
      return t("chat.status.active");
    case "waiting":
      return t("chat.status.waiting");
    case "closed":
      return t("chat.status.closed");
    default:
      return t("chat.status.unavailable");
  }
}

function authorLabel(
  t: ReturnType<typeof useHubI18n>["t"],
  author: string,
): string {
  if (author === "human") return t("chat.author.human");
  if (author === "agent") return t("chat.author.agent");
  return t("chat.author.system");
}

export function RemediationChatPanel({
  api,
  projectId,
  taskId,
  canWrite,
  onUseGuidance,
}: RemediationChatPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [chat, setChat] = React.useState<RemediationChatView | null>(null);
  const [draft, setDraft] = React.useState("");
  const [opening, setOpening] = React.useState(false);
  const [sending, setSending] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const [validationError, setValidationError] = React.useState<string | null>(null);

  React.useEffect(() => {
    setChat(null);
    setDraft("");
    setError(null);
    setValidationError(null);
    setOpening(false);
    setSending(false);
  }, [projectId, taskId]);

  const openChat = async (fresh: boolean) => {
    if (opening || sending) return;
    setOpening(true);
    setError(null);
    setValidationError(null);
    try {
      const opened = await api.openRemediationChat(projectId, taskId, fresh ? { new: true } : {});
      setChat(opened);
      setDraft("");
    } catch (caught) {
      setError(caught);
    } finally {
      setOpening(false);
    }
  };

  const sendMessage = async () => {
    if (!chat || !canWrite || sending) return;
    setError(null);
    const trimmed = draft.trim();
    const chars = Array.from(trimmed);
    if (chars.length === 0) {
      setValidationError(t("chat.required"));
      return;
    }
    if (chars.length > MAX_CHAT_CHARS) {
      setValidationError(t("chat.tooLong"));
      return;
    }
    setValidationError(null);
    setSending(true);
    try {
      const updated = await api.sendRemediationChatMessage(projectId, taskId, chat.id, trimmed);
      setChat(updated);
      setDraft("");
    } catch (caught) {
      setError(caught);
      // Refetch so an honest unavailable notice/provider message is visible.
      try {
        const refreshed = await api.getRemediationChat(projectId, taskId, chat.id);
        setChat(refreshed);
        setDraft("");
      } catch {
        // Keep the previous chat and the original send error visible.
      }
    } finally {
      setSending(false);
    }
  };

  const closeChat = async () => {
    if (!chat || !canWrite || sending) return;
    setError(null);
    try {
      const closed = await api.closeRemediationChat(projectId, taskId, chat.id);
      setChat(closed);
    } catch (caught) {
      setError(caught);
    }
  };

  const lastAgentMessageId = React.useMemo(() => {
    if (!chat) return undefined;
    for (let index = chat.messages.length - 1; index >= 0; index -= 1) {
      const message = chat.messages[index];
      if (message && message.author === "agent") return message.id;
    }
    return undefined;
  }, [chat]);

  const busy = opening || sending;
  const status = chat?.status;

  return (
    <section
      data-testid="remediation-chat"
      data-update-pending={Boolean(draft || sending)}
      data-chat-status={status}
      className="rounded-md border border-subtle bg-panel p-3"
    >
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
        {t("task.section.chat")}
      </h3>
      <p className="text-xs text-muted">{t("chat.hint")}</p>
      {error ? (
        <div
          role="alert"
          data-chat-error="true"
          className="mt-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, error)}
        </div>
      ) : null}
      {!chat ? (
        <div className="mt-2">
          <Button
            variant="secondary"
            size="xs"
            data-chat-open="true"
            disabled={!canWrite || busy}
            onClick={() => void openChat(false)}
          >
            <MessageSquare className="size-3" aria-hidden="true" />
            {opening ? t("chat.opening") : t("chat.open")}
          </Button>
        </div>
      ) : (
        <div className="mt-2 grid gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <Badge
              variant={
                status === "closed"
                  ? "neutral"
                  : status === "unavailable"
                    ? "warning"
                    : "info"
              }
              data-chat-status-badge={status}
            >
              {statusLabel(t, chat.status)}
            </Badge>
            {chat.run_id ? (
              <span className="font-mono text-xs text-muted">
                {t("chat.runLinked", { id: chat.run_id })}
              </span>
            ) : null}
            {canWrite && status !== "closed" ? (
              <Button
                variant="ghost"
                size="xs"
                data-chat-close="true"
                disabled={busy || status === "waiting"}
                onClick={() => void closeChat()}
                className="ml-auto"
              >
                <X className="size-3" aria-hidden="true" />
                {t("chat.close")}
              </Button>
            ) : null}
          </div>
          <ul className="grid max-h-80 gap-1.5 overflow-auto" data-chat-messages="true">
            {chat.messages.map((message) => (
              <li
                key={message.id}
                data-chat-message={message.id}
                data-chat-author={message.author}
                data-chat-kind={message.kind}
                className="rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
              >
                <div className="mb-1 flex flex-wrap items-center gap-1.5 text-xs uppercase tracking-wide text-muted">
                  <span>{authorLabel(t, message.author)}</span>
                  <span>{i18n.formatDate(message.created_at)}</span>
                </div>
                <p className="whitespace-pre-wrap break-words text-primary">{message.content}</p>
                {message.id === lastAgentMessageId && onUseGuidance && canWrite ? (
                  <div className="mt-1.5">
                    <Button
                      variant="secondary"
                      size="xs"
                      data-chat-use-guidance="true"
                      onClick={() => onUseGuidance(message.content)}
                    >
                      {t("chat.useGuidance")}
                    </Button>
                  </div>
                ) : null}
              </li>
            ))}
          </ul>
          {canWrite && status !== "closed" ? (
            <div className="grid gap-1.5">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-chat-message">
                {t("chat.messageLabel")}
                <Textarea
                  id="hub-chat-message"
                  data-chat-input="true"
                  rows={3}
                  maxLength={MAX_CHAT_CHARS}
                  placeholder={t("chat.placeholder")}
                  value={draft}
                  disabled={sending || status === "waiting"}
                  onChange={(event) => setDraft(event.target.value)}
                />
              </label>
              {validationError ? (
                <p role="alert" data-chat-validation="true" className="text-xs text-danger">
                  {validationError}
                </p>
              ) : null}
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="primary"
                  size="xs"
                  data-chat-send="true"
                  disabled={sending || status === "waiting"}
                  onClick={() => void sendMessage()}
                >
                  <Send className="size-3" aria-hidden="true" />
                  {sending || status === "waiting" ? t("chat.sending") : t("chat.send")}
                </Button>
                <Button
                  variant="ghost"
                  size="xs"
                  data-chat-new="true"
                  disabled={busy || status === "waiting"}
                  onClick={() => void openChat(true)}
                >
                  {t("chat.new")}
                </Button>
              </div>
            </div>
          ) : null}
          {canWrite && status === "closed" ? (
            <div>
              <Button
                variant="secondary"
                size="xs"
                data-chat-new="true"
                disabled={busy}
                onClick={() => void openChat(true)}
              >
                {t("chat.new")}
              </Button>
            </div>
          ) : null}
          {status === "closed" ? (
            <p className="text-xs text-muted" data-chat-closed-note="true">
              {t("chat.closed")}
            </p>
          ) : null}
        </div>
      )}
    </section>
  );
}

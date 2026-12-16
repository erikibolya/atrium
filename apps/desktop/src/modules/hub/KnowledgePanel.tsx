import * as React from "react";
import { BookOpen, Plus, RefreshCw, ShieldCheck, XCircle } from "lucide-react";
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
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubPermissions } from "./permissions";
import type {
  HubApi,
  KnowledgeDocumentView,
  KnowledgeScope,
  KnowledgeStatus,
} from "./types";

export interface KnowledgePanelProps {
  api: HubApi;
  projectId: string;
  permissions: HubPermissions;
}

interface DecisionState {
  kind: "approve" | "reject";
  doc: KnowledgeDocumentView;
}

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

const statusBadgeVariant: Record<
  KnowledgeStatus,
  "success" | "warning" | "neutral" | "danger"
> = {
  active: "success",
  proposed: "warning",
  superseded: "neutral",
  rejected: "danger",
};

export function KnowledgePanel({ api, projectId, permissions }: KnowledgePanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [active, setActive] = React.useState<KnowledgeDocumentView[]>([]);
  const [proposed, setProposed] = React.useState<KnowledgeDocumentView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [title, setTitle] = React.useState("");
  const [summary, setSummary] = React.useState("");
  const [body, setBody] = React.useState("");
  const [scope, setScope] = React.useState<KnowledgeScope>("project");
  const [roleKey, setRoleKey] = React.useState("programmer");
  const [decision, setDecision] = React.useState<DecisionState | null>(null);
  const [decisionNote, setDecisionNote] = React.useState("");

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .listKnowledge(projectId, ["active", "proposed"])
      .then((items) => {
        if (cancelled) return;
        // Strict split by status: a Proposed row is never rendered as Active.
        setActive(items.filter((item) => item.status === "active"));
        setProposed(items.filter((item) => item.status === "proposed"));
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setError(caught);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setActive([]);
    setProposed([]);
    setNotice(null);
    setActionError(null);
  }, [projectId]);

  const handlePropose = () => {
    if (!title.trim() || !body.trim() || !permissions.canProposeKnowledge) return;
    setPending("propose");
    setActionError(null);
    api
      .proposeKnowledge(projectId, {
        title: title.trim(),
        body: body.trim(),
        scope,
        ...(summary.trim() ? { summary: summary.trim() } : {}),
        ...(scope === "role" ? { role_key: roleKey } : {}),
      })
      .then((created) => {
        // Always land in Proposed, never Active, regardless of server status field.
        if (created.status === "proposed") {
          setProposed((previous) => [created, ...previous]);
        } else if (created.status === "active") {
          // Defensive: server responses are authoritative, but never render it as active from
          // the proposal flow.
          setProposed((previous) => [
            { ...created, status: "proposed" },
            ...previous,
          ]);
        }
        setTitle("");
        setSummary("");
        setBody("");
        setNotice({ key: "knowledge.proposeDone" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleDecision = () => {
    if (!decision) return;
    const { kind, doc } = decision;
    setPending(kind);
    setActionError(null);
    const note = decisionNote.trim();
    const request =
      kind === "approve"
        ? api.approveKnowledge(projectId, doc.id, doc.revision, note || undefined)
        : api.rejectKnowledge(projectId, doc.id, doc.revision, note || undefined);
    request
      .then((updated) => {
        setProposed((previous) => previous.filter((item) => item.id !== updated.id));
        if (updated.status === "active") {
          setActive((previous) => [updated, ...previous.filter((item) => item.id !== updated.id)]);
        } else if (kind === "approve" && doc.status === "proposed") {
          // If server returned a non-active status, never move it into Active.
          setProposed((previous) => [updated, ...previous.filter((item) => item.id !== updated.id)]);
        }
        setDecision(null);
        setDecisionNote("");
        setNotice({ key: kind === "approve" ? "knowledge.approveDone" : "knowledge.rejectDone" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const canPropose = permissions.canProposeKnowledge;
  const canApprove = permissions.canApproveKnowledge;

  return (
    <section
      data-hub-view="knowledge"
      aria-label={t("knowledge.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <BookOpen className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("knowledge.title")}</h2>
        <span className="text-xs text-muted">{t("knowledge.proposedNeverActive")}</span>
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-3">
        {notice ? (
          <div
            role="status"
            aria-live="polite"
            data-knowledge-notice={notice.key}
            className="mb-2 rounded-md border border-success-border bg-success-bg px-3 py-2 text-xs text-success"
          >
            {t(notice.key, notice.params)}
          </div>
        ) : null}
        {actionError ? (
          <div
            role="alert"
            data-hub-state={isRevokedError(actionError) ? "revoked" : "error"}
            className="mb-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            {localizedError(i18n, actionError)}
          </div>
        ) : null}
        {loading && active.length === 0 && proposed.length === 0 ? (
          <div role="status" className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary">
            {t("knowledge.loading")}
          </div>
        ) : null}
        {error ? (
          <div
            role="alert"
            data-hub-state={isNetworkError(error) ? "offline" : isRevokedError(error) ? "revoked" : "error"}
            className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            <span>
              {t("knowledge.error")} {localizedError(i18n, error)}
            </span>
            <Button
              variant="secondary"
              size="xs"
              onClick={() => setReloadKey((key) => key + 1)}
              className="motion-reduce:transition-none"
            >
              <RefreshCw className="size-3" aria-hidden="true" />
              {t("common.retry")}
            </Button>
          </div>
        ) : null}

        <div className="mx-auto grid max-w-6xl gap-3 lg:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
          <div
            data-knowledge-section="active"
            aria-label={t("knowledge.active")}
            className="grid content-start gap-2"
          >
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("knowledge.active")}
              </h3>
              <Badge variant="success" data-knowledge-count="active">
                {i18n.formatNumber(active.length)}
              </Badge>
            </div>
            {active.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-4 text-xs text-muted">
                {t("knowledge.emptyActive")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list">
                {active
                  .filter((doc) => doc.status === "active")
                  .map((doc) => (
                    <KnowledgeDocumentCard key={doc.id} doc={doc} />
                  ))}
              </ul>
            )}
          </div>

          <div
            data-knowledge-section="proposed"
            aria-label={t("knowledge.proposed")}
            className="grid content-start gap-2"
          >
            <div className="flex items-center gap-2">
              <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                {t("knowledge.proposed")}
              </h3>
              <Badge variant="warning" data-knowledge-count="proposed">
                {i18n.formatNumber(proposed.length)}
              </Badge>
            </div>
            {!canApprove ? (
              <p className="rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
                {t("knowledge.humanOnly")}
              </p>
            ) : null}
            {proposed.length === 0 ? (
              <p className="rounded-md border border-dashed border-default bg-panel p-4 text-xs text-muted">
                {t("knowledge.emptyProposed")}
              </p>
            ) : (
              <ul className="grid gap-2" role="list">
                {proposed
                  .filter((doc) => doc.status === "proposed")
                  .map((doc) => (
                    <li key={doc.id}>
                      <KnowledgeDocumentCard doc={doc} />
                      {canApprove ? (
                        <div className="mt-1.5 flex flex-wrap gap-1.5">
                          <Button
                            variant="primary"
                            size="xs"
                            data-knowledge-approve={doc.id}
                            disabled={pending !== null}
                            onClick={() => {
                              setActionError(null);
                              setDecisionNote("");
                              setDecision({ kind: "approve", doc });
                            }}
                            className="motion-reduce:transition-none"
                          >
                            <ShieldCheck className="size-3" aria-hidden="true" />
                            {t("knowledge.approve")}
                          </Button>
                          <Button
                            variant="danger"
                            size="xs"
                            data-knowledge-reject={doc.id}
                            disabled={pending !== null}
                            onClick={() => {
                              setActionError(null);
                              setDecisionNote("");
                              setDecision({ kind: "reject", doc });
                            }}
                            className="motion-reduce:transition-none"
                          >
                            <XCircle className="size-3" aria-hidden="true" />
                            {t("knowledge.reject")}
                          </Button>
                        </div>
                      ) : null}
                    </li>
                  ))}
              </ul>
            )}
          </div>
        </div>

        {canPropose ? (
          <form
            className="mx-auto mt-4 grid max-w-6xl gap-2 rounded-md border border-subtle bg-panel p-3"
            aria-label={t("knowledge.proposeTitle")}
            onSubmit={(event) => {
              event.preventDefault();
              handlePropose();
            }}
          >
            <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
              {t("knowledge.proposeTitle")}
            </h3>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-title">
                {t("knowledge.titleField")}
                <Input
                  id="hub-knowledge-title"
                  value={title}
                  onChange={(event) => setTitle(event.target.value)}
                  required
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-summary">
                {t("knowledge.summaryField")}
                <Input
                  id="hub-knowledge-summary"
                  value={summary}
                  onChange={(event) => setSummary(event.target.value)}
                />
              </label>
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-scope">
                {t("knowledge.scope")}
                <Select
                  id="hub-knowledge-scope"
                  value={scope}
                  onChange={(event) => setScope(event.target.value as KnowledgeScope)}
                >
                  <option value="project">{t("knowledge.scope.project")}</option>
                  <option value="role">{t("knowledge.scope.role")}</option>
                </Select>
              </label>
              {scope === "role" ? (
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-role">
                  {t("knowledge.roleKey")}
                  <Select
                    id="hub-knowledge-role"
                    value={roleKey}
                    onChange={(event) => setRoleKey(event.target.value)}
                  >
                    <option value="programmer">{t("knowledge.role.programmer")}</option>
                    <option value="reviewer">{t("knowledge.role.reviewer")}</option>
                    <option value="orchestrator">{t("knowledge.role.orchestrator")}</option>
                  </Select>
                </label>
              ) : null}
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-body">
              {t("knowledge.bodyField")}
              <Textarea
                id="hub-knowledge-body"
                rows={4}
                value={body}
                onChange={(event) => setBody(event.target.value)}
                required
              />
            </label>
            <div>
              <Button
                type="submit"
                variant="primary"
                size="sm"
                disabled={pending !== null || !title.trim() || !body.trim()}
                className="motion-reduce:transition-none"
              >
                <Plus className="size-3.5" aria-hidden="true" />
                {pending === "propose" ? t("common.working") : t("knowledge.propose")}
              </Button>
            </div>
          </form>
        ) : null}
      </div>

      <Dialog
        open={decision !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDecision(null);
            setDecisionNote("");
          }
        }}
      >
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {decision?.kind === "approve" ? t("knowledge.approveTitle") : t("knowledge.rejectTitle")}
            </DialogTitle>
            <DialogDescription>{decision?.doc.title ?? ""}</DialogDescription>
          </DialogHeader>
          {decision?.kind === "approve" ? (
            <ul className="list-disc pl-4 text-xs text-secondary">
              <li>{t("knowledge.approveConsequence1")}</li>
              <li>{t("knowledge.approveConsequence2")}</li>
            </ul>
          ) : null}
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-knowledge-note">
            {t("knowledge.decisionNote")}
            <Textarea
              id="hub-knowledge-note"
              value={decisionNote}
              onChange={(event) => setDecisionNote(event.target.value)}
            />
          </label>
          {actionError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, actionError)}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => {
                setDecision(null);
                setDecisionNote("");
              }}
              disabled={pending !== null}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={decision?.kind === "approve" ? "primary" : "danger"}
              onClick={handleDecision}
              disabled={pending !== null}
              data-knowledge-confirm={decision?.kind}
            >
              {pending !== null
                ? t("common.working")
                : decision?.kind === "approve"
                  ? t("knowledge.approve")
                  : t("knowledge.reject")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function KnowledgeDocumentCard({ doc }: { doc: KnowledgeDocumentView }) {
  const i18n = useHubI18n();
  const { t } = i18n;
  return (
    <article
      data-knowledge-doc={doc.id}
      data-knowledge-status={doc.status}
      className="rounded-md border border-subtle bg-panel p-2.5 text-xs"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <Badge variant={statusBadgeVariant[doc.status]} data-knowledge-status-badge={doc.status}>
          {t(`knowledge.${doc.status}`)}
        </Badge>
        <h4 className="min-w-0 flex-1 truncate text-sm font-medium text-primary">{doc.title}</h4>
        {doc.origin === "curator" ? (
          <Badge variant="info">{t("knowledge.origin.curator")}</Badge>
        ) : null}
      </div>
      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-muted">
        <span>
          {t("knowledge.scope")}: {t(`knowledge.scope.${doc.scope}`)}
        </span>
        {doc.role_key ? <span>{doc.role_key}</span> : null}
        {doc.stable_key ? <span className="font-mono">{doc.stable_key}</span> : null}
        <span>{t("knowledge.caps", { version: doc.version, bytes: doc.content_bytes })}</span>
        <span>{i18n.formatDate(doc.updated_at)}</span>
      </div>
      {doc.summary ? <p className="mt-1 text-secondary">{doc.summary}</p> : null}
      <p className="mt-1.5 whitespace-pre-wrap break-words text-primary">{doc.body}</p>
      {doc.citations.length > 0 ? (
        <div className="mt-1.5">
          <p className="text-[10px] uppercase tracking-wide text-muted">{t("knowledge.citations")}</p>
          <ul className="list-disc pl-4 text-[11px] text-secondary">
            {doc.citations.map((citation, index) => (
              <li key={`${doc.id}-citation-${index}`} className="break-all">
                <span className="font-mono">{citation.kind}</span>:{" "}
                {citation.label ? `${citation.label} (${citation.reference})` : citation.reference}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {doc.decision_note ? (
        <p className="mt-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-secondary">
          {doc.decision_note}
        </p>
      ) : null}
    </article>
  );
}

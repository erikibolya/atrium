import * as React from "react";
import {
  Check,
  Copy,
  KeyRound,
  Link2,
  ListChecks,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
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
  cn,
  type BadgeVariant,
} from "@atrium/ui";

import type { CaptureLocale, CaptureProjectOption } from "../types";
import {
  translatePairing,
  type PairingMessageKey,
  type PairingMessageParams,
} from "./catalog";
import {
  CAPTURE_PAIRING_SCOPES,
  buildCaptureTokenName,
  type CreatedPairingToken,
  type PairingClient,
  type PairingTokenMeta,
} from "./pairing-client";
import {
  CAPTURE_STATUS_IDS,
  captureStatusLabel,
  captureStatusTone,
  type CaptureStatusId,
} from "./status";

export interface PairingConnectionProps {
  locale?: CaptureLocale;
  profileId?: string | null;
  serverUrl?: string;
  profileName?: string;
  projects: readonly CaptureProjectOption[];
  activeProjectId?: string | null;
  /** Injectable pairing client (production adapter over P6-01 apiRequest). */
  client: PairingClient;
  className?: string;
}

const STATUS_BADGE: Record<"neutral" | "info" | "warning" | "danger" | "success", BadgeVariant> = {
  neutral: "neutral",
  info: "info",
  warning: "warning",
  danger: "danger",
  success: "success",
};

const ERROR_KEYS: Record<string, PairingMessageKey> = {
  project_required: "pairing.error.projectRequired",
  project_not_visible: "pairing.error.projectNotVisible",
  forbidden_scope: "pairing.error.forbiddenScope",
  validation_failed: "pairing.error.validation",
  auth_required: "pairing.error.auth",
  session_expired: "pairing.error.auth",
  invalid_token: "pairing.error.auth",
  forbidden: "pairing.error.forbidden",
  insufficient_scope: "pairing.error.forbidden",
  rate_limited: "pairing.error.rateLimited",
  network_error: "pairing.error.network",
  invalid_response: "pairing.error.invalidResponse",
};

function errorKey(error: unknown): PairingMessageKey {
  const code =
    error && typeof error === "object" && typeof (error as { code?: unknown }).code === "string"
      ? (error as { code: string }).code
      : "";
  return ERROR_KEYS[code] ?? "pairing.error.generic";
}

function initialSelectedProjects(
  projects: readonly CaptureProjectOption[],
  activeProjectId: string | null | undefined,
): string[] {
  const ids = new Set(projects.map((project) => project.id));
  if (activeProjectId && ids.has(activeProjectId)) return [activeProjectId];
  if (projects.length === 1) return [projects[0]!.id];
  return [];
}

function formatTokenDate(locale: CaptureLocale, value: string | null): string | null {
  if (!value) return null;
  const parsed = new Date(value);
  if (Number.isNaN(parsed.getTime())) return null;
  try {
    return new Intl.DateTimeFormat(locale === "cs" ? "cs-CZ" : "en-US", {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(parsed);
  } catch {
    return value;
  }
}

export function PairingConnection({
  locale = "en",
  profileId,
  serverUrl,
  profileName,
  projects,
  activeProjectId,
  client,
  className,
}: PairingConnectionProps) {
  const t = (key: PairingMessageKey, params?: PairingMessageParams) =>
    translatePairing(locale, key, params);
  const [open, setOpen] = React.useState(false);
  const [tokenName, setTokenName] = React.useState(() =>
    buildCaptureTokenName(undefined, profileName),
  );
  const [selectedProjectIds, setSelectedProjectIds] = React.useState<string[]>(() =>
    initialSelectedProjects(projects, activeProjectId),
  );
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<PairingMessageKey | null>(null);
  const [created, setCreated] = React.useState<CreatedPairingToken | null>(null);
  const [copied, setCopied] = React.useState<"token" | "url" | null>(null);
  const [copyError, setCopyError] = React.useState(false);
  const [tokens, setTokens] = React.useState<PairingTokenMeta[] | null>(null);
  const [tokensLoading, setTokensLoading] = React.useState(false);
  const [tokensError, setTokensError] = React.useState(false);
  const [revokeTarget, setRevokeTarget] = React.useState<PairingTokenMeta | null>(null);
  const [revokingId, setRevokingId] = React.useState<string | null>(null);
  const [revokeError, setRevokeError] = React.useState<PairingMessageKey | null>(null);
  const [revokedNotice, setRevokedNotice] = React.useState(false);
  const loadSeqRef = React.useRef(0);

  const projectKey = projects.map((project) => project.id).join(",");
  React.useEffect(() => {
    setSelectedProjectIds((previous) => {
      const visible = new Set(projects.map((project) => project.id));
      const kept = previous.filter((id) => visible.has(id));
      if (kept.length > 0) return kept;
      return initialSelectedProjects(projects, activeProjectId);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectKey, activeProjectId]);

  React.useEffect(() => {
    setTokenName(buildCaptureTokenName(undefined, profileName));
  }, [profileName]);

  // Clear the one-time token and close the wizard if the profile/server context changes so
  // metadata/tokens from one account never linger in another profile's dialog.
  React.useEffect(() => {
    setCreated(null);
    setCopied(null);
    setCopyError(false);
    setOpen(false);
    setTokens(null);
    setTokensError(false);
    setRevokeTarget(null);
    setRevokeError(null);
    setRevokedNotice(false);
  }, [profileId, serverUrl, profileName]);

  const loadTokens = React.useCallback(async () => {
    const seq = ++loadSeqRef.current;
    setTokensLoading(true);
    setTokensError(false);
    try {
      const list = await client.listTokens();
      if (seq !== loadSeqRef.current) return;
      setTokens(list);
    } catch {
      if (seq !== loadSeqRef.current) return;
      setTokensError(true);
    } finally {
      if (seq === loadSeqRef.current) setTokensLoading(false);
    }
  }, [client]);

  const resetSensitive = React.useCallback(() => {
    setCreated(null);
    setCopied(null);
    setCopyError(false);
    setRevokeTarget(null);
    setRevokeError(null);
    setCreateError(null);
    setRevokedNotice(false);
  }, []);

  const handleOpenChange = (next: boolean) => {
    setOpen(next);
    if (next) {
      setRevokedNotice(false);
      void loadTokens();
    } else {
      // Shown-once contract: closing always drops the plaintext token from component state.
      resetSensitive();
    }
  };

  const toggleProject = (projectId: string) => {
    setCreateError(null);
    setSelectedProjectIds((previous) =>
      previous.includes(projectId)
        ? previous.filter((id) => id !== projectId)
        : [...previous, projectId],
    );
  };

  const handleCopy = async (kind: "token" | "url", value: string) => {
    setCopyError(false);
    try {
      const clipboard = typeof navigator !== "undefined" ? navigator.clipboard : undefined;
      if (!clipboard || typeof clipboard.writeText !== "function") {
        throw new Error("clipboard_unavailable");
      }
      await clipboard.writeText(value);
      setCopied(kind);
    } catch {
      setCopied(null);
      setCopyError(true);
    }
  };

  const handleCreate = async () => {
    if (creating) return;
    setCreateError(null);
    setRevokedNotice(false);
    setCopied(null);
    setCopyError(false);
    if (selectedProjectIds.length === 0) {
      setCreateError("pairing.projectRequired");
      return;
    }
    if (tokenName.trim() === "") {
      setCreateError("pairing.nameRequired");
      return;
    }
    setCreating(true);
    try {
      const result = await client.createToken({
        name: tokenName,
        scopes: CAPTURE_PAIRING_SCOPES,
        projectIds: selectedProjectIds,
        visibleProjects: projects,
        profileName,
      });
      setCreated(result);
      setTokens((previous) => {
        const current = previous ?? [];
        return [result.pat, ...current.filter((item) => item.id !== result.pat.id)];
      });
    } catch (error) {
      setCreated(null);
      setCreateError(errorKey(error));
    } finally {
      setCreating(false);
    }
  };

  const handleRevokeConfirm = async () => {
    if (!revokeTarget || revokingId) return;
    const target = revokeTarget;
    setRevokingId(target.id);
    setRevokeError(null);
    try {
      await client.revokeToken(target.id);
      setTokens((previous) => (previous ?? []).filter((item) => item.id !== target.id));
      if (created?.pat.id === target.id) {
        setCreated(null);
        setCopied(null);
      }
      setRevokeTarget(null);
      setRevokedNotice(true);
    } catch (error) {
      setRevokeError(errorKey(error));
    } finally {
      setRevokingId(null);
    }
  };

  const toggleRevokeTarget = (token: PairingTokenMeta) => {
    setRevokeError(null);
    setRevokeTarget((previous) => (previous?.id === token.id ? null : token));
  };

  return (
    <>
      <Button
        variant="secondary"
        size="xs"
        className={cn("motion-reduce:transition-none", className)}
        aria-haspopup="dialog"
        data-testid="capture-pairing-trigger"
        onClick={() => handleOpenChange(true)}
      >
        <Link2 className="size-3" aria-hidden="true" />
        {t("pairing.open")}
      </Button>

      <Dialog open={open} onOpenChange={handleOpenChange}>
        <DialogContent
          className="max-h-[90vh] max-w-2xl overflow-auto"
          data-testid="capture-pairing-dialog"
          closeLabel={t("pairing.closeDialog")}
        >
          <DialogHeader>
            <DialogTitle className="inline-flex items-center gap-1.5">
              <KeyRound className="size-4 text-brand" aria-hidden="true" />
              {t("pairing.title")}
            </DialogTitle>
            <DialogDescription>{t("pairing.description")}</DialogDescription>
          </DialogHeader>

          {revokedNotice ? (
            <p
              role="status"
              data-testid="pairing-revoked-notice"
              className="rounded-sm border border-success-border bg-success-bg px-2 py-1.5 text-xs text-success"
            >
              {t("pairing.revokedNotice")}
            </p>
          ) : null}

          {created ? (
            <section
              aria-label={t("pairing.tokenOnceTitle")}
              data-testid="pairing-token-once"
              className="space-y-2 rounded-md border border-warning-border bg-warning-bg p-2.5"
            >
              <h3 className="text-xs font-semibold text-warning">{t("pairing.tokenOnceTitle")}</h3>
              <p className="text-[11px] leading-relaxed text-warning">
                {t("pairing.tokenOnceWarning")}
              </p>
              <label
                htmlFor="pairing-created-token"
                className="block text-[11px] font-medium text-secondary"
              >
                {t("pairing.tokenValue")}
              </label>
              <Input
                id="pairing-created-token"
                data-testid="pairing-token-value"
                readOnly
                value={created.token}
                spellCheck={false}
                autoComplete="off"
                className="font-mono text-[11px]"
                onFocus={(event) => event.currentTarget.select()}
              />
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="primary"
                  size="xs"
                  onClick={() => void handleCopy("token", created.token)}
                >
                  {copied === "token" ? (
                    <Check className="size-3" aria-hidden="true" />
                  ) : (
                    <Copy className="size-3" aria-hidden="true" />
                  )}
                  {t("pairing.copyToken")}
                </Button>
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => {
                    setCreated(null);
                    setCopied(null);
                    setCopyError(false);
                  }}
                >
                  {t("pairing.hideToken")}
                </Button>
                <Button
                  variant="ghost"
                  size="xs"
                  className="text-danger hover:bg-danger-bg hover:text-danger"
                  onClick={() => toggleRevokeTarget(created.pat)}
                >
                  <Trash2 className="size-3" aria-hidden="true" />
                  {t("pairing.revoke")}
                </Button>
              </div>
              <p role="status" aria-live="polite" className="text-[11px]">
                {copied === "token" ? (
                  <span className="text-success">{t("pairing.copiedToken")}</span>
                ) : copyError ? (
                  <span className="text-danger">{t("pairing.copyFailed")}</span>
                ) : null}
              </p>
            </section>
          ) : null}

          <section aria-label={t("pairing.serverLabel")} className="space-y-1.5">
            <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
              {t("pairing.serverLabel")}
            </h3>
            <div className="flex flex-wrap items-center gap-1.5">
              <code
                data-testid="pairing-server-url"
                className="min-w-0 flex-1 truncate rounded-sm border border-subtle bg-canvas px-2 py-1 font-mono text-[11px] text-secondary"
              >
                {serverUrl ?? "—"}
              </code>
              <Button
                variant="secondary"
                size="xs"
                disabled={!serverUrl}
                onClick={() => serverUrl && void handleCopy("url", serverUrl)}
              >
                {copied === "url" ? (
                  <Check className="size-3" aria-hidden="true" />
                ) : (
                  <Copy className="size-3" aria-hidden="true" />
                )}
                {t("pairing.copyUrl")}
              </Button>
            </div>
            <p className="text-[11px] text-muted">{t("pairing.serverHint")}</p>
            {copied === "url" ? (
              <p role="status" className="text-[11px] text-success">
                {t("pairing.copiedUrl")}
              </p>
            ) : null}
          </section>

          <section aria-label={t("pairing.scopesLabel")} className="space-y-1.5">
            <h3 className="flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
              <ShieldCheck className="size-3.5 text-brand" aria-hidden="true" />
              {t("pairing.scopesLabel")}
            </h3>
            <ul role="list" className="flex flex-wrap gap-1">
              {CAPTURE_PAIRING_SCOPES.map((scope) => (
                <li key={scope}>
                  <Badge variant="outline" className="font-mono text-[10px]">
                    {scope}
                  </Badge>
                </li>
              ))}
            </ul>
            <p className="text-[11px] text-muted">{t("pairing.scopesHint")}</p>
          </section>

          <section aria-label={t("pairing.projectsLabel")} className="space-y-1.5">
            <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
              {t("pairing.projectsLabel")}
            </h3>
            {projects.length === 0 ? (
              <p
                role="alert"
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-[11px] text-warning"
              >
                {t("pairing.noProjects")}
              </p>
            ) : (
              <ul role="list" className="grid gap-1 sm:grid-cols-2">
                {projects.map((project) => {
                  const checkboxId = `pairing-project-${project.id}`;
                  const checked = selectedProjectIds.includes(project.id);
                  return (
                    <li key={project.id}>
                      <label
                        htmlFor={checkboxId}
                        className={cn(
                          "flex cursor-pointer items-center gap-2 rounded-sm border px-2 py-1.5 text-xs focus-within:ring-2 focus-within:ring-focus-ring",
                          checked
                            ? "border-brand bg-selected text-primary"
                            : "border-subtle bg-panel-raised text-secondary hover:bg-hover",
                        )}
                      >
                        <input
                          id={checkboxId}
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleProject(project.id)}
                          className="size-3.5 accent-[var(--atrium-brand)]"
                        />
                        <span className="min-w-0 flex-1 truncate">{project.name}</span>
                        {project.archived ? (
                          <Badge variant="warning">{t("pairing.projectArchived")}</Badge>
                        ) : null}
                        {project.id === activeProjectId ? (
                          <Badge variant="outline">{t("pairing.projectActive")}</Badge>
                        ) : null}
                      </label>
                    </li>
                  );
                })}
              </ul>
            )}
            <p className="text-[11px] text-muted">{t("pairing.projectsHint")}</p>
            <label htmlFor="pairing-token-name" className="block text-[11px] font-medium text-secondary">
              {t("pairing.nameLabel")}
            </label>
            <Input
              id="pairing-token-name"
              value={tokenName}
              maxLength={120}
              placeholder={t("pairing.namePlaceholder")}
              onChange={(event) => {
                setTokenName(event.target.value);
                setCreateError(null);
              }}
            />
          </section>

          {createError ? (
            <p
              role="alert"
              data-testid="pairing-create-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-xs text-danger"
            >
              {t(createError)}
            </p>
          ) : null}

          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="primary"
              size="sm"
              disabled={
                creating ||
                projects.length === 0 ||
                selectedProjectIds.length === 0 ||
                tokenName.trim() === ""
              }
              onClick={() => void handleCreate()}
              data-testid="pairing-create"
            >
              {creating ? (
                <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <KeyRound className="size-3.5" aria-hidden="true" />
              )}
              {creating ? t("pairing.creating") : t("pairing.create")}
            </Button>
            <span className="text-[11px] text-muted">{t("pairing.keyboardHint")}</span>
          </div>

          <section
            aria-label={t("pairing.extensionStepsTitle")}
            className="space-y-1 rounded-sm border border-subtle bg-panel-raised p-2.5"
          >
            <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
              {t("pairing.extensionStepsTitle")}
            </h3>
            <ol className="list-decimal space-y-1 pl-4 text-[11px] leading-snug text-secondary">
              <li>{t("pairing.extensionSteps.1")}</li>
              <li>{t("pairing.extensionSteps.2")}</li>
              <li>{t("pairing.extensionSteps.3")}</li>
              <li>{t("pairing.extensionSteps.4")}</li>
            </ol>
          </section>

          <section
            aria-label={t("pairing.statusVocabTitle")}
            className="space-y-1.5 rounded-sm border border-subtle bg-panel p-2.5"
          >
            <h3 className="flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
              <ListChecks className="size-3.5 text-brand" aria-hidden="true" />
              {t("pairing.statusVocabTitle")}
            </h3>
            <ul role="list" className="flex flex-wrap gap-1.5">
              {CAPTURE_STATUS_IDS.map((status: CaptureStatusId) => (
                <li key={status}>
                  <Badge variant={STATUS_BADGE[captureStatusTone(status)]}>
                    {captureStatusLabel(locale, status)}
                  </Badge>
                </li>
              ))}
            </ul>
            <p className="text-[11px] text-muted">{t("pairing.statusVocabHint")}</p>
          </section>

          <section aria-label={t("pairing.existingTitle")} className="space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <h3 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
                {t("pairing.existingTitle")}
              </h3>
              <Button
                variant="ghost"
                size="xs"
                onClick={() => void loadTokens()}
                disabled={tokensLoading}
              >
                <RefreshCw
                  className={cn("size-3", tokensLoading && "animate-spin")}
                  aria-hidden="true"
                />
                {t("pairing.retry")}
              </Button>
            </div>
            {tokensLoading && tokens === null ? (
              <p role="status" className="flex items-center gap-1.5 text-xs text-secondary">
                <Loader2 className="size-3.5 animate-spin text-brand" aria-hidden="true" />
                {t("pairing.existingLoading")}
              </p>
            ) : tokensError ? (
              <div
                role="alert"
                className="flex flex-wrap items-center gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1.5 text-[11px] text-danger"
              >
                <span>{t("pairing.existingError")}</span>
                <Button variant="secondary" size="xs" onClick={() => void loadTokens()}>
                  {t("pairing.retry")}
                </Button>
              </div>
            ) : tokens && tokens.length > 0 ? (
              <ul role="list" className="space-y-1.5">
                {tokens.map((token) => {
                  const confirming = revokeTarget?.id === token.id;
                  const createdWhen = formatTokenDate(locale, token.created_at);
                  const usedWhen = formatTokenDate(locale, token.last_used_at);
                  return (
                    <li
                      key={token.id}
                      data-testid={`pairing-token-${token.id}`}
                      className={cn(
                        "space-y-1.5 rounded-sm border p-2 text-xs",
                        confirming
                          ? "border-danger-border bg-danger-bg"
                          : "border-subtle bg-panel-raised",
                      )}
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="min-w-0 flex-1 truncate font-medium text-primary">
                          {token.name}
                        </span>
                        <Badge variant="outline" className="font-mono text-[10px]">
                          {token.token_prefix}…
                        </Badge>
                      </div>
                      <p className="text-[11px] text-secondary">
                        {t("pairing.existingScopes", { scopes: token.scopes.join(", ") })}
                      </p>
                      <p className="text-[11px] text-muted">
                        {t("pairing.existingProjects", { count: token.project_ids.length })}
                        {" · "}
                        {usedWhen
                          ? t("pairing.existingLastUsed", { when: usedWhen })
                          : t("pairing.existingNeverUsed")}
                        {createdWhen
                          ? ` · ${t("pairing.existingCreated", { when: createdWhen })}`
                          : ""}
                      </p>
                      {confirming ? (
                        <div
                          role="alertdialog"
                          aria-label={t("pairing.revokeTitle", { name: token.name })}
                          className="space-y-1.5 rounded-sm border border-danger-border bg-panel p-2"
                        >
                          <p className="text-xs font-medium text-primary">
                            {t("pairing.revokeTitle", { name: token.name })}
                          </p>
                          <p className="text-[11px] text-secondary">{t("pairing.revokeBody")}</p>
                          <div className="flex flex-wrap gap-1.5">
                            <Button
                              variant="danger"
                              size="xs"
                              disabled={revokingId === token.id}
                              onClick={() => void handleRevokeConfirm()}
                              data-testid="pairing-revoke-confirm"
                            >
                              {revokingId === token.id
                                ? t("pairing.revokeWorking")
                                : t("pairing.revokeConfirm")}
                            </Button>
                            <Button
                              variant="secondary"
                              size="xs"
                              disabled={revokingId === token.id}
                              onClick={() => setRevokeTarget(null)}
                            >
                              {t("pairing.cancel")}
                            </Button>
                          </div>
                          {revokeError ? (
                            <p role="alert" className="text-[11px] text-danger">
                              {t(revokeError)}
                            </p>
                          ) : null}
                        </div>
                      ) : (
                        <Button
                          variant="ghost"
                          size="xs"
                          className="text-danger hover:bg-danger-bg hover:text-danger"
                          onClick={() => toggleRevokeTarget(token)}
                        >
                          <Trash2 className="size-3" aria-hidden="true" />
                          {t("pairing.revoke")}
                        </Button>
                      )}
                    </li>
                  );
                })}
              </ul>
            ) : tokens !== null ? (
              <p className="text-xs text-muted">{t("pairing.existingEmpty")}</p>
            ) : null}
          </section>

          <DialogFooter>
            <Button variant="secondary" size="sm" onClick={() => handleOpenChange(false)}>
              {t("pairing.close")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

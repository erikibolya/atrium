import { Badge } from "@atrium/ui";
import type { HubMessageKey } from "./catalog";
import type { PushObservationView } from "./environments";
import { useHubI18n } from "./i18n";

const reasons = [
  "waiting_for_push", "ci_pending", "ci_failed", "access_denied", "provider_unavailable",
  "provider_mismatch", "netsdk1152", "publish_missing", "publish_failed", "publish_mismatch",
  "invalid_evidence", "digest_changed", "digest_mismatch", "not_ready", "branch_changed",
  "newer_build", "target_changed", "review_evidence_missing",
] as const;

function message(reason: string): HubMessageKey {
  const known = reasons.find((code) => code === reason);
  return known ? `push.${known}` : "push.unconfirmed";
}

function attemptUrl({ external_run_url: raw, run_id, run_attempt }: PushObservationView): string | null {
  if (!raw || raw.length > 2048 || /[\u0000-\u0020\u007f\\@?#%]/.test(raw) ||
      !Number.isSafeInteger(run_id) || !Number.isSafeInteger(run_attempt)) return null;
  try {
    const url = new URL(raw);
    const local = url.protocol === "http:" && ["127.0.0.1", "[::1]"].includes(url.hostname);
    return (url.protocol === "https:" || local) && url.href === raw &&
      url.pathname.endsWith(`/actions/runs/${run_id}/attempts/${run_attempt}`) ? raw : null;
  } catch {
    return null;
  }
}

export function PushProgress({
  observation,
  compact = false,
  showName = false,
}: {
  observation: PushObservationView;
  compact?: boolean;
  showName?: boolean;
}) {
  const { t } = useHubI18n();
  const { stage, reason, commit_sha, image_digest, run_id, run_attempt } = observation;
  const problem = reason && reason !== "waiting_for_push" && reason !== "ci_pending" && stage !== "superseded";
  const detail = reason ? t(message(reason)) : undefined;
  const label = run_id && run_attempt ? t("push.run", { run: run_id, attempt: run_attempt }) : null;
  const url = compact ? null : attemptUrl(observation);
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs" data-push-stage={stage}>
      {showName && <span className="font-medium text-primary">{observation.environment_name}</span>}
      <Badge variant={problem ? "warning" : stage === "confirmed" ? "success" : "outline"} title={detail}>
        {t(`push.${stage}`)}
      </Badge>
      {!compact && (
        <>
          <code title={commit_sha} className="text-secondary">{commit_sha.slice(0, 12)}</code>
          {label && (url ? (
            <a href={url} target="_blank" rel="noreferrer" className="text-brand underline underline-offset-2">
              {label}
            </a>
          ) : <span className="text-muted">{label}</span>)}
          {image_digest && <code title={image_digest} className="text-secondary">{image_digest.slice(0, 19)}…</code>}
          {detail && <span className={problem ? "text-warning" : "text-secondary"}>{detail}</span>}
        </>
      )}
    </span>
  );
}

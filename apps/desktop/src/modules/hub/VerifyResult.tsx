import { Badge } from "@atrium/ui";
import { useHubI18n } from "./i18n";
import type { AutonomyFeatureView, VerifyResultView } from "./types";

export function FeatureVerification({ feature }: { feature: AutonomyFeatureView }) {
  const { verify_command: command, verify_exit_code: exit_code, verify_output: output,
    verify_timed_out: timed_out, verify_duration_ms: duration_ms, verify_output_truncated: output_truncated } = feature;
  if ([command, exit_code, output, timed_out, duration_ms, output_truncated].every(value => value == null)) {
    return null;
  }
  return <VerifyResult collapsibleOutput verify={{
    command, exit_code, output, timed_out, duration_ms, output_truncated,
    passed: exit_code == null ? undefined : exit_code === 0,
  }} />;
}

export function VerifyResult({ verify, className, collapsibleOutput }: {
  verify: VerifyResultView; className?: string; collapsibleOutput?: boolean;
}) {
  const { t } = useHubI18n();
  const flag = (value?: boolean) => t(value == null ? "runs.verifyUnknown" : value ? "runs.verifyYes" : "runs.verifyNo");
  const { output } = verify;
  // The server also emits passed=false when the exit code is missing.
  const passed = verify.timed_out || (verify.exit_code != null && verify.exit_code !== 0)
    ? false
    : verify.exit_code == null && !verify.passed ? undefined : verify.passed;
  const outcome = passed == null ? "unknown" : passed ? "passed" : "failed";
  const outputLabel = t("runs.verifyOutput");
  const log = output?.trim() ? (
    <pre tabIndex={0} aria-label={outputLabel}
      className="max-h-48 overflow-auto whitespace-pre-wrap rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary [overflow-wrap:anywhere]">
      {output}
    </pre>
  ) : null;
  return (
    <div className={className} data-verify-result={outcome}>
      <div className="mb-1 flex flex-wrap items-center gap-1.5">
        <h4 className="text-xs font-semibold text-secondary">{t("runs.verify")}</h4>
        <Badge variant={passed == null ? "neutral" : passed ? "success" : "danger"}>
          {t(passed == null ? "runs.verifyResultUnknown" : passed ? "runs.verifyPassed" : "runs.verifyFailed")}
        </Badge>
        {verify.exit_code != null && <Badge variant="outline">{t("runs.exitCode", { code: verify.exit_code })}</Badge>}
      </div>
      <ul className="flex flex-wrap gap-x-3 gap-y-1 text-xs text-secondary">
        <li>{t("runs.verifyTimedOut", { value: flag(verify.timed_out) })}</li>
        {verify.duration_ms != null && <li>{t("runs.verifyDuration", { ms: verify.duration_ms })}</li>}
        <li>{t("runs.verifyTruncated", { value: flag(verify.output_truncated) })}</li>
      </ul>
      {verify.command && <p className="font-mono text-xs text-secondary [overflow-wrap:anywhere]">{verify.command}</p>}
      {collapsibleOutput && log ? (
        <details className="mt-1 text-xs">
          <summary className="cursor-pointer text-secondary">{outputLabel}</summary>
          {log}
        </details>
      ) : (
        <>
          <h5 className="mt-1 text-xs uppercase tracking-wide text-muted">{outputLabel}</h5>
          {log ?? <p className="text-xs text-secondary">{t(output == null ? "runs.verifyMissing" : "runs.verifyBlank")}</p>}
        </>
      )}
    </div>
  );
}

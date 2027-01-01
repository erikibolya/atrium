import { useHubI18n } from "./i18n";
import type { RunDetailView, RunUsageStatus, RunView } from "./types";

type UsageSource = Pick<RunView, "usage" | "usage_status">;

export function selectRunUsage({ evidence, run }: RunDetailView): UsageSource {
  // A legacy usage object must not inherit another source's status.
  return evidence.usage == null ? run : evidence;
}

export function RunUsage({ source }: { source: UsageSource }) {
  const { t, formatCost, formatNumber } = useHubI18n();
  const display = (field: keyof RunUsageStatus) => {
    const amount = source.usage?.[field];
    const status = source.usage_status?.[field];
    if (amount == null || status === "unknown") return "—";
    const value = field === "cost_micros" ? formatCost(amount) : formatNumber(amount);
    return status === "partial" ? t("runs.partialSubtotal", { value }) : value;
  };
  return (
    <>
      <dt className="text-muted">{t("runs.tokensIn")}</dt>
      <dd className="text-right text-primary">{display("input_tokens")}</dd>
      <dt className="text-muted">{t("runs.tokensOut")}</dt>
      <dd className="text-right text-primary">{display("output_tokens")}</dd>
      <dt className="text-muted">{t("runs.cost")}</dt>
      <dd className="text-right text-primary">{display("cost_micros")}</dd>
    </>
  );
}

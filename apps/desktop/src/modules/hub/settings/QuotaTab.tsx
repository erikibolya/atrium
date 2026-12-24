import { useEffect, useEffectEvent, useState } from "react";
import { Button, Input, Select } from "@atrium/ui";
import { useHubI18n } from "../i18n";
import type { HubApi } from "../types";
import type { Edge, QuotaView, Status, WindowKey } from "./quota";

interface Props {
  api: HubApi;
  projectId: string;
  canManage: boolean;
}
const edges: Edge[] = ["before", "after"];
const windows: WindowKey[] = ["rolling", "weekly", "monthly"];

// Remount synchronously so neither the previous project nor its draft can flash on a switch.
export function QuotaTab(props: Props) {
  return <ProjectQuota key={props.projectId} {...props} />;
}

function ProjectQuota({ api, projectId, canManage }: Props) {
  const { locale, formatNumber } = useHubI18n();
  const cs = locale === "cs";
  const unknown = cs ? "neznámé" : "unknown";
  const manual = cs ? "Ručně" : "Manual";
  const pp = (v: number | null) => (v == null ? unknown : `${formatNumber(v / 100)} ${cs ? "p. b." : "pp"}`);
  const date = (ms: number | null) => (ms == null ? unknown : new Date(ms).toISOString());
  const names = {
    rolling: cs ? "5 hodin" : "5 hours",
    weekly: cs ? "Týden" : "Weekly",
    monthly: cs ? "Měsíc" : "Monthly",
  };
  const sides = { before: cs ? "Před" : "Before", after: cs ? "Po" : "After" };
  const roles = {
    orchestration: cs ? "Orchestrace" : "Orchestration",
    review: cs ? "Nezávislá revize" : "Independent review",
  };
  const statuses: Record<Status, string> = {
    available: "OpenCode Go",
    unsupported_provider: cs ? "Bez automatického odečtu" : "No automatic reading",
    unsupported_version: cs ? "Nepodporovaná verze" : "Unsupported version",
    interrupted: cs ? "Přerušeno" : "Interrupted",
    unavailable: cs ? "Zdroj nedostupný" : "Source unavailable",
    timeout: cs ? "Časový limit" : "Timeout",
  };
  const [data, setData] = useState<QuotaView>();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!data) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    function updateClock() {
      const current = Date.now();
      setNow(current);
      let next = Infinity;
      for (const w of data?.windows ?? []) {
        if (w.reset_ms != null && w.reset_ms > current) next = Math.min(next, w.reset_ms);
      }
      // Monthly resets can be beyond the signed 32-bit browser timeout limit.
      if (Number.isFinite(next)) timer = setTimeout(updateClock, Math.min(next - current, 2_147_483_647));
    }
    updateClock();
    return () => clearTimeout(timer);
  }, [data]);
  const [failed, setFailed] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const [run, setRun] = useState("");
  const [windowKey, setWindow] = useState<WindowKey>("rolling");
  const [side, setSide] = useState<Edge>("before");
  const [used, setUsed] = useState("");
  const [observed, setObserved] = useState("");
  const [reset, setReset] = useState("");
  function selectRun(id: string) {
    setRun(id);
    setUsed("");
    setObserved("");
    setReset("");
    setError("");
  }
  const applyView = useEffectEvent((result: QuotaView) => {
    // Keep an unsaved observation attached to the original run even if a refresh
    // changes the ordering. Discard its draft if that run disappeared.
    if (!result.phases.some((p) => p.run_id === run)) selectRun(result.phases[0]?.run_id ?? "");
    setData(result);
  });
  useEffect(() => {
    let active = true;
    setFailed(false);
    setData(undefined);
    api.getQuota(projectId).then(
      (result) => {
        if (active) applyView(result);
      },
      () => {
        if (active) setFailed(true);
      },
    );
    return () => {
      active = false;
    };
  }, [api, projectId, refresh]);
  const phase = data?.phases.find((p) => p.run_id === run);
  const edge = phase?.[side];
  const locked =
    !edge ||
    edge.status === "available" ||
    edge.status === "interrupted" ||
    edge.readings.some((r) => r.window === windowKey);
  async function save() {
    if (!phase || !canManage || locked || pending) return;
    const value = used.trim().replace(",", ".");
    const observedMs = Date.parse(`${observed}Z`);
    const resetMs = reset ? Date.parse(`${reset}Z`) : null;
    if (
      !/^\d{1,3}(\.\d{1,2})?$/.test(value) ||
      Number(value) > 100 ||
      !(observedMs > 0 && observedMs <= Date.now()) ||
      (resetMs !== null && !(resetMs > observedMs && resetMs - observedMs <= 32 * 86400000))
    ) {
      setError(
        cs
          ? "Zadejte 0–100 %, skutečný čas odečtu a případný pozdější reset."
          : "Enter 0–100%, a past observation and an optional later reset.",
      );
      return;
    }
    setPending(true);
    setError("");
    try {
      await api.saveQuota(projectId, {
        run_id: phase.run_id,
        edge: side,
        reading: {
          window: windowKey,
          used_bp: Math.round(Number(value) * 100),
          step_bp: 10 ** (2 - (value.split(".")[1]?.length ?? 0)),
          observed_ms: observedMs,
          reset_ms: resetMs,
        },
      });
      setUsed("");
      setObserved("");
      setReset("");
      setRefresh((v) => v + 1);
    } catch {
      setError(
        cs
          ? "Uložení selhalo. Obnovte odečty a zkontrolujte oprávnění."
          : "Could not save. Refresh readings and check permissions.",
      );
    } finally {
      setPending(false);
    }
  }
  const times = (observedMs: number, resetMs: number | null) =>
    `${cs ? "Odečet" : "Observed"} ${date(observedMs)} · Reset ${date(resetMs)}`;
  return (
    <section className="space-y-3 text-sm">
      <Button type="button" disabled={pending} onClick={() => setRefresh((v) => v + 1)}>
        {cs ? "Obnovit odečty" : "Refresh readings"}
      </Button>
      <p>
        {cs
          ? "Sdílený účet: jiné aplikace a souběh mohou ovlivnit odhad. Zaokrouhlení skrývá malé změny. Reset, překryv, zpoždění nebo chybějící údaje vylučují vzorek. Medián vyžaduje tři úplné úkoly."
          : "Shared account: other apps and concurrent work can affect estimates. Rounding hides small changes. Reset, overlap, delayed or missing data exclude samples. The median requires three complete tasks."}
      </p>
      {failed ? (
        <p role="alert">{cs ? "Odečty nejsou dostupné." : "Subscription readings unavailable."}</p>
      ) : !data ? (
        <p role="status">{cs ? "Načítání…" : "Loading…"}</p>
      ) : (
        <>
          {!data.windows.length && (
            <p>
              {cs
                ? "Využití a zbývající kvóta neznámé. Bez vzorků."
                : "Usage and remaining quota unknown. No samples."}
            </p>
          )}
          {data.windows.map((w) => (
            <article key={`${w.pool}:${w.window}`} className="rounded-sm border border-border p-3">
              <h3 className="font-medium">
                {w.pool === "go" ? "OpenCode Go" : cs ? "Sdílený účet" : "Shared account"} · {names[w.window]}
              </h3>
              <p>
                {w.used_bp == null || (w.reset_ms != null && w.reset_ms <= now)
                  ? cs
                    ? "Využití a zbývající kvóta neznámé"
                    : "Usage and remaining quota unknown"
                  : `${formatNumber(w.used_bp / 100)}% ${cs ? "využito" : "used"} · ${formatNumber((10000 - w.used_bp) / 100)}% ${cs ? "zbývá" : "remaining"}`}
              </p>
              <p>
                {w.automatic ? "OpenCode Go" : manual} · {times(w.observed_ms, w.reset_ms)}
              </p>
              <p>
                {roles.orchestration} {pp(w.orchestration_bp)} · {roles.review} {pp(w.review_bp)}
              </p>
              <p>
                {cs ? "Typický úkol" : "Typical task"} {pp(w.typical_bp)} · {w.samples}{" "}
                {cs ? "vzorků" : "samples"}
              </p>
              <p>
                {w.excluded} {cs ? "vynecháno" : "excluded"} · {w.resets} {cs ? "resetů" : "resets"}
              </p>
            </article>
          ))}
          {!phase ? (
            <p>{cs ? "Žádné zaznamenané fáze." : "No recorded phases."}</p>
          ) : (
            <>
              <label>
                {cs ? "Fáze a běh" : "Phase and run"}
                <Select
                  value={phase.run_id}
                  disabled={pending}
                  onChange={(e) => {
                    selectRun(e.target.value);
                  }}
                >
                  {data.phases.map((p) => (
                    <option key={p.run_id} value={p.run_id}>
                      {roles[p.role]} · {p.model ?? unknown} · {p.run_id}
                    </option>
                  ))}
                </Select>
              </label>
              <p>
                {cs ? "Úkol" : "Task"}: {phase.task_id}
              </p>
              {edges.map((key) => {
                const b = phase[key];
                return (
                  <div key={key}>
                    <p>
                      {sides[key]}: {b ? `${date(b.at_ms)} · ${statuses[b.status]}` : unknown}
                    </p>
                    {b?.readings.map((r) => (
                      <p key={r.window}>
                        {names[r.window]} · {formatNumber(r.used_bp / 100)}% ·{" "}
                        {b.status === "available" ? "OpenCode Go" : manual} ·{" "}
                        {times(r.observed_ms, r.reset_ms)}
                      </p>
                    ))}
                  </div>
                );
              })}
              {canManage && (
                <fieldset disabled={pending} className="grid gap-2 sm:grid-cols-2">
                  <legend className="col-span-full">
                    {cs
                      ? "Použijte odečty stejného účtu nejvýše 5 minut před/po fázi. Zachovejte počet desetinných míst. Záznam nelze přepsat."
                      : "Use the same account within 5 minutes before/after the phase. Keep displayed decimal places. Readings are permanent."}
                  </legend>
                  <label>
                    {cs ? "Hranice" : "Boundary"}
                    <Select
                      value={side}
                      onChange={(e) => {
                        setSide(e.target.value as Edge);
                        setUsed("");
                        setObserved("");
                      }}
                    >
                      {edges.map((k) => (
                        <option key={k} value={k}>
                          {sides[k]}
                        </option>
                      ))}
                    </Select>
                  </label>
                  <label>
                    {cs ? "Okno" : "Window"}
                    <Select
                      value={windowKey}
                      onChange={(e) => {
                        setWindow(e.target.value as WindowKey);
                        setUsed("");
                        setReset("");
                      }}
                    >
                      {windows.map((k) => (
                        <option key={k} value={k}>
                          {names[k]}
                        </option>
                      ))}
                    </Select>
                  </label>
                  <label>
                    {cs ? "Využito (%)" : "Used (%)"}
                    <Input inputMode="decimal" value={used} onChange={(e) => setUsed(e.target.value)} />
                  </label>
                  <label>
                    {cs ? "Odečet (UTC)" : "Observed (UTC)"}
                    <Input
                      type="datetime-local"
                      step="0.001"
                      value={observed}
                      onChange={(e) => setObserved(e.target.value)}
                    />
                  </label>
                  <label>
                    Reset (UTC)
                    <Input
                      type="datetime-local"
                      step="0.001"
                      value={reset}
                      onChange={(e) => setReset(e.target.value)}
                    />
                  </label>
                  <Button type="button" disabled={locked || pending} onClick={save}>
                    {cs ? "Uložit odečet" : "Save reading"}
                  </Button>
                  {locked && (
                    <p>
                      {cs
                        ? "Hranice chybí, je přerušená nebo už má odečet."
                        : "Boundary missing, interrupted or already recorded."}
                    </p>
                  )}
                  {error && <p role="alert">{error}</p>}
                </fieldset>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}

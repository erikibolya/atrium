import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "@atrium/ui";
import { KeyRound } from "lucide-react";
import type { AtriumApiClient } from "../../lib/api/client";
import { useI18n } from "../../lib/i18n";

const base = "/api/v1/me/worker-sign-ins";
const devicePage = "https://auth.openai.com/codex/device";
type Notice = { worker_id: string; name: string; online: boolean };
type Attempt = { state: "starting" | "verifying" | "connected" | "failed"; code?: string };
type HoldNotice = (notice: Notice) => () => void;

// Only the list is cacheable. The one-time code stays in the initiating panel.
export function useWorkerSignIns(api: AtriumApiClient, owner: string | undefined) {
  const query = useQuery({
    queryKey: ["worker-sign-ins", owner],
    enabled: Boolean(owner),
    refetchInterval: 30_000,
    refetchIntervalInBackground: true,
    refetchOnWindowFocus: false,
    retry: false,
    queryFn: async () => {
      const { data } = await api.request<{ items: Notice[] }>("GET", base);
      return Array.isArray(data?.items) ? data.items.filter(item =>
        typeof item?.name === "string" && typeof item.online === "boolean" &&
        typeof item.worker_id === "string" && /^[\da-f-]{36}$/i.test(item.worker_id)
      ) : [];
    },
  });
  // The list can clear before the initiating panel receives its final status.
  // Keep that panel mounted, without adding a stale alert back to the badge.
  const [pending, setPending] = React.useState<{ owner: string; notice: Notice }[]>([]);
  const hold = React.useCallback<HoldNotice>(notice => {
    if (!owner) return () => {};
    const row = { owner, notice };
    setPending(previous => [...previous, row]);
    return () => setPending(previous => previous.filter(item => item !== row));
  }, [owner]);
  const notices = owner ? query.data ?? [] : [];
  const retained = pending.filter(row => row.owner === owner &&
    !notices.some(item => item.worker_id === row.notice.worker_id));
  return {
    count: notices.length,
    notices: [...notices, ...retained.map(row => row.notice)],
    hold,
    refresh: query.refetch,
  };
}

interface Props {
  api: AtriumApiClient;
  notice: Notice;
  hold: HoldNotice;
  open: (url: string) => Promise<void>;
  onConnected: (worker: string) => void;
}

export function WorkerSignIn({ api, notice, hold, open, onConnected }: Props) {
  const { t } = useI18n();
  const [attempt, setAttempt] = React.useState<Attempt>();
  const [openFailed, setOpenFailed] = React.useState(false);
  const current = React.useRef<AbortController | null>(null);
  React.useLayoutEffect(() => () => current.current?.abort(), []);
  const pending = attempt?.state === "starting" || attempt?.state === "verifying";
  React.useLayoutEffect(() => pending ? hold(notice) : undefined, [hold, notice, pending]);

  const launch = () => {
    setOpenFailed(false);
    void open(devicePage).catch(() => setOpenFailed(true));
  };
  const connect = async () => {
    if (current.current) return;
    const operation = new AbortController();
    current.current = operation;
    const path = `${base}/${encodeURIComponent(notice.worker_id)}/openai`;
    setAttempt({ state: "starting" });
    setOpenFailed(false);
    let opened = false;
    const deadline = Date.now() + 600_000;
    try {
      let response = await api.request<Attempt>("POST", path, { body: {} });
      while (!operation.signal.aborted && Date.now() < deadline) {
        const { state, code } = response.data;
        if (state === "connected") {
          setAttempt({ state });
          onConnected(notice.name);
          return;
        }
        if (state === "verifying" && typeof code === "string" && /^[A-Z0-9-]{6,16}$/.test(code)) {
          setAttempt({ state, code });
          if (!opened) launch();
          opened = true;
        } else if (state !== "starting") {
          break;
        }
        await new Promise(resolve => setTimeout(resolve, 1_500));
        if (operation.signal.aborted) return;
        response = await api.request<Attempt>("GET", path);
      }
    } catch {
      // Never render diagnostics from a provider or the native browser launcher.
    } finally {
      current.current = null;
    }
    if (!operation.signal.aborted) setAttempt({ state: "failed" });
  };
  if (attempt?.state === "connected") return null;
  return (
    <section className="space-y-1.5 border-b border-warning-border bg-warning-bg px-3 py-2 text-xs">
      <div className="flex items-center gap-1.5 font-semibold">
        <KeyRound className="size-3.5 shrink-0" aria-hidden />
        <span className="truncate" title={notice.name}>{notice.name}</span>
      </div>
      <p role="status">{t(!notice.online ? "shell.signIn.offline" :
        attempt?.state === "failed" ? "shell.signIn.failed" :
        attempt?.state === "starting" ? "shell.signIn.starting" :
        attempt?.state === "verifying" ? "shell.signIn.verify" : "shell.signIn.required")}</p>
      {notice.online && attempt?.state === "verifying" ? (
        <>
          <strong className="block select-text font-mono text-base tracking-wider">{attempt.code}</strong>
          {openFailed && <p role="alert" className="select-text break-all">{devicePage}</p>}
          <Button size="xs" variant="secondary" onClick={launch}>{t("shell.signIn.open")}</Button>
        </>
      ) : (
        <Button size="xs" disabled={!notice.online || attempt?.state === "starting"} onClick={() => void connect()}>
          {t("shell.signIn.reconnect")}
        </Button>
      )}
    </section>
  );
}

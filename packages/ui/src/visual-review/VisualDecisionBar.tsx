import { useId, useRef, useState } from "react";
import { Button } from "../components/button";
import {
  Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter,
  DialogHeader, DialogTitle, DialogTrigger,
} from "../components/dialog";
import { Textarea } from "../components/input";
import { decisionLabels } from "./decisionLabels";

export interface VisualDecisionContext {
  /** Opaque identity of the verified account/session and permission scope. Never a token. */
  scopeKey: string;
  projectId: string;
  taskId: string;
}

export interface VisualStopTarget {
  /** Send this as expected_revision. STOP cancels the task, even without an active run. */
  taskRevision: number;
  taskStatus: "backlog" | "ready" | "running" | "review" | "blocked" | "done" | "cancelled";
  run: {
    id: string;
    status: "starting" | "running" | "waiting_for_approval" | "succeeded" | "failed" | "cancelled";
  } | null;
}

export interface VisualDecisionBarProps extends VisualDecisionContext {
  locale?: "en" | "cs";
  proof?: {
    /** Parent supplies only the verified, available, confirmable latest round; otherwise null. */
    roundId: string | null;
    canConfirm: boolean;
    onConfirm: (request: VisualDecisionContext & { roundId: string; note?: string }) => Promise<void>;
  };
  stop?: VisualStopTarget & {
    canStop: boolean;
    onStop: (request: VisualDecisionContext & VisualStopTarget & { reason: string }) => Promise<void>;
  };
}

/** Callbacks resolve only on verified success. The parent owns refetch and durable state. */
export function VisualDecisionBar(props: VisualDecisionBarProps) {
  const { scopeKey, projectId, taskId, proof, stop } = props;
  if (!proof && !stop) return null;
  // Replace the entire dialog lifetime, including drafts and async feedback, on any
  // change of target or authority. Locale and callback identity can change freely.
  const key = JSON.stringify([
    scopeKey, projectId, taskId, proof?.roundId, proof?.canConfirm,
    stop?.taskRevision, stop?.taskStatus, stop?.run?.id, stop?.run?.status, stop?.canStop,
  ]);
  return <DecisionSession key={key} {...props} />;
}

type Action = "confirm" | "stop";
type Result = "pending" | "failed" | "confirmed" | "stopped";

function DecisionSession({
  locale = "en", scopeKey, projectId, taskId, proof, stop,
}: VisualDecisionBarProps) {
  const t = decisionLabels[locale];
  const id = useId();
  const cancel = useRef<HTMLButtonElement>(null);
  const sending = useRef(false);
  const [action, setAction] = useState<Action | null>(null);
  const [draft, setDraft] = useState("");
  const [result, setResult] = useState<Result | null>(null);
  const context = { scopeKey, projectId, taskId };
  const valid = [scopeKey, projectId, taskId].every(value => value.trim());
  const roundId = proof?.roundId;
  const confirmBlock = !valid || !proof?.canConfirm ? t.denied : !roundId?.trim() ? t.unavailable : null;
  const stopBlock = !valid || !stop?.canStop ? t.denied
    : !Number.isSafeInteger(stop.taskRevision) || stop.taskRevision < 1 ||
      stop.taskStatus === "done" || stop.taskStatus === "cancelled" ||
      (stop.run && !stop.run.id.trim()) ? t.closed : null;

  // Rust str::trim + chars().count(); native maxlength counts UTF-16 code units.
  const text = draft.replace(/^\p{White_Space}+|(?<!\p{White_Space})\p{White_Space}+$/gu, "");
  const tooLong = text.length > 2000 || Array.from(text).length > 1000;
  const invalid = tooLong || (action === "stop" && !text);

  async function submit() {
    if (sending.current || invalid || !action) return;
    let send: () => Promise<void>;
    if (action === "confirm" && proof && roundId && !confirmBlock) {
      send = () => proof.onConfirm({ ...context, roundId, ...(text && { note: text }) });
    } else if (action === "stop" && stop && !stopBlock) {
      const { taskRevision, taskStatus, run } = stop;
      send = () => stop.onStop({ ...context, taskRevision, taskStatus, run, reason: text });
    } else return;
    sending.current = true;
    setAction(null);
    setDraft("");
    setResult("pending");
    try {
      await send();
      setResult(action === "confirm" ? "confirmed" : "stopped");
    } catch {
      setResult("failed");
    } finally {
      sending.current = false;
    }
  }

  function control(kind: Action) {
    const destructive = kind === "stop";
    const block = destructive ? stopBlock : confirmBlock;
    const help = block ?? (destructive ? null : t.acknowledgement);
    const busy = result === "pending";
    const variant = destructive ? "danger" : "primary";
    return (
      <Dialog open={action === kind} onOpenChange={open => {
        if (open && (block || busy || sending.current)) return;
        setAction(open ? kind : null);
        setDraft("");
        if (open) setResult(null);
      }}>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <DialogTrigger asChild>
            <Button variant={variant} disabled={!!block} aria-disabled={!!block || busy}
              aria-describedby={help ? `${id}-${kind}` : undefined}>
              {destructive ? "STOP" : t.confirm}
            </Button>
          </DialogTrigger>
          {help && <p id={`${id}-${kind}`} className="flex-1 basis-48 text-xs text-secondary">{help}</p>}
        </div>
        {action === kind && (
          <DialogContent lang={locale} showCloseButton={false}
            className="max-h-[90dvh] grid-cols-1 overflow-y-auto"
            data-tone={destructive ? "destructive" : "default"}
            onOpenAutoFocus={event => {
              if (destructive && cancel.current) {
                event.preventDefault();
                cancel.current.focus();
              }
            }}>
            <DialogHeader>
              <DialogTitle className={destructive ? "text-danger" : undefined}>
                {destructive ? t.stopTitle : t.confirmTitle}
              </DialogTitle>
              <DialogDescription className="[overflow-wrap:anywhere]">
                {destructive ? t.consequences : t.acknowledgement}
                <br />{t.task}: {taskId}
                {!destructive && <><br />{t.round}: {roundId}</>}
              </DialogDescription>
            </DialogHeader>
            <label className="grid gap-1 text-xs text-primary">
              {destructive ? t.reason : t.note}
              <Textarea required={destructive} value={draft} onChange={event => setDraft(event.target.value)}
                aria-invalid={invalid && !!draft} aria-describedby={tooLong ? `${id}-limit` : undefined} />
            </label>
            {tooLong && <p id={`${id}-limit`} role="alert" className="text-xs text-danger">{t.limit}</p>}
            <DialogFooter className="flex-wrap">
              <DialogClose asChild><Button ref={cancel}>{t.cancel}</Button></DialogClose>
              <Button variant={variant} disabled={invalid} onClick={submit}>{t[kind]}</Button>
            </DialogFooter>
          </DialogContent>
        )}
      </Dialog>
    );
  }

  return (
    <div lang={locale} className="flex min-w-0 flex-wrap items-center gap-2">
      {proof && control("confirm")}
      {stop && control("stop")}
      {result === "failed"
        ? <p role="alert" className="text-xs text-danger">{t.failed}</p>
        : <span role="status" className="text-xs text-secondary">{result && t[result]}</span>}
    </div>
  );
}

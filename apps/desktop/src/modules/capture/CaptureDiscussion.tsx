import * as React from "react";
import { Button, Textarea } from "@atrium/ui";
import { newUuidV7 } from "@atrium/annotations";
import type { ApprovedDraft, CaptureApi, CaptureQuestion, CaptureTurn } from "./types";
import { useCaptureI18n } from "./i18n";

interface DiscussionProps {
  project: string; projectName: string; capture: string; image: string;
  api: CaptureApi; onApprove: (value: ApprovedDraft | null) => void; onClose: () => void;
}

export function CaptureDiscussion(props: DiscussionProps) {
  return <Discussion key={JSON.stringify([props.project, props.capture])} {...props} />;
}

type Submission = { request: CaptureQuestion; input?: { text: string } };

function Discussion({ project, projectName, capture, image, api, onApprove, onClose }: DiscussionProps) {
  const { t } = useCaptureI18n();
  const [turns, setTurns] = React.useState<CaptureTurn[]>([]);
  // Each edit has its own identity, even when the user types the same text again.
  const [input, setInput] = React.useState({ text: "" });
  const { text } = input;
  const [proposal, setProposal] = React.useState<ApprovedDraft | null>(null);
  const [approved, setApproved] = React.useState(false);
  const [busy, setBusy] = React.useState(true);
  const [failed, setFailed] = React.useState(false);
  const last = turns.at(-1);
  const pending = last?.status === "running" || last?.status === "queued";
  const retry = React.useRef<Submission | undefined>(undefined);
  const sequence = React.useRef(0);
  const load = React.useCallback(async (submission?: Submission) => {
    // A retry can recover a newer server draft after the user re-approved
    // the previous one. Revoke both copies of consent before any refresh.
    setApproved(false);
    onApprove(null);
    const generation = ++sequence.current;
    setBusy(true);
    setFailed(false);
    retry.current = submission;
    try {
      const view = await api.conversation!(project, capture, submission?.request);
      if (sequence.current !== generation) return;
      if (view.capture_id !== capture || view.project_id !== project) throw Error();
      setTurns(view.turns);
      if (submission?.input) setInput(current => current === submission.input ? { text: "" } : current);
      const source = [...view.turns].reverse().find(turn => turn.documentation && turn.acceptance_criteria);
      if (source) setProposal(previous => previous?.turn_id === source.turn_id ? previous : {
        turn_id: source.turn_id, documentation: source.documentation!, acceptance_criteria: source.acceptance_criteria!,
      });
    } catch {
      if (sequence.current === generation) setFailed(true);
    } finally {
      if (sequence.current === generation) setBusy(false);
    }
  }, [api, capture, project, onApprove]);
  React.useEffect(() => {
    void load();
    return () => { sequence.current++; };
  }, [load]);
  React.useEffect(() => {
    if (!pending || busy || failed) return;
    const timer = setTimeout(() => void load(), 1500);
    return () => clearTimeout(timer);
  }, [pending, busy, failed, load]);
  function reset() { setApproved(false); onApprove(null); }
  function send(draft: boolean, previousQuestion?: string) {
    const question = previousQuestion ?? (text.trim() || t("chat.draft"));
    void load({ request: { question, draft, request_id: newUuidV7(Date.now()) },
      input: previousQuestion === undefined ? input : undefined });
  }
  const status = failed ? "unavailable" : last?.status;
  const original = proposal && turns.find(turn => turn.turn_id === proposal.turn_id);
  const edited = proposal && (proposal.documentation !== original?.documentation ||
    proposal.acceptance_criteria !== original?.acceptance_criteria);
  return <section className="space-y-2 border-t border-subtle pt-2 text-xs" aria-label={t("chat.question")}
    data-update-pending={Boolean(text || edited || approved || (busy && retry.current))}>
    <strong>{projectName}</strong>
    <img className="max-h-32 max-w-full" alt={capture} src={image} />
    <p className="text-muted">{t("chat.privacy")}</p>
    <div role="log" className="max-h-56 space-y-2 overflow-auto whitespace-pre-wrap break-words">
      {turns.map(turn => <div key={turn.turn_id}><strong>{turn.question}</strong><p>{turn.answer}</p></div>)}
    </div>
    {status && status !== "completed" && <p role="status">{t(status === "invalid_reply" ? "chat.unavailable" : `chat.${status}`)}</p>}
    {failed ? <Button size="xs" onClick={() => void load(retry.current)}>{t("chat.retry")}</Button>
      : last && !pending && last.status !== "completed" && last.status !== "cancelled" && <Button size="xs" onClick={() => send(last.draft, last.question)}>{t("chat.retry")}</Button>}
    <Textarea aria-label={t("chat.question")} placeholder={t("chat.question")} maxLength={4000} value={text} onChange={event => setInput({ text: event.target.value })} />
    <div className="flex flex-wrap gap-1">
      <Button size="xs" disabled={busy || pending || !text.trim()} onClick={() => send(false)}>{t("chat.send")}</Button>
      <Button size="xs" disabled={busy || pending} onClick={() => send(true)}>{t("chat.draft")}</Button>
      <Button size="xs" variant="secondary" onClick={onClose}>{t("chat.close")}</Button>
    </div>
    {proposal && <>
      <label>{t("chat.review")}<Textarea rows={6} maxLength={10000} value={proposal.documentation} onChange={e => { reset(); setProposal({ ...proposal, documentation: e.target.value }); }} /></label>
      <label>{t("chat.criteria")}<Textarea maxLength={4000} value={proposal.acceptance_criteria} onChange={e => { reset(); setProposal({ ...proposal, acceptance_criteria: e.target.value }); }} /></label>
      <label><input type="checkbox" checked={approved} disabled={pending || busy || !proposal.documentation.trim() || !proposal.acceptance_criteria.trim()} onChange={e => {
        setApproved(e.target.checked); onApprove(e.target.checked ? proposal : null);
      }} /> {t("chat.approve")}</label>
    </>}
  </section>;
}

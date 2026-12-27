import { useState } from "react";
import {
  Button, Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger,
} from "@atrium/ui";
import { localizedError } from "./errors";
import { useStudioI18n } from "./i18n";
import type { DesignGenerationJobView, DesignStudyDetailView } from "./types";

type Props = {
  study: DesignStudyDetailView;
  job: DesignGenerationJobView;
  canSelect: boolean;
  onSelect: (jobId: string, studyRevision: number, loopRevision: number) => Promise<void>;
};

type Selection = { job: string; title: string; studyRevision: number; loopRevision: number };

export function GenerationQueue({ study, job, canSelect, onSelect }: Props) {
  const i18n = useStudioI18n();
  const { t } = i18n;
  const [target, setTarget] = useState<Selection | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const raw = job.metadata?.availability;
  const info = raw && typeof raw === "object" ? raw : null;
  const reason = info && "generation" in info ? info.generation : null;
  const revision = info && "loop_revision" in info ? info.loop_revision : null;
  const selected = info && "selected" in info && info.selected === true;
  const eligible = canSelect && reason === "loop_paused" && !selected && job.state === "queued" &&
    job.id === study.generation_job_id && job.project_id === study.project_id && job.study_id === study.id &&
    study.state === "generating" && typeof revision === "number" && Number.isSafeInteger(revision) && revision > 0;
  const stale = !eligible || target?.job !== job.id || target.studyRevision !== study.revision ||
    target.loopRevision !== revision;
  const start = async () => {
    if (!target || stale || pending) return;
    setPending(true);
    setError(null);
    try {
      await onSelect(target.job, target.studyRevision, target.loopRevision);
      setTarget(null);
    } catch (reason) {
      setError(reason);
    } finally {
      setPending(false);
    }
  };
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-secondary">
      <p role="status" className="min-w-0 flex-1 basis-52">
        {selected && <span className="block font-medium text-primary">{t("studio.generation.selected")}</span>}
        {reason === "loop_paused" ? t("studio.generation.paused")
          : reason === "outside_schedule" ? t("studio.generation.outsideSchedule")
          : reason === "project_inactive" ? t("studio.generation.inactive")
          : reason === "task_only" ? t("studio.generation.restricted")
          : reason === "generation_only" ? t("studio.generation.otherSelection")
          : reason === "budget_wait" ? t("studio.generation.budgetWait")
          : reason === "task_budget_exhausted" ? t("studio.generation.taskBudget")
          : reason === "designer_model_unavailable" ? t("studio.generation.missingModel")
          : job.command_id ? t("studio.generation.claim") : t("studio.generation.dispatch")}
      </p>
      <Dialog open={target !== null} onOpenChange={open => {
        if (pending) return;
        setError(null);
        if (!open) setTarget(null);
        else if (eligible) setTarget({
          job: job.id, title: study.title, studyRevision: study.revision, loopRevision: revision,
        });
      }}>
        {eligible && (
          <DialogTrigger asChild>
            <Button size="sm" variant="secondary">{t("studio.generation.select")}</Button>
          </DialogTrigger>
        )}
        {target && (
          <DialogContent className="max-h-[90vh] max-w-md overflow-y-auto">
            <DialogHeader>
              <DialogTitle>{t("studio.generation.confirmTitle")}</DialogTitle>
              <DialogDescription className="[overflow-wrap:anywhere]">
                {t("studio.generation.confirmHint", { title: target.title })}
              </DialogDescription>
            </DialogHeader>
            <p className="text-sm text-secondary">{t("studio.generation.confirmScope")}</p>
            {!pending && (error || stale) ? (
              <p role="alert" className="text-sm text-danger">
                {stale ? t("common.error.conflict") : localizedError(i18n, error)}
              </p>
            ) : null}
            <DialogFooter>
              <Button variant="secondary" disabled={pending} onClick={() => setTarget(null)}>
                {t("common.cancel")}
              </Button>
              <Button disabled={pending || stale} onClick={() => void start()}>
                {t(pending ? "studio.generation.requesting" : "studio.generation.confirm")}
              </Button>
            </DialogFooter>
          </DialogContent>
        )}
      </Dialog>
    </div>
  );
}

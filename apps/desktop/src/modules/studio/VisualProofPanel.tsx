import * as React from "react";
import { ExternalLink, Image as ImageIcon, Puzzle } from "lucide-react";
import { Button } from "@atrium/ui";
import { shortId } from "./helpers";
import { useStudioI18n } from "./i18n";
import type {
  CreateDesignHandoffResponse,
  DesignStudyDetailView,
  DesignVariantDetailView,
  StudioLocale,
  StudioVisualProofComponent,
  StudioVisualProofContext,
} from "./types";

export interface VisualProofPanelProps {
  projectId: string;
  study: DesignStudyDetailView;
  selectedVariant?: DesignVariantDetailView;
  handoff: CreateDesignHandoffResponse | null;
  locale: StudioLocale;
  visualProofCompare?: StudioVisualProofComponent;
  visualProofSlot?: React.ReactNode | ((ctx: StudioVisualProofContext) => React.ReactNode);
  onOpenTask?: (taskId: string, projectId?: string) => void;
}

/**
 * Visual proof comparison slot. P5-06 owns `VisualProofCompare` in `@atrium/ui`; this module
 * never duplicates the comparison implementation. When the shell passes `visualProofCompare` it
 * mounts the shared component with the study/handoff task context; otherwise it renders an
 * honest handoff seam with the task link and the exact integration hint.
 */
export function VisualProofPanel({
  projectId,
  study,
  selectedVariant,
  handoff,
  locale,
  visualProofCompare: VisualProofCompare,
  visualProofSlot,
  onOpenTask,
}: VisualProofPanelProps) {
  const { t } = useStudioI18n();
  const handoffTaskId = handoff?.handoff.implementation_task_id ?? handoff?.implementation_task.id;
  const taskId = handoffTaskId ?? study.task_id;
  const context: StudioVisualProofContext = {
    projectId,
    studyId: study.id,
    ...(taskId ? { taskId } : {}),
    ...(selectedVariant ? { variantId: selectedVariant.id } : {}),
    ...(handoffTaskId ? { implementationTaskId: handoffTaskId } : {}),
    locale,
    ...(onOpenTask ? { onOpenTask } : {}),
  };

  return (
    <div data-proof-panel="true" className="grid gap-2">
      <h3 className="inline-flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
        <ImageIcon className="size-3.5" aria-hidden="true" />
        {t("studio.proof.heading")}
      </h3>

      {VisualProofCompare ? (
        <div
          data-proof-compare="injected"
          data-proof-task={taskId ?? ""}
          className="rounded-sm border border-subtle bg-panel"
        >
          <p className="border-b border-subtle bg-panel-raised px-2 py-1 text-[10px] font-semibold uppercase tracking-wide text-muted">
            {t("studio.proof.injected")}
          </p>
          <div className="p-2">
            <VisualProofCompare {...context} />
          </div>
        </div>
      ) : visualProofSlot !== undefined ? (
        <div
          data-proof-compare="slot"
          data-proof-task={taskId ?? ""}
          className="rounded-sm border border-subtle bg-panel p-2"
        >
          {typeof visualProofSlot === "function" ? visualProofSlot(context) : visualProofSlot}
        </div>
      ) : (
        <div
          data-proof-compare="handoff-seam"
          data-proof-task={taskId ?? ""}
          className="grid gap-2 rounded-sm border border-dashed border-default bg-panel-raised p-2.5"
        >
          <p className="inline-flex items-center gap-1.5 text-xs font-medium text-primary">
            <Puzzle className="size-3.5 text-muted" aria-hidden="true" />
            {t("studio.proof.seam")}
          </p>
          <p className="text-[11px] leading-relaxed text-secondary">{t("studio.proof.seamHint")}</p>
          <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-[10px]">
            <dt className="text-muted">{t("studio.proof.heading")}</dt>
            <dd className="text-secondary">
              {taskId ? t("studio.proof.task", { id: shortId(taskId, 12) }) : t("studio.proof.noTask")}
            </dd>
            {selectedVariant ? (
              <>
                <dt className="text-muted">{t("studio.decision.variantSection")}</dt>
                <dd className="text-secondary">
                  {t("studio.proof.variant", { name: selectedVariant.name })}
                </dd>
              </>
            ) : null}
          </dl>
          {taskId && onOpenTask ? (
            <div>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => onOpenTask(taskId, projectId)}
                data-proof-open-task="true"
                className="motion-reduce:transition-none"
              >
                <ExternalLink className="size-3" aria-hidden="true" />
                {t("studio.proof.openTask")}
              </Button>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}

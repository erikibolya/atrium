import * as React from "react";
import { ExternalLink, Image as ImageIcon, Puzzle } from "lucide-react";
import { Button } from "@atrium/ui";
import { isUuidV7 } from "@atrium/annotations";
import type { AtriumApiClient } from "../../lib/api/client";
import { TaskProof } from "../proof/TaskProof";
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

export function StudioTaskProof({ client, context }: { client: AtriumApiClient; context: StudioVisualProofContext }) {
  const { t } = useStudioI18n();
  if (!context.implementationTaskId) {
    return <p role="status" className="text-sm text-secondary">{t("studio.proof.noHandoff")}</p>;
  }
  return <TaskProof client={client} projectId={context.projectId} taskId={context.implementationTaskId} taskKind="implementation"
    minimumRevision={context.implementationTaskRevision} locale={context.locale} onOpenTask={context.onOpenTask} />;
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
  // The study's own legacy task is distinct from the task created by approval.
  const task = handoff?.implementation_task;
  const link = handoff?.handoff;
  const taskId = link?.implementation_task_id;
  if (study.project_id !== projectId || (handoff && (
    !link || !task || !isUuidV7(taskId) || taskId === study.task_id || task.id !== taskId ||
    task.kind !== "implementation" || task.project_id !== projectId || link.project_id !== projectId ||
    link.study_id !== study.id || (study.selected_variant_id && study.selected_variant_id !== link.variant_id) ||
    !Number.isSafeInteger(task.revision) || task.revision < 1
  ))) {
    return <p role="alert" className="text-sm text-warning">{t("studio.proof.invalidTask")}</p>;
  }
  const context: StudioVisualProofContext = {
    projectId,
    studyId: study.id,
    ...(taskId ? { taskId } : {}),
    ...(selectedVariant ? { variantId: selectedVariant.id } : {}),
    ...(taskId ? { implementationTaskId: taskId, implementationTaskRevision: task?.revision } : {}),
    locale,
    ...(onOpenTask ? { onOpenTask } : {}),
  };

  return (
    <div data-proof-panel="true" className="grid min-w-0 grid-cols-1 gap-2">
      <h3 className="inline-flex items-center gap-1 text-sm font-semibold text-primary">
        <ImageIcon className="size-3.5" aria-hidden="true" />
        {t("studio.proof.heading")}
      </h3>

      {VisualProofCompare ? (
        <div
          data-proof-compare="injected"
          data-proof-task={taskId ?? ""}
          className="rounded-sm border border-subtle bg-panel"
        >
          <p className="border-b border-subtle bg-panel-raised px-2 py-1 text-xs font-semibold text-secondary">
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
          className="min-w-0 rounded-sm border border-subtle bg-panel p-2"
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
          <p className="text-xs leading-relaxed text-secondary">{t("studio.proof.seamHint")}</p>
          <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-xs">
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

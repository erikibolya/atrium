import { CheckCircle2, Layers } from "lucide-react";
import { Badge, Button } from "@atrium/ui";

import { useI18n } from "../../lib/i18n";
import type { ModuleDefinition } from "../modules";

export interface RuntimePlaceholderProps {
  module: ModuleDefinition;
  onBackToHub: () => void;
}

export function RuntimePlaceholder({ module, onBackToHub }: RuntimePlaceholderProps) {
  const { t } = useI18n();
  const capabilities =
    module.id === "design"
      ? [
          t("shell.module.design.capabilities.1"),
          t("shell.module.design.capabilities.2"),
          t("shell.module.design.capabilities.3"),
        ]
      : module.id === "capture"
        ? [
            t("shell.module.capture.capabilities.1"),
            t("shell.module.capture.capabilities.2"),
            t("shell.module.capture.capabilities.3"),
          ]
        : module.id === "brief"
          ? [
              t("shell.module.brief.capabilities.1"),
              t("shell.module.brief.capabilities.2"),
              t("shell.module.brief.capabilities.3"),
            ]
          : [
              t("shell.module.ops.capabilities.1"),
              t("shell.module.ops.capabilities.2"),
              t("shell.module.ops.capabilities.3"),
            ];
  const description =
    module.id === "design"
      ? t("shell.module.design.description")
      : module.id === "capture"
        ? t("shell.module.capture.description")
        : module.id === "brief"
          ? t("shell.module.brief.description")
          : t("shell.module.ops.description");
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-6">
      <div className="w-full max-w-lg overflow-hidden rounded-lg border border-subtle bg-panel shadow-[var(--atrium-shadow-panel)]">
        <div className="flex items-start gap-3 border-b border-subtle p-4">
          <div className="flex size-10 shrink-0 items-center justify-center rounded-md border border-default bg-selected text-brand">
            <Layers className="size-5" aria-hidden="true" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-base font-semibold text-primary">{module.productName}</h1>
              <Badge variant="brand">
                {module.windowLabel
                  ? t("shell.module.window", { label: module.windowLabel })
                  : t("shell.module.web")}
              </Badge>
              <Badge variant="outline">{module.phase}</Badge>
            </div>
            <p className="mt-1 text-xs leading-relaxed text-secondary">{description}</p>
          </div>
        </div>
        <div className="p-4">
          <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            {t("shell.module.planned")}
          </h2>
          <ul className="mt-2 space-y-1.5">
            {capabilities.map((capability) => (
              <li
                key={capability}
                className="flex items-start gap-1.5 text-xs leading-snug text-secondary"
              >
                <CheckCircle2 className="mt-0.5 size-3.5 shrink-0 text-brand" aria-hidden="true" />
                <span>{capability}</span>
              </li>
            ))}
          </ul>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-sm border border-subtle bg-panel-raised px-3 py-2 text-xs text-secondary">
            <span className="inline-flex min-w-0 items-center gap-1.5">
              <Layers className="size-3.5 shrink-0 text-brand" aria-hidden="true" />
              <span className="truncate">
                {t("shell.module.shellScaffold", { id: module.id })}
              </span>
            </span>
            <Button variant="primary" size="sm" onClick={onBackToHub}>
              {t("shell.module.backToHub")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

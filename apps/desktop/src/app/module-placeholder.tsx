import { CheckCircle2, Layers } from "lucide-react";
import { Badge, Button } from "@atrium/ui";
import type { ModuleDefinition } from "./modules";

export interface ModulePlaceholderProps {
  module: ModuleDefinition;
  onBackToHub: () => void;
}

export function ModulePlaceholder({ module, onBackToHub }: ModulePlaceholderProps) {
  const Icon = module.icon;
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-6">
      <div className="w-full max-w-lg overflow-hidden rounded-lg border border-subtle bg-panel shadow-[var(--atrium-shadow-panel)]">
        <div className="flex items-start gap-3 border-b border-subtle p-4">
          <div className="flex size-10 shrink-0 items-center justify-center rounded-md border border-default bg-selected text-brand">
            <Icon className="size-5" aria-hidden="true" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-base font-semibold text-primary">{module.productName}</h1>
              <Badge variant="brand">
                {module.windowLabel ? `window: ${module.windowLabel}` : "web dashboard"}
              </Badge>
              <Badge variant="outline">{module.phase}</Badge>
            </div>
            <p className="mt-1 text-xs leading-relaxed text-secondary">{module.description}</p>
          </div>
        </div>
        <div className="p-4">
          <h2 className="text-[10px] font-semibold uppercase tracking-wide text-muted">
            Planned in this module
          </h2>
          <ul className="mt-2 space-y-1.5">
            {module.capabilities.map((capability) => (
              <li
                key={capability}
                className="flex items-start gap-1.5 text-xs leading-snug text-secondary"
              >
                <CheckCircle2
                  className="mt-0.5 size-3.5 shrink-0 text-brand"
                  aria-hidden="true"
                />
                <span>{capability}</span>
              </li>
            ))}
          </ul>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-sm border border-subtle bg-panel-raised px-3 py-2 text-xs text-secondary">
            <span className="inline-flex min-w-0 items-center gap-1.5">
              <Layers className="size-3.5 shrink-0 text-brand" aria-hidden="true" />
              <span className="truncate">
                Shell scaffold for <code className="font-mono text-[10px] text-primary">{module.id}</code>
              </span>
            </span>
            <Button variant="primary" size="sm" onClick={onBackToHub}>
              Back to Hub
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

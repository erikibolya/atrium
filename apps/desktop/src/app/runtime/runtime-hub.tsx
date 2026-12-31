import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";

import type { AtriumApiClient } from "../../lib/api/client";
import { useI18n, type Locale } from "../../lib/i18n";
import { HubModule, type HubApi, type HubModuleProps } from "../../modules/hub";
import type { WindowLabel } from "../window";
import { ModuleErrorBoundary } from "./module-error-boundary";

export interface RuntimeHubProps {
  apiClient: AtriumApiClient;
  /** P6-03 Hub module API adapter over the P6-01 proxy transport. */
  hubApi: HubApi;
  selectedProjectId: string | null;
  onSelectProject: (projectId: string) => void;
  /** @deprecated Module switching happens in-window from the activity rail. */
  onOpenWindow?: (label: WindowLabel) => void;
  /** Deep-link task reference forwarded to the Hub module. */
  initialTaskId?: string | null;
  locale?: Locale;
  onOpenModule?: HubModuleProps["onOpenModule"];
  onPreferencesSynced?: HubModuleProps["onPreferencesSynced"];
  /** Shared realtime connection slot shown inside the Hub header. */
  connectionSlot?: React.ReactNode;
}

export function RuntimeHub({
  apiClient,
  hubApi,
  selectedProjectId,
  onSelectProject,
  onOpenWindow,
  initialTaskId,
  locale = "en",
  onOpenModule,
  onPreferencesSynced,
  connectionSlot,
}: RuntimeHubProps) {
  const { t } = useI18n();
  const queryClient = useQueryClient();

  const handleOpenModule = React.useCallback<NonNullable<HubModuleProps["onOpenModule"]>>(
    (module, context) => {
      if (onOpenModule) {
        onOpenModule(module, context);
        return;
      }
      if (module === "design") onOpenWindow?.("studio");
      else if (module === "capture") onOpenWindow?.("capture");
      else if (module === "brief") onOpenWindow?.("brief");
      else if (module === "hub") onOpenWindow?.("hub");
    },
    [onOpenModule, onOpenWindow],
  );

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
      <ModuleErrorBoundary
        key={`hub:${selectedProjectId ?? "none"}:${initialTaskId ?? ""}`}
        title="Atrium Hub"
        titleLabel={t("shell.module.error.title")}
        body={t("shell.module.error.body")}
        retryLabel={t("shell.module.error.retry")}
      >
        <HubModule
          key={`hub-module:${locale}:${selectedProjectId ?? "none"}:${initialTaskId ?? ""}`}
          api={hubApi}
          proofClient={apiClient}
          locale={locale}
          queryClient={queryClient}
          selectedProjectId={selectedProjectId}
          onSelectProject={onSelectProject}
          initialProjectId={selectedProjectId ?? undefined}
          initialTaskId={initialTaskId ?? undefined}
          onOpenModule={handleOpenModule}
          onPreferencesSynced={onPreferencesSynced}
          connectionSlot={connectionSlot}
          className="min-h-0 flex-1"
        />
      </ModuleErrorBoundary>
    </div>
  );
}

import { Button } from "@atrium/ui";
import { RefreshCw } from "lucide-react";
import { useHubI18n } from "./i18n";
import type { useHubProjects } from "./useHubProjects";

export function ArchiveWarning({ query }: { query: ReturnType<typeof useHubProjects> }) {
  const { t } = useHubI18n();
  if (!query.archiveError) return null;
  return (
    <div role="alert" className="flex shrink-0 flex-wrap items-center gap-2 border-b border-warning-border bg-warning-bg px-3 py-1.5 text-sm text-warning">
      {t("hub.projects.archiveError")}
      <Button size="sm" disabled={query.isFetchingArchive} onClick={() => void query.retryArchive()}>
        <RefreshCw className="size-3.5" aria-hidden="true" />
        {t("common.retry")}
      </Button>
    </div>
  );
}

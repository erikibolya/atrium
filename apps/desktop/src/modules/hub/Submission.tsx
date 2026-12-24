import { Badge } from "@atrium/ui";
import { Clock, User } from "lucide-react";
import { useHubI18n } from "./i18n";
import type { SubmissionInfo, TaskStatus } from "./types";

export function Submission({task, account}: {
  task: SubmissionInfo & {status: TaskStatus};
  account?: string;
}) {
  const {t} = useHubI18n();
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-1.5 text-xs text-secondary">
      {task.status === "backlog" && task.pending_approver_id ? (
        <Badge variant="warning" className="gap-1">
          <Clock className="size-3" aria-hidden="true" />
          {t(task.pending_approver_id === account ? "board.approvalMine" : "board.approvalPending")}
        </Badge>
      ) : null}
      <User className="size-3 shrink-0" aria-hidden="true" />
      <span className="break-all">{t("board.author", {name: task.created_by_name || t("board.systemAuthor")})}</span>
    </span>
  );
}

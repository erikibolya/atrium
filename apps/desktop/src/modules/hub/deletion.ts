import { requireResponseMatch } from "./errors";
import type {
  DeleteProjectResponse, DeleteTaskResponse, PermanentDeleteProjectResponse, PermanentDeleteTaskResponse,
} from "./types";

export function checkProjectDeletion(receipt: DeleteProjectResponse, project: string) {
  requireResponseMatch(receipt?.deleted === true && receipt.project_id === project);
  return receipt;
}

export function checkTaskDeletion(receipt: DeleteTaskResponse, task: string) {
  requireResponseMatch(receipt?.deleted === true && receipt.task_id === task);
  return receipt;
}

/** Forget the local record only when the server and its cleanup job agree
 * on the exact deletion that the user confirmed. */
export function checkPermanentDeletion(
  receipt: PermanentDeleteProjectResponse | PermanentDeleteTaskResponse,
  target: { project: string; task: string } | { project: string; replacement?: string },
) {
  const task = "task" in target;
  const job = receipt?.cleanup_job;
  requireResponseMatch(receipt?.deleted === true && receipt.project_id === target.project &&
    Boolean(receipt.receipt_id) && job?.receipt_id === receipt.receipt_id &&
    job.project_id === target.project && job.target_type === receipt.target_type &&
    job.target_id === (task ? target.task : target.project) &&
    (task
      ? receipt.target_type === "task" && receipt.task_id === target.task
      : receipt.target_type === "project" && receipt.replacement_project_id === target.replacement));
}

import * as React from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  Textarea,
} from "@atrium/ui";
import { toAtriumApiError } from "../../lib/api/errors";
import { useI18n } from "../../lib/i18n";
import type { HubApi, ProjectView } from "../../modules/hub";

export interface CreateProjectDialogProps {
  api: HubApi;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreated: (project: ProjectView) => void;
}

/**
 * Title-bar "New project..." flow. Mirrors the Hub create-project fields and payload while
 * keeping project creation available from every module's shared project switcher.
 */
export function CreateProjectDialog({
  api,
  open,
  onOpenChange,
  onCreated,
}: CreateProjectDialogProps) {
  const { t } = useI18n();
  const [name, setName] = React.useState("");
  const [slug, setSlug] = React.useState("");
  const [description, setDescription] = React.useState("");
  const [repositoryUrl, setRepositoryUrl] = React.useState("");
  const [defaultBranch, setDefaultBranch] = React.useState("dev");
  const [verifyCommand, setVerifyCommand] = React.useState("");
  const [reviewPolicy, setReviewPolicy] = React.useState<"human_approval" | "full_autonomy">(
    "human_approval",
  );
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);

  React.useEffect(() => {
    if (!open) return;
    setName("");
    setSlug("");
    setDescription("");
    setRepositoryUrl("");
    setDefaultBranch("dev");
    setVerifyCommand("");
    setReviewPolicy("human_approval");
    setPending(false);
    setError(null);
  }, [open]);

  const handleCreate = () => {
    if (!name.trim() || pending) return;
    setPending(true);
    setError(null);
    api
      .createProject({
        name: name.trim(),
        ...(slug.trim() ? { slug: slug.trim() } : {}),
        ...(description.trim() ? { description: description.trim() } : {}),
        ...(defaultBranch.trim() ? { default_branch: defaultBranch.trim() } : {}),
        ...(repositoryUrl.trim() ? { repository_url: repositoryUrl.trim() } : {}),
        ...(verifyCommand.trim() ? { verify_command: verifyCommand.trim() } : {}),
        review_policy: reviewPolicy,
      })
      .then((created) => {
        onCreated(created);
        onOpenChange(false);
      })
      .catch((caught: unknown) => setError(caught))
      .finally(() => setPending(false));
  };

  const errorMessage = error ? toAtriumApiError(error).message : "";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t("shell.project.createTitle")}</DialogTitle>
        </DialogHeader>
        <div className="grid gap-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="shell-new-project-name">
            {t("shell.project.name")}
            <Input
              id="shell-new-project-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              required
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="shell-new-project-slug">
            {t("shell.project.slug")}
            <Input
              id="shell-new-project-slug"
              value={slug}
              onChange={(event) => setSlug(event.target.value)}
            />
          </label>
          <label
            className="grid gap-1 text-xs text-secondary"
            htmlFor="shell-new-project-description"
          >
            {t("shell.project.description")}
            <Textarea
              id="shell-new-project-description"
              value={description}
              onChange={(event) => setDescription(event.target.value)}
            />
          </label>
          <label
            className="grid gap-1 text-xs text-secondary"
            htmlFor="shell-new-project-repository-url"
          >
            {t("shell.project.repositoryUrl")}
            <Input
              id="shell-new-project-repository-url"
              value={repositoryUrl}
              onChange={(event) => setRepositoryUrl(event.target.value)}
            />
          </label>
          <div className="grid gap-2 sm:grid-cols-2">
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="shell-new-project-default-branch"
            >
              {t("shell.project.defaultBranch")}
              <Input
                id="shell-new-project-default-branch"
                value={defaultBranch}
                onChange={(event) => setDefaultBranch(event.target.value)}
              />
            </label>
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="shell-new-project-review-policy"
            >
              {t("shell.project.reviewPolicy")}
              <Select
                id="shell-new-project-review-policy"
                value={reviewPolicy}
                onChange={(event) =>
                  setReviewPolicy(
                    event.target.value === "full_autonomy" ? "full_autonomy" : "human_approval",
                  )
                }
              >
                <option value="human_approval">
                  {t("shell.project.reviewPolicy.humanApproval")}
                </option>
                <option value="full_autonomy">
                  {t("shell.project.reviewPolicy.fullAutonomy")}
                </option>
              </Select>
            </label>
          </div>
          <label
            className="grid gap-1 text-xs text-secondary"
            htmlFor="shell-new-project-verify-command"
          >
            {t("shell.project.verifyCommand")}
            <Input
              id="shell-new-project-verify-command"
              value={verifyCommand}
              onChange={(event) => setVerifyCommand(event.target.value)}
            />
          </label>
          {error ? (
            <p role="alert" className="text-xs text-danger">
              {t("shell.project.createError")}
              {errorMessage ? ` ${errorMessage}` : ""}
            </p>
          ) : null}
        </div>
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => onOpenChange(false)}
            disabled={pending}
          >
            {t("shell.project.cancel")}
          </Button>
          <Button
            variant="primary"
            onClick={handleCreate}
            disabled={pending || !name.trim()}
          >
            {pending ? t("shell.project.creating") : t("shell.project.create")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

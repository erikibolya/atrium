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
import { localizedError } from "../modules/hub/errors";
import { useHubI18n } from "../modules/hub/i18n";
import type { HubApi, ProjectView } from "../modules/hub/types";

export interface ProjectCreateDialogProps {
  api: HubApi;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreated: (project: ProjectView) => void;
}

/**
 * Shared "New project" dialog used by the Hub project roster and the shell's global project
 * switcher. Keeps the Hub field ids, labels and create-project payload in one place.
 */
export function ProjectCreateDialog({
  api,
  open,
  onOpenChange,
  onCreated,
}: ProjectCreateDialogProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [name, setName] = React.useState("");
  const [slug, setSlug] = React.useState("");
  const [description, setDescription] = React.useState("");
  const [repositoryUrl, setRepositoryUrl] = React.useState("");
  const [defaultBranch, setDefaultBranch] = React.useState("dev");
  const [verifyCommand, setVerifyCommand] = React.useState("");
  const [reviewPolicy, setReviewPolicy] = React.useState<"human_approval" | "full_autonomy">(
    "human_approval",
  );
  const [creating, setCreating] = React.useState(false);
  const [createError, setCreateError] = React.useState<unknown>(null);

  React.useEffect(() => {
    if (!open) return;
    setName("");
    setSlug("");
    setDescription("");
    setRepositoryUrl("");
    setDefaultBranch("dev");
    setVerifyCommand("");
    setReviewPolicy("human_approval");
    setCreating(false);
    setCreateError(null);
  }, [open]);

  const handleCreate = () => {
    if (!name.trim() || creating) return;
    setCreating(true);
    setCreateError(null);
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
        onOpenChange(false);
        onCreated(created);
      })
      .catch((caught: unknown) => setCreateError(caught))
      .finally(() => setCreating(false));
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t("hub.projects.createTitle")}</DialogTitle>
        </DialogHeader>
        <div className="grid gap-2">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-name">
            {t("hub.projects.name")}
            <Input
              id="hub-new-project-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              required
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-slug">
            {t("hub.projects.slug")}
            <Input
              id="hub-new-project-slug"
              value={slug}
              onChange={(event) => setSlug(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-description">
            {t("hub.projects.description")}
            <Textarea
              id="hub-new-project-description"
              value={description}
              onChange={(event) => setDescription(event.target.value)}
            />
          </label>
          <label
            className="grid gap-1 text-xs text-secondary"
            htmlFor="hub-new-project-repository-url"
          >
            {t("hub.projects.repositoryUrl")}
            <Input
              id="hub-new-project-repository-url"
              value={repositoryUrl}
              onChange={(event) => setRepositoryUrl(event.target.value)}
            />
          </label>
          <div className="grid gap-2 sm:grid-cols-2">
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="hub-new-project-default-branch"
            >
              {t("hub.projects.defaultBranch")}
              <Input
                id="hub-new-project-default-branch"
                value={defaultBranch}
                onChange={(event) => setDefaultBranch(event.target.value)}
              />
            </label>
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="hub-new-project-review-policy"
            >
              {t("hub.projects.reviewPolicy")}
              <Select
                id="hub-new-project-review-policy"
                value={reviewPolicy}
                onChange={(event) =>
                  setReviewPolicy(
                    event.target.value === "full_autonomy" ? "full_autonomy" : "human_approval",
                  )
                }
              >
                <option value="human_approval">
                  {t("hub.projects.reviewPolicy.human_approval")}
                </option>
                <option value="full_autonomy">
                  {t("hub.projects.reviewPolicy.full_autonomy")}
                </option>
              </Select>
            </label>
          </div>
          <label
            className="grid gap-1 text-xs text-secondary"
            htmlFor="hub-new-project-verify-command"
          >
            {t("hub.projects.verifyCommand")}
            <Input
              id="hub-new-project-verify-command"
              value={verifyCommand}
              onChange={(event) => setVerifyCommand(event.target.value)}
            />
          </label>
          {createError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, createError)}
            </p>
          ) : null}
        </div>
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => onOpenChange(false)}
            disabled={creating}
          >
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            onClick={handleCreate}
            disabled={creating || !name.trim()}
          >
            {creating ? t("common.working") : t("hub.projects.create")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

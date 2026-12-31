import type { BadgeVariant } from "@atrium/ui";
import type { StudioI18n } from "./catalog";
import type { StudioPermissions } from "./permissions";
import type {
  DesignGenerationJobState,
  DesignRenderJobState,
  DesignRoundState,
  DesignStudyDetailView,
  DesignStudyState,
  DesignVariantState,
  RendererAdapter,
  Viewport,
} from "./types";

export function canGenerateFromBrief(study: DesignStudyDetailView, permissions: StudioPermissions): boolean {
  return permissions.canWriteDesign &&
    (study.state === "draft" || study.state === "brief_approved") &&
    Boolean(study.brief?.trim()) &&
    study.generation_state !== "queued" && study.generation_state !== "running";
}

export function decideDeniedMessage(
  i18n: StudioI18n,
  reason: StudioPermissions["decideDeniedReason"],
): string {
  switch (reason) {
    case "missing_scope":
      return i18n.t("studio.decision.noDecideScope");
    case "read_only":
      return i18n.t("studio.decision.readOnlyToken");
    case "role":
      return i18n.t("studio.decision.roleDenied");
    case "archived":
      return i18n.t("studio.decision.archived");
    case "agent_token":
    case "unauthenticated":
    default:
      return i18n.t("studio.decision.humanOnly");
  }
}

export function writeDeniedMessage(
  i18n: StudioI18n,
  reason: StudioPermissions["writeDeniedReason"],
): string {
  switch (reason) {
    case "missing_scope":
      return i18n.t("common.error.scope");
    case "read_only":
      return i18n.t("studio.decision.readOnlyToken");
    case "role":
      return i18n.t("studio.decision.roleDenied");
    case "archived":
      return i18n.t("studio.decision.archived");
    case "agent_token":
    case "unauthenticated":
    default:
      return i18n.t("studio.decision.humanOnly");
  }
}

export function studyStateBadge(state: DesignStudyState): BadgeVariant {
  switch (state) {
    case "approved":
      return "success";
    case "rejected":
      return "danger";
    case "generating":
    case "rendering":
      return "info";
    case "generation_failed":
      return "danger";
    case "variants_ready":
    case "brief_approved":
    case "revision_requested":
      return "brand";
    case "archived":
      return "outline";
    default:
      return "neutral";
  }
}

export function roundStateBadge(state: DesignRoundState): BadgeVariant {
  switch (state) {
    case "ready":
      return "success";
    case "failed":
      return "danger";
    case "rendering":
    case "render_requested":
      return "info";
    case "brief_ready":
      return "brand";
    case "superseded":
      return "outline";
    default:
      return "neutral";
  }
}

export function variantStateBadge(state: DesignVariantState): BadgeVariant {
  switch (state) {
    case "approved":
      return "success";
    case "rejected":
      return "danger";
    case "ready":
      return "info";
    case "superseded":
      return "outline";
    default:
      return "neutral";
  }
}

export function jobStateBadge(state: DesignRenderJobState): BadgeVariant {
  switch (state) {
    case "succeeded":
      return "success";
    case "failed":
      return "danger";
    case "queued":
      return "warning";
    case "running":
      return "info";
    default:
      return "neutral";
  }
}

export function generationStateBadge(state: DesignGenerationJobState): BadgeVariant {
  switch (state) {
    case "succeeded":
      return "success";
    case "failed":
      return "danger";
    case "queued":
      return "warning";
    case "running":
      return "brand";
    default:
      return "neutral";
  }
}

export function metadataString(
  metadata: Record<string, unknown> | null | undefined,
  key: string,
): string | undefined {
  const value = metadata?.[key];
  return typeof value === "string" && value.trim() ? value : undefined;
}

export function shortId(id: string | null | undefined, length = 8): string {
  if (!id) return "—";
  return id.length > length ? `${id.slice(0, length)}…` : id;
}

export function adapterLabel(adapter: RendererAdapter | string | null | undefined): string {
  if (!adapter) return "—";
  return adapter;
}

export function viewportSummary(viewport: Pick<Viewport, "width" | "height"> | null | undefined): string {
  if (!viewport) return "—";
  return `${viewport.width}×${viewport.height}`;
}

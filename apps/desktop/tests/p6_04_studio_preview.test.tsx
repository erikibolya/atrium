import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { BUILT_IN_THEMES } from "@atrium/tokens";
import {
  PREVIEW_CSP,
  PREVIEW_REFERRER_POLICY,
  PREVIEW_SANDBOX,
  PreviewFrame,
  StudioApiError,
  StudioI18nProvider,
  StudioModule,
} from "../src/modules/studio";
import type { StudioPreviewDescriptor } from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  createFakeStudioApi,
  makeStudioSession,
  makeVariant,
} from "./p6_04_fakes";

const here = path.dirname(fileURLToPath(import.meta.url));
const studioSrc = path.resolve(here, "..", "src", "modules", "studio");

function collectSourceFiles(dir: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) files.push(...collectSourceFiles(full));
    else if (/\.(ts|tsx|css)$/.test(entry)) files.push(full);
  }
  return files;
}

describe("PreviewFrame sandboxed preview", () => {
  it("renders only a maximally restricted sandboxed iframe for safe preview URLs", () => {
    const { unmount } = render(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          src="/api/v1/projects/p/design/studies/s/variants/v/preview"
          variantName="Desktop 1440"
          variantState="ready"
        />
      </StudioI18nProvider>,
    );
    const iframe = document.querySelector("iframe") as HTMLIFrameElement;
    expect(iframe).not.toBeNull();
    expect(iframe.getAttribute("sandbox")).toBe("");
    expect(iframe.getAttribute("sandbox")).not.toContain("allow-scripts");
    expect(iframe.getAttribute("sandbox")).not.toContain("allow-same-origin");
    expect(iframe.getAttribute("referrerpolicy")).toBe("no-referrer");
    expect(iframe.getAttribute("src")).toBe(
      "/api/v1/projects/p/design/studies/s/variants/v/preview",
    );
    expect(iframe.getAttribute("title")).toBe("Preview of Desktop 1440");
    expect(iframe.getAttribute("csp")).toBe(PREVIEW_CSP);
    expect(iframe.getAttribute("csp")).toContain("script-src 'none'");
    expect(iframe.getAttribute("csp")).toContain("connect-src 'none'");
    expect(iframe.hasAttribute("srcdoc")).toBe(false);
    expect(iframe.getAttribute("data-preview-csp")).toBe(PREVIEW_CSP);
    expect(PREVIEW_SANDBOX).toBe("");
    expect(PREVIEW_REFERRER_POLICY).toBe("no-referrer");
    expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
      "data-preview-state",
      "loading",
    );
    fireEvent.load(iframe);
    expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
      "data-preview-state",
      "loaded",
    );
    unmount();
  });

  it("refuses unsafe preview URLs and never renders stored HTML or an iframe", () => {
    for (const unsafe of [
      "javascript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "blob:https://atrium.test/1",
      "//evil.example/preview",
      "https://user:pass@evil.example/preview",
    ]) {
      const { unmount } = render(
        <StudioI18nProvider locale="en">
          <PreviewFrame
            src={unsafe}
            variantName="Desktop 1440"
            variantState="ready"
            canRebuild
            onRequestRebuild={vi.fn()}
          />
        </StudioI18nProvider>,
      );
      expect(document.querySelector("iframe")).toBeNull();
      expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
        "data-preview-state",
        "missing",
      );
      expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
        "data-preview-reason",
        "invalid_url",
      );
      expect(document.body.textContent).toContain("Preview URL was rejected for safety.");
      expect(document.querySelector("script")).toBeNull();
      unmount();
    }
  });

  it("handles missing artifacts with rebuild action, pending variants and iframe errors", async () => {
    const user = userEvent.setup();
    const rebuild = vi.fn(async () => undefined);
    const { rerender, unmount } = render(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          src="/api/v1/preview"
          variantName="Desktop 1440"
          variantState="ready"
          hasPreviewArtifact={false}
          canRebuild
          onRequestRebuild={rebuild}
        />
      </StudioI18nProvider>,
    );
    expect(document.querySelector("iframe")).toBeNull();
    expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
      "data-preview-state",
      "missing",
    );
    expect(screen.getByText("Preview artifact missing or unavailable")).toBeInTheDocument();
    const rebuildButton = screen.getByRole("button", { name: "Request rebuild" });
    await user.click(rebuildButton);
    expect(rebuild).toHaveBeenCalledTimes(1);

    rerender(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          src="/api/v1/preview"
          variantName="Desktop 1440"
          variantState="ready"
          hasPreviewArtifact={false}
          canRebuild={false}
        />
      </StudioI18nProvider>,
    );
    expect(document.body.textContent).toContain(
      "A project manager role with design write access is required to request a rebuild.",
    );

    rerender(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          src={null}
          variantName="Desktop 1440"
          variantState="pending"
        />
      </StudioI18nProvider>,
    );
    expect(document.querySelector("iframe")).toBeNull();
    expect(screen.getByText("Variant is still rendering")).toBeInTheDocument();

    rerender(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          src="/api/v1/preview"
          variantName="Desktop 1440"
          variantState="ready"
          canRebuild
          onRequestRebuild={rebuild}
        />
      </StudioI18nProvider>,
    );
    const iframe = document.querySelector("iframe") as HTMLIFrameElement;
    fireEvent.error(iframe);
    expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
      "data-preview-state",
      "error",
    );
    expect(screen.getByText("Preview could not be loaded.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Retry preview" }));
    expect(document.querySelector("iframe")).not.toBeNull();
    expect(document.querySelector("[data-preview-state]")).toHaveAttribute(
      "data-preview-state",
      "loading",
    );

    fireEvent.error(document.querySelector("iframe") as HTMLIFrameElement);
    expect(screen.getByRole("button", { name: "Request rebuild" })).toBeInTheDocument();
    unmount();
  });

  it("renders authenticated screenshot URLs as an image without an iframe", () => {
    const { unmount } = render(
      <StudioI18nProvider locale="en">
        <PreviewFrame
          mode="screenshot"
          src="/api/v1/projects/p/design/studies/s/variants/v/screenshot"
          variantName="Desktop 1440"
          variantState="ready"
          hasScreenshotArtifact
        />
      </StudioI18nProvider>,
    );
    expect(document.querySelector("iframe")).toBeNull();
    const img = screen.getByRole("img", { name: "Screenshot of Desktop 1440" });
    expect(img).toHaveAttribute(
      "src",
      "/api/v1/projects/p/design/studies/s/variants/v/screenshot",
    );
    unmount();
  });
});

describe("Studio preview host integration (P4-07 seam)", () => {
  it("uses only the API preview/screenshot URLs and surfaces missing-artifact rebuild", async () => {
    const user = userEvent.setup();
    const managerSession = makeStudioSession();
    managerSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ];
    const api = createFakeStudioApi({
      session: managerSession,
      variants: [
        makeVariant({
          preview_artifact_id: null,
          screenshot_artifact_id: null,
        }),
      ],
    });
    render(
      <StudioModule
        api={api}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={{
          session: api.state.session,
          projects: api.state.projects,
        }}
      />,
    );
    const loaded = await screen.findByRole("status");
    expect(loaded).toBeInTheDocument();
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(document.querySelector("iframe")).toBeNull();
    const missing = document.querySelector('[data-preview-state="missing"]');
    expect(missing).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "Request rebuild" }));
    await waitFor(() => expect(api.rebuildCalls).toHaveLength(1));
    expect(api.rebuildCalls[0]).toEqual({
      projectId: STUDIO_PROJECT_ID,
      studyId: STUDIO_STUDY_ID,
      variantId: STUDIO_VARIANT_A_ID,
    });
    expect(await screen.findByText("Rebuild requested.")).toBeInTheDocument();

    api.failNext.requestRebuild = new StudioApiError(503, {
      code: "preview_unavailable",
      message: "Preview service unavailable.",
      retryable: true,
    });
    await user.click(screen.getByRole("button", { name: "Request rebuild" }));
    expect(
      await screen.findByText(/Rebuild request failed\./, { exact: false }),
    ).toBeInTheDocument();
  });

  it("probes P4-07 preview descriptors for expired/corrupt artifacts and shows rebuild/recovery state", async () => {
    const user = userEvent.setup();
    const managerSession = makeStudioSession();
    managerSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ];
    const api = createFakeStudioApi({ session: managerSession });
    let probes = 0;
    api.getPreviewDescriptor = vi.fn(async (): Promise<StudioPreviewDescriptor | null> => {
      probes += 1;
      return probes === 1
        ? { state: "expired", artifacts: [{ role: "screenshot", state: "expired" }] }
        : { state: "expired", latest_rebuild: { id: "rebuild-1", state: "queued" } };
    });
    render(
      <StudioModule
        api={api}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={{ session: managerSession, projects: api.state.projects }}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await waitFor(() =>
      expect(document.querySelector('[data-preview-artifact-state="expired"]')).not.toBeNull(),
    );
    expect(document.querySelector("iframe")).toBeNull();
    expect(document.body.textContent).toContain("Artifact state: expired");
    const rebuild = screen.getByRole("button", { name: "Request rebuild" });
    await user.click(rebuild);
    await waitFor(() => expect(api.rebuildCalls).toHaveLength(1));
    await waitFor(() => expect(probes).toBeGreaterThanOrEqual(2));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Requesting rebuild…" })).toBeDisabled(),
    );
  });

  it("shows disabled live preview by default and lets a manager start and stop it", async () => {
    const user = userEvent.setup();
    const managerSession = makeStudioSession();
    managerSession.available_projects = [
      {
        id: STUDIO_PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ];
    const disabledApi = createFakeStudioApi({ session: managerSession });
    const { unmount } = render(
      <StudioModule
        api={disabledApi}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={{ session: managerSession, projects: disabledApi.state.projects }}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    const disabledPanel = document.querySelector('[data-live-preview="true"]') as HTMLElement;
    expect(disabledPanel).not.toBeNull();
    await waitFor(() =>
      expect(disabledPanel.querySelector('[data-live-preview-state="disabled"]')).not.toBeNull(),
    );
    expect(disabledPanel.textContent).toContain(
      "Live preview is disabled for this deployment. Static snapshots remain available.",
    );
    expect(disabledPanel.querySelector("[data-live-preview-start]")).toBeNull();
    expect(disabledPanel.querySelector("[data-live-preview-stop]")).toBeNull();
    unmount();

    const enabledApi = createFakeStudioApi({
      session: managerSession,
      livePreview: { enabled: true },
    });
    render(
      <StudioModule
        api={enabledApi}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={{ session: managerSession, projects: enabledApi.state.projects }}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    const panel = document.querySelector('[data-live-preview="true"]') as HTMLElement;
    await waitFor(() => expect(panel.textContent).toContain("No live session"));
    const start = panel.querySelector("[data-live-preview-start]") as HTMLButtonElement;
    expect(start).not.toBeNull();
    expect(start.disabled).toBe(false);
    await user.click(start);
    await waitFor(() =>
      expect(panel.querySelector('[data-live-preview-state="ready"]')).not.toBeNull(),
    );
    expect(panel.textContent).toContain("Expires");
    expect(panel.querySelector("[data-live-preview-start]")).toBeNull();
    expect(panel.querySelector("[data-live-preview-stop]")).not.toBeNull();
    const liveFrame = document.querySelector(
      "[data-live-preview-iframe]",
    ) as HTMLIFrameElement | null;
    expect(liveFrame).not.toBeNull();
    expect(liveFrame!.getAttribute("src")).toBe(
      "https://preview.example.test/api/v1/preview/live/lp-1/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    );
    expect(liveFrame!.getAttribute("sandbox")).toBe("allow-scripts allow-same-origin");
    expect(liveFrame!.getAttribute("referrerpolicy")).toBe("no-referrer");
    expect(liveFrame!.getAttribute("title")).toBe("Live preview of Desktop 1440");
    expect(
      enabledApi.calls.some(
        (call) =>
          call.method === "startLivePreview" &&
          call.args[0] === STUDIO_PROJECT_ID &&
          call.args[1] === STUDIO_STUDY_ID &&
          call.args[2] === STUDIO_VARIANT_A_ID,
      ),
    ).toBe(true);

    const stop = panel.querySelector("[data-live-preview-stop]") as HTMLButtonElement;
    await user.click(stop);
    await waitFor(() =>
      expect(panel.querySelector('[data-live-preview-state="stopped"]')).not.toBeNull(),
    );
    expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
    expect(
      enabledApi.calls.some(
        (call) =>
          call.method === "stopLivePreview" &&
          call.args[0] === STUDIO_PROJECT_ID &&
          call.args[1] === STUDIO_STUDY_ID,
      ),
    ).toBe(true);
  });

  it("renders the P4-07 preview iframe in the study workspace with strict sandbox attributes", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    render(
      <StudioModule
        api={api}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={{
          session: api.state.session,
          projects: api.state.projects,
        }}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    const iframe = document.querySelector("iframe") as HTMLIFrameElement;
    expect(iframe).not.toBeNull();
    expect(iframe.getAttribute("src")).toBe(
      api.variantPreviewUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_A_ID,
      }),
    );
    expect(iframe.getAttribute("sandbox")).toBe("");
    expect(iframe.getAttribute("referrerpolicy")).toBe("no-referrer");
    expect(iframe.hasAttribute("srcdoc")).toBe(false);

    // Screenshot mode uses the screenshot preview endpoint instead of the iframe.
    await user.click(screen.getByRole("button", { name: "Screenshot" }));
    expect(document.querySelector("iframe")).toBeNull();
    const img = screen.getByRole("img", { name: "Screenshot of Desktop 1440" });
    expect(img).toHaveAttribute(
      "src",
      api.variantScreenshotUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_A_ID,
      }),
    );
  });

  it("never uses unsafe DOM HTML injection APIs in the Studio module sources", () => {
    const files = collectSourceFiles(studioSrc);
    expect(files.length).toBeGreaterThan(10);
    for (const file of files) {
      const source = readFileSync(file, "utf8");
      expect(source, path.basename(file)).not.toMatch(/dangerouslySetInnerHTML/);
      expect(source, path.basename(file)).not.toMatch(/\bsrcDoc\b/);
      expect(source, path.basename(file)).not.toMatch(/\.innerHTML\s*=/);
      expect(source, path.basename(file)).not.toMatch(/document\.write\(/);
      expect(source, path.basename(file)).not.toMatch(/eval\(/);
    }
  });
});

describe("Studio theme token snapshots across built-in themes", () => {
  it.each(BUILT_IN_THEMES.map((theme) => [theme.id, theme.name] as const))(
    "applies %s (%s) semantic --atrium-* tokens and semantic classes",
    async (themeId) => {
      const api = createFakeStudioApi();
      const { unmount } = render(
        <StudioModule
          api={api}
          theme={{ preference: themeId }}
          runtime={{
            session: api.state.session,
            projects: api.state.projects,
          }}
        />,
      );
      const root = document.querySelector('[data-studio-module="studio"]') as HTMLElement;
      expect(root).not.toBeNull();
      expect(root).toHaveClass("bg-window", "text-primary");
      expect(document.documentElement.dataset.atriumTheme).toBe(themeId);
      expect(document.documentElement.style.getPropertyValue("--atrium-bg-window")).not.toBe("");
      expect(document.documentElement.style.getPropertyValue("--atrium-brand")).not.toBe("");
      expect(document.querySelector('[data-slot="studio-brand-mark"]')).toHaveClass(
        "bg-brand",
        "text-on-brand",
      );
      const header = root.querySelector("header");
      expect(header).toHaveClass("bg-toolbar");
      await screen.findByRole("button", { name: /Open study Checkout redesign/ });
      unmount();
    },
  );
});

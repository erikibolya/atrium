import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createStudioBridgeTransport } from "../src/app/runtime/module-clients";
import { AtriumApiClient } from "../src/lib/api/client";
import { createStudioApi } from "../src/modules/studio/api";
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
import type { StudioPreviewDescriptor, StudioRealtimeEvent } from "../src/modules/studio";
import {
  STUDIO_PROJECT_ID,
  STUDIO_STUDY_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeJob,
  makeStudioSession,
  makeStudy,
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
  it("recovers a lost rebuild reply once, then allows a separate explicit attempt", async () => {
    const user = userEvent.setup();
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, variants: [makeVariant({ preview_artifact_id: null })] });
    const keys: (string | undefined)[] = [];
    const attempts = new Set<string>();
    api.requestRebuild = async (_project, _study, variant, revision, key) => {
      expect([variant, revision]).toEqual([STUDIO_VARIANT_A_ID, 5]);
      keys.push(key);
      if (key) attempts.add(key);
      if (keys.length === 1) throw new TypeError("response lost");
      return keys.length === 2
        ? { requested: true, status: "failed", replayed: true }
        : { requested: true, status: "queued" };
    };
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    const submit = async () => user.click(await screen.findByRole("button", { name: "Request rebuild" }));
    await submit();
    expect(await screen.findByText(/Rebuild request failed/)).toBeVisible();
    await submit();
    expect(keys[0]).toBeTruthy();
    expect(keys).toEqual([keys[0], keys[0]]);
    expect(attempts.size).toBe(1);
    expect(await screen.findByText(/No new rebuild was started/)).toBeVisible();
    expect(screen.queryByText("Rebuild requested.")).toBeNull();
    await submit();
    expect(await screen.findByText("Rebuild requested.")).toBeVisible();
    expect(attempts.size).toBe(2);
  });

  it.each(["failed", "succeeded"])("refreshes a %s preview rebuild even at the same study revision", async (outcome) => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, jobs: [makeJob({ state: "running" })], variants: [makeVariant()] });
    let status = "running";
    api.getPreviewDescriptor = vi.fn(async () => ({
      state: status === "succeeded" ? "available" : "missing",
      latest_rebuild: { state: status, id: "rebuild-1", retryable: status === "failed" },
    }));
    const listeners = new Set<(event: StudioRealtimeEvent) => void>();
    const subscribeEvents = (listener: (event: StudioRealtimeEvent) => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    };
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID} pollIntervalMs={0}
      runtime={{ session, projects: api.state.projects, subscribeEvents }} />);
    expect(await screen.findByRole("button", { name: "Requesting rebuild…" })).toBeDisabled();
    const send = async (id: string) => act(async () => {
      for (const listener of listeners) listener({ type: `preview.rebuild.${outcome}`,
        project_id: STUDIO_PROJECT_ID, payload: { study_id: id, variant_id: STUDIO_VARIANT_A_ID } });
    });
    status = outcome;
    api.state.jobs[STUDIO_STUDY_ID]![0]!.state = outcome as "failed" | "succeeded";
    if (outcome === "succeeded") {
      api.state.variants[STUDIO_STUDY_ID]![0]!.updated_at = "2026-12-17T10:00:00.000Z";
    }
    await send("another-study");
    expect(screen.getByRole("button", { name: "Requesting rebuild…" })).toBeDisabled();
    await send(STUDIO_STUDY_ID);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Requesting rebuild…" })).toBeNull());
    if (outcome === "succeeded") {
      expect(document.querySelector("iframe[data-preview-frame]")).toBeVisible();
    } else {
      expect(screen.getByRole("button", { name: "Request rebuild" })).toBeEnabled();
    }
    expect(api.state.studies[STUDIO_STUDY_ID]!.revision).toBe(5);
    expect(api.rebuildCalls).toHaveLength(0);
  });

  it("explains an unavailable renderer and waits for recovery before a new rebuild", async () => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const user = userEvent.setup();
    const api = createFakeStudioApi({ session, variants: [makeVariant()],
      study: makeStudy({ render_availability: { adapters: [] } }) });
    api.getPreviewDescriptor = async () => ({ state: "missing", latest_rebuild: {
      state: "unrecoverable", failure_code: "renderer_unavailable", retryable: false,
    } });
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    expect(await screen.findByText(/No connected worker can render/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Request rebuild" })).toBeNull();
    expect(api.rebuildCalls).toHaveLength(0);
    api.state.studies[STUDIO_STUDY_ID]!.render_availability = { adapters: ["playwright-web"] };
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await user.click(await screen.findByRole("button", { name: "Request rebuild" }));
    expect(api.rebuildCalls).toHaveLength(1);
  });

  it("respects the project gate and can recover an older rebuild with no command", async () => {
    const user = userEvent.setup();
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, variants: [makeVariant()],
      study: makeStudy({ render_availability: { adapters: ["playwright-web"], gate: "generation_only" } }) });
    api.getPreviewDescriptor = async () => ({ state: "missing", latest_rebuild: {
      state: "queued", id: "waiting", attempt: 0, command_id: null,
    } });
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    expect(await screen.findByText(/Only the selected generation can run/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Request rebuild" })).toBeNull();
    expect(api.rebuildCalls).toHaveLength(0);
    api.state.studies[STUDIO_STUDY_ID]!.render_availability = { adapters: ["playwright-web"] };
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await user.click(await screen.findByRole("button", { name: "Request rebuild" }));
    expect(api.rebuildCalls).toHaveLength(1);
  });

  it("does not offer an exhausted rebuild as a new request", async () => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, variants: [makeVariant()] });
    api.getPreviewDescriptor = async () => ({ state: "missing", latest_rebuild: {
      state: "unrecoverable", failure_code: "config_invalid", retryable: false,
    } });
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    expect(await screen.findByText(/This preview cannot be rebuilt/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Request rebuild" })).toBeNull();
    expect(api.rebuildCalls).toHaveLength(0);
  });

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

  it("reports failed artifact checks and retries without rebuilding the variant", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({ variants: [makeVariant()] });
    api.getPreviewDescriptor = vi.fn()
      .mockRejectedValueOnce(new Error("network"))
      .mockResolvedValueOnce({ state: "expired" });
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    await user.click(await screen.findByRole("button", { name: "Retry artifact check" }));
    await waitFor(() => expect(document.querySelector('[data-preview-artifact-state="expired"]')).toBeVisible());
    expect(api.rebuildCalls).toHaveLength(0);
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

  it("isolates live sessions by variant and revision, including late starts", async () => {
    const user = userEvent.setup();
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, livePreview: { enabled: true } });
    const start = api.startLivePreview!.bind(api);
    let finish!: () => void;
    const delay = new Promise<void>((resolve) => { finish = resolve; });
    api.startLivePreview = async (...args) => { await delay; return start(...args); };
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    const live = () => document.querySelector("[data-live-preview-iframe]");
    const select = (id: string) => user.click(document.querySelector(`[data-variant-id="${id}"]`)!);
    await waitFor(() => expect(document.querySelector("[data-live-preview-start]")).toBeEnabled());
    await user.click(document.querySelector("[data-live-preview-start]")!);
    await select(STUDIO_VARIANT_B_ID);
    await act(async () => { finish(); await delay; });
    expect(live()).toBeNull();
    await select(STUDIO_VARIANT_A_ID);
    await waitFor(() => expect(live()).toHaveAttribute("title", "Live preview of Desktop 1440"));
    await select(STUDIO_VARIANT_B_ID);
    expect(live()).toBeNull();
    await waitFor(() => expect(document.querySelector("[data-live-preview-state=other]")).toBeVisible());
    expect(document.querySelector("[data-live-preview-start]")).toBeNull();
    expect(document.querySelector("[data-live-preview-stop]")).toBeEnabled();
    await select(STUDIO_VARIANT_A_ID);
    await waitFor(() => expect(live()).toBeVisible());
    const study = api.state.studies[STUDIO_STUDY_ID]!;
    study.revision++;
    study.updated_at = new Date(Date.now() + 5000).toISOString();
    await user.click(document.querySelector("[data-study-refresh]")!);
    await waitFor(() => expect(document.querySelector("[data-live-preview-state=other]")).toBeVisible());
    expect(live()).toBeNull();
    await user.click(document.querySelector("[data-live-preview-stop]")!);
    await waitFor(() => expect(document.querySelector("[data-live-preview-start]")).toBeEnabled());
  });

  it("retires the running frame exactly at expiry without waiting for another UI event", async () => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, livePreview: { enabled: true } });
    const { unmount } = render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    const start = await screen.findByRole("button", { name: "Start live preview" });
    vi.useFakeTimers({ now: new Date("2027-01-02T10:00:00Z") });
    try {
      await act(async () => { fireEvent.click(start); });
      expect(document.querySelector("[data-live-preview-iframe]")).toBeVisible();
      await act(async () => { await vi.advanceTimersByTimeAsync(3_599_999); });
      expect(document.querySelector("[data-live-preview-iframe]")).toBeVisible();
      await act(async () => { await vi.advanceTimersByTimeAsync(1); });
      expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
      expect(document.querySelector("[data-live-preview-state]")).toHaveTextContent("Expired");
      expect(screen.getByRole("button", { name: "Start live preview" })).toBeEnabled();
      expect(document.querySelector("[data-preview-frame]")).toHaveAttribute("sandbox", "");
      expect(api.calls.filter(c => c.method === "stopLivePreview")).toHaveLength(0);
    } finally {
      unmount();
      vi.useRealTimers();
    }
  });

  it("honors the live viewport, screenshot mode and a single script-running frame in fullscreen", async () => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, livePreview: { enabled: true } });
    const user = userEvent.setup();
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    await user.click(await screen.findByRole("button", { name: "Start live preview" }));
    await user.click(screen.getByRole("radio", { name: "Phone" }));
    const live = () => document.querySelectorAll("[data-live-preview-iframe]");
    expect(live()[0]?.closest("[data-preview-viewport]")).toHaveAttribute("data-preview-width", "390");
    await user.click(document.querySelector("[data-fullscreen-trigger]")!);
    expect(live()).toHaveLength(1);
    expect(live()[0]!.closest('[role="dialog"]')).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Screenshot" }));
    expect(live()).toHaveLength(0);
    expect(screen.getByRole("img", { name: "Screenshot of Desktop 1440" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Stop live preview" })).toBeEnabled();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "HTML preview" }));
    expect(live()).toHaveLength(1);
    expect(api.calls.filter(c => c.method === "startLivePreview")).toHaveLength(1);
  });

  it("keeps the restricted static preview when a live URL names the wrong session", async () => {
    const session = makeStudioSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeStudioApi({ session, livePreview: { enabled: true } });
    await api.startLivePreview!(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, STUDIO_VARIANT_A_ID);
    const live = api.state.livePreview.session!;
    live.preview_url = live.preview_url!.replace(live.id, STUDIO_VARIANT_B_ID);
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session, projects: api.state.projects }} />);
    expect(await screen.findByRole("button", { name: "Stop live preview" })).toBeEnabled();
    expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
    expect(document.querySelector("[data-preview-frame]")).toHaveAttribute("sandbox", "");
    expect(screen.getByText("Live preview unavailable. Showing the saved preview.")).toBeVisible();
  });

  it.each([
    ["unrelated origin", "https://different.example.test"],
    ["missing origin", undefined],
    ["extra query parameters", "https://preview.example.test"],
    ["malformed signature", "https://preview.example.test"],
  ] as const)("does not execute a live preview with %s", async (reason, origin) => {
    const api = createFakeStudioApi({ livePreview: { enabled: true } });
    await api.startLivePreview!(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, STUDIO_VARIANT_A_ID);
    const live = api.state.livePreview.session!;
    if (reason === "extra query parameters") live.preview_url += "?v=1";
    if (reason === "malformed signature") live.preview_url = live.preview_url!.slice(0, -1);
    api.getPreviewDescriptor = async () => ({ preview_origin: origin, state: "available" });
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    expect(await screen.findByRole("button", { name: "Stop live preview" })).toBeEnabled();
    expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
    expect(document.querySelector("[data-preview-frame]")).toHaveAttribute("sandbox", "");
    expect(document.body.innerHTML).not.toContain(live.preview_url);
  });

  it("uses the saved preview and keeps Stop available under the desktop frame policy", async () => {
    const api = createFakeStudioApi({ livePreview: { enabled: true } });
    const bridge = createStudioApi(createStudioBridgeTransport({} as AtriumApiClient));
    api.allowLiveFrame = bridge.allowLiveFrame;
    await api.startLivePreview!(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, STUDIO_VARIANT_A_ID);
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    expect(await screen.findByRole("button", { name: "Stop live preview" })).toBeEnabled();
    expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
    expect(document.querySelector("[data-preview-frame]")).toHaveAttribute("sandbox", "");
    expect(screen.getByText("The desktop app only displays saved previews.")).toBeVisible();
  });

  it("offers another stop after a failed stop even past the signed URL's expiry", async () => {
    const api = createFakeStudioApi({ livePreview: { enabled: true } });
    await api.startLivePreview!(STUDIO_PROJECT_ID, STUDIO_STUDY_ID, STUDIO_VARIANT_A_ID);
    const live = api.state.livePreview.session!;
    live.expires_at = new Date(Date.now() - 1).toISOString();
    live.status = "stop_failed";
    render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
      runtime={{ session: api.state.session, projects: api.state.projects }} />);
    const stop = await screen.findByRole("button", { name: "Stop live preview" });
    expect(document.querySelector("[data-live-preview-iframe]")).toBeNull();
    expect(screen.getByText("Stop failed")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start live preview" })).toBeNull();
    await userEvent.setup().click(stop);
    expect(await screen.findByRole("button", { name: "Start live preview" })).toBeEnabled();
    expect(api.state.livePreview.session?.status).toBe("stopped");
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
      `https://preview.example.test/api/v1/preview/live/${enabledApi.state.livePreview.session!.id}/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef`,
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

  it("loads protected media via the profile proxy, retries invalid MIME and releases previews", async () => {
    const user = userEvent.setup();
    const cssId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9aa1";
    const imageId = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9aa2";
    const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    const api = createFakeStudioApi({ variants: [makeVariant({ metadata: { artifacts: [
      { role: "preview", path: "variants/a/index.html" },
      { role: "asset", path: "variants/a/styles.css", artifact_id: cssId, mime: "text/css" },
      { role: "asset", path: "variants/a/icon.png", artifact_id: imageId, mime: "image/png" },
    ] } })] });
    const request = vi.fn()
      .mockResolvedValueOnce({ status: 200, preview_state: "available", content_type: "text/html; charset=utf-8", body: '<link rel="stylesheet" href="styles.css"><h1>Saved</h1><img src="icon.png">' })
      .mockResolvedValueOnce({ status: 200, preview_state: "available", content_type: "text/css", body: "h1 { margin: 0; }" })
      .mockResolvedValueOnce({ status: 200, preview_state: "available", content_type: "image/png", body: png })
      .mockResolvedValueOnce({ status: 200, preview_state: "available", content_type: "text/html", body: "Login" })
      .mockResolvedValueOnce({ status: 200, preview_state: "available", content_type: "image/png", body: png });
    const client = new AtriumApiClient({ request }, () => "profile");
    const bridge = createStudioApi(createStudioBridgeTransport(client));
    Object.assign(api, {
      loadPreview: bridge.loadPreview,
      variantPreviewUrl: bridge.variantPreviewUrl,
      variantScreenshotUrl: bridge.variantScreenshotUrl,
    });
    const revoke = vi.fn();
    const create = vi.fn((blob: Blob) => `blob:test-${blob.type}`);
    vi.stubGlobal("URL", class extends URL {
      static override createObjectURL = create;
      static override revokeObjectURL = revoke;
    });
    try {
      const { unmount } = render(<StudioModule api={api} initialStudyId={STUDIO_STUDY_ID}
        runtime={{ session: api.state.session, projects: api.state.projects }} />);
      await waitFor(() => expect(document.querySelector("iframe")).toHaveAttribute("src", "blob:test-text/html"));
      expect(document.querySelector("iframe")).toHaveAttribute("sandbox", "");
      const html = await create.mock.calls[0]![0].text();
      expect(html).toContain("<style>h1 { margin: 0; }</style>");
      expect(html).toContain(`src="data:image/png;base64,${png}"`);
      expect(html).toContain("script-src 'none'");
      expect(request).toHaveBeenCalledWith("profile", {
        method: "GET", path: `/api/v1/design/variants/${STUDIO_VARIANT_A_ID}/preview`,
      });
      await user.click(screen.getByRole("button", { name: "Screenshot" }));
      expect(await screen.findByText("Preview could not be loaded.")).toBeVisible();
      expect(revoke).toHaveBeenCalledWith("blob:test-text/html");
      await user.click(screen.getByRole("button", { name: /retry/i }));
      const image = await screen.findByRole("img", { name: "Screenshot of Desktop 1440" });
      expect(image).toHaveAttribute("src", "blob:test-image/png");
      expect(create.mock.calls[1]?.[0].size).toBe(atob(png).length);
      expect(image.parentElement).toHaveAttribute("data-preview-viewport", "true");
      const preview = image.closest('[data-preview-media="screenshot"]');
      expect(preview).toHaveAttribute("data-preview-state", "loading");
      fireEvent.load(image);
      expect(preview).toHaveAttribute("data-preview-state", "loaded");
      unmount();
      expect(revoke).toHaveBeenCalledWith("blob:test-image/png");
    } finally {
      vi.unstubAllGlobals();
    }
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

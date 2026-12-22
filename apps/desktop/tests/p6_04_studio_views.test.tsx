import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  StudioApiError,
  StudioModule,
  catalogs,
  createStudioI18n,
  formatDateTime,
  type StudioSessionView,
} from "../src/modules/studio";
import { composeBrief, splitBriefConstraints } from "../src/modules/studio/BriefPanel";
import {
  STUDIO_PROJECT_ID,
  STUDIO_ROUND1_ID,
  STUDIO_STUDY_ID,
  STUDIO_TASK_ID,
  STUDIO_VARIANT_A_ID,
  STUDIO_VARIANT_B_ID,
  createFakeStudioApi,
  makeComment,
  makeDecision,
  makeHandoff,
  makeJob,
  makeRound,
  makeStudioSession,
  makeStudy,
  makeVariant,
  makeSecondVariant,
  type FakeStudioApi,
} from "./p6_04_fakes";

function runtimeFor(api: FakeStudioApi, extra: Record<string, unknown> = {}) {
  return {
    session: api.state.session,
    projects: api.state.projects,
    ...extra,
  };
}

async function renderLoadedStudy(
  api: FakeStudioApi,
  extraRuntime: Record<string, unknown> = {},
  options: { locale?: "en" | "cs" } = {},
) {
  const result = render(
    <StudioModule
      api={api}
      locale={options.locale ?? "en"}
      initialStudyId={STUDIO_STUDY_ID}
      runtime={runtimeFor(api, extraRuntime)}
    />,
  );
  await waitFor(() =>
    expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
  );
  return result;
}

describe("Studio studies list, brief editor and render jobs", () => {
  it("opens only the current study's Brief source and keeps approval separate", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const onOpenBrief = vi.fn();
    const props = { api, runtime: runtimeFor(api), onOpenBrief };
    const source = { projectId: STUDIO_PROJECT_ID, studyId: STUDIO_STUDY_ID, briefId: "doc" };
    const { rerender } = render(<StudioModule {...props} briefSource={source} />);
    const row = await screen.findByRole("button", { name: "Open study Checkout redesign" });
    expect(within(row).getByText(/^Updated /)).toHaveClass("text-xs");
    await user.click(row);
    expect(await screen.findByRole("heading", { name: "Study brief" })).toHaveClass("text-sm");
    expect(screen.getByText(/Project Brief approval is separate/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Open source document in Brief" }));
    expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID, "doc");
    rerender(<StudioModule {...props} briefSource={{ ...source, screenId: "checkout" }} />);
    expect(screen.getByText(/design variants for a screen in Brief/)).toBeVisible();
    screen.getByRole("button", { name: "Open source screen in Brief" }).focus();
    await user.keyboard("{Enter}");
    expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID, "doc", "checkout");
    for (const mismatch of [{ projectId: "other" }, { studyId: "other" }]) {
      rerender(<StudioModule {...props} briefSource={{ ...source, ...mismatch }} />);
      expect(screen.queryByText(/based on a document in Brief/)).toBeNull();
      await user.click(screen.getByRole("button", { name: "Open project Brief" }));
      expect(onOpenBrief).toHaveBeenLastCalledWith(STUDIO_PROJECT_ID);
    }
    expect(onOpenBrief).toHaveBeenCalledTimes(4);
    expect(api.calls.some(({ method }) => method === "createDecision")).toBe(false);
  });

  it("supports studies search/filter/create, brief edit with constraints/viewports, approval and render recovery", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "draft",
        status: "draft",
        revision: 2,
        brief: "Initial pricing brief.",
        brief_approved_by: undefined,
        brief_approved_at: undefined,
      }),
      rounds: [makeRound({ state: "draft", brief_snapshot: "Initial pricing brief." })],
      variants: [],
      jobs: [],
    });
    const { unmount } = render(
      <StudioModule api={api} runtime={runtimeFor(api)} />,
    );
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByLabelText("Switch project")).toBeInTheDocument();

    // Studies list renders from the API and filters through the server query params.
    const studyButton = await screen.findByRole("button", {
      name: "Open study Checkout redesign",
    });
    expect(api.calls.some((call) => call.method === "listStudies")).toBe(true);
    const search = screen.getByLabelText("Search studies");
    await user.type(search, "missing");
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "listStudies" && (call.args[1] as { q?: string })?.q === "missing")).toBe(true),
    );
    expect(await screen.findByText("No matching design studies.")).toBeInTheDocument();
    await user.clear(search);
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Filter by status"), "draft");
    await waitFor(() =>
      expect(
        api.calls.some(
          (call) =>
            call.method === "listStudies" &&
            (call.args[1] as { status?: string })?.status === "draft",
        ),
      ).toBe(true),
    );

    // Create study dialog validates title and opens the persisted study.
    await user.click(screen.getByRole("button", { name: "New study" }));
    let dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Create study" }));
    expect(await within(dialog).findByText("Enter a study title.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Study title"), "Pricing page");
    await user.type(within(dialog).getByLabelText("Brief"), "Make pricing clear");
    await user.click(within(dialog).getByRole("button", { name: "Create study" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(document.querySelector("[data-study-title]")?.textContent).toBe("Pricing page");
    expect(
      document.querySelector('[data-studio-notice="studio.studies.created"]'),
    ).not.toBeNull();
    const createdStudy = Object.values(api.state.studies).find(
      (item) => item.title === "Pricing page",
    );
    expect(createdStudy).toBeDefined();
    const createdId = createdStudy!.id;
    expect(api.state.rounds[createdId]).toHaveLength(1);

    // Brief panel default viewports and editing constraints.
    expect(document.querySelector('[data-brief-text="true"]')?.textContent).toBe(
      "Make pricing clear",
    );
    const phonCheckbox = screen.getByRole("checkbox", { name: "Phone 390×844" });
    expect(phonCheckbox).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Edit brief" }));
    dialog = await screen.findByRole("dialog");
    const titleInput = within(dialog).getByLabelText("Title") as HTMLInputElement;
    expect(titleInput.value).toBe("Pricing page");
    await user.clear(titleInput);
    await user.type(titleInput, "Pricing page v2");
    const briefInput = within(dialog).getByLabelText("Brief");
    expect((briefInput as HTMLTextAreaElement).value).toBe("Make pricing clear");
    await user.type(
      within(dialog).getByLabelText("Constraints"),
      "Keep contrast AA\nUse brand teal",
    );
    await user.click(within(dialog).getByRole("button", { name: "Save brief" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(api.state.studies[createdId]?.title).toBe("Pricing page v2"),
    );
    expect(api.state.studies[createdId]?.state).toBe("draft");
    expect(api.state.studies[createdId]?.revision).toBe(2);
    expect(api.state.studies[createdId]?.brief).toBe(
      "Make pricing clear\n\nConstraints:\nKeep contrast AA\nUse brand teal",
    );
    expect(api.state.rounds[createdId]?.[0]?.brief_snapshot).toContain("Constraints:");
    expect(document.querySelector("[data-brief-constraints]")?.textContent).toContain(
      "Keep contrast AA",
    );
    expect(screen.getByText("Brief saved")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Phone 390×844" }));
    expect(screen.getByRole("checkbox", { name: "Phone 390×844" })).not.toBeChecked();

    // Render panel is gated until a human approves the brief.
    await user.click(screen.getByRole("tab", { name: "Render" }));
    let renderPanel = document.querySelector("[data-render-panel]") as HTMLElement;
    expect(within(renderPanel).getByRole("button", { name: "Request render" })).toBeDisabled();
    expect(
      within(renderPanel).getByText("Approve the brief before requesting a render."),
    ).toBeInTheDocument();

    // Brief approval with typed consequences.
    await user.click(screen.getByRole("tab", { name: "Brief" }));
    await user.click(screen.getByRole("button", { name: "Approve brief" }));
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Approve this design brief?")).toBeInTheDocument();
    expect(within(dialog).getByText(/does not approve the project Brief/)).toBeVisible();
    expect(
      within(dialog).getByText("Enables render requests for the selected viewports."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Approve brief" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(api.state.studies[createdId]?.state).toBe("brief_approved"));
    expect(api.state.studies[createdId]?.brief_approved_by).toBe(api.state.session.account.id);
    expect(api.state.studies[createdId]?.revision).toBe(3);

    // Request render uses selected viewports (phone unchecked) and persists the job.
    await user.click(screen.getByRole("tab", { name: "Render" }));
    renderPanel = document.querySelector("[data-render-panel]") as HTMLElement;
    const requestButton = within(renderPanel).getByRole("button", { name: "Request render" });
    expect(requestButton).toBeEnabled();
    await user.click(requestButton);
    dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Request render")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Renderer adapter")).toHaveValue("static-html");
    expect(within(dialog).getByLabelText("Source ref")).toHaveValue("dev");
    expect(within(dialog).getByRole("checkbox", { name: "Desktop 1440×900" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Tablet 768×1024" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Phone 390×844" })).not.toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "Queue render" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const requestCall = api.calls.find((call) => call.method === "requestRender");
    expect(requestCall).toBeDefined();
    const requestInput = requestCall?.args[2] as {
      adapter: string;
      source_ref?: string;
      variants: Array<{ id: string; viewport: { width: number; height: number } }>;
    };
    expect(requestInput.adapter).toBe("static-html");
    expect(requestInput.source_ref).toBe("dev");
    expect(requestInput.variants.map((variant) => variant.id)).toEqual(["desktop", "tablet"]);
    expect(requestInput.variants[0]?.viewport).toMatchObject({ width: 1440, height: 900 });
    expect(requestInput.variants[1]?.viewport).toMatchObject({ width: 768, height: 1024 });
    expect(requestCall?.args[3]).toBe(3);
    expect(api.state.jobs[createdId]).toHaveLength(1);
    expect(api.state.jobs[createdId]?.[0]?.state).toBe("queued");
    await waitFor(() =>
      expect(document.querySelector('[data-render-job][data-job-state="queued"]')).not.toBeNull(),
    );
    expect(
      document.querySelector('[data-render-panel] [role="progressbar"]')?.getAttribute("aria-valuetext"),
    ).toBe("Waiting for a worker");
    expect(
      document.querySelector('[data-studio-notice="studio.render.requested"]')?.textContent,
    ).toBe("Render job queued");

    // Simulated infrastructure failure exposes typed error state and retry.
    const job = api.state.jobs[createdId]![0]!;
    api.state.jobs[createdId] = [
      {
        ...job,
        state: "failed",
        attempt: 1,
        infrastructure_attempts: 1,
        retryable: true,
        failure_class: "infrastructure",
        failure_code: "timeout",
        failure_message: "Render timed out after 180s",
      },
    ];
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(document.querySelector('[data-render-job][data-job-state="failed"]')).not.toBeNull(),
    );
    const failure = document.querySelector('[data-render-failure="true"]') as HTMLElement;
    expect(failure).not.toBeNull();
    expect(failure.textContent).toContain("infrastructure");
    expect(failure.textContent).toContain("timeout");
    expect(failure.textContent).toContain("Render timed out after 180s");
    expect(failure.textContent).toContain(
      "Infrastructure failure — does not consume task attempts.",
    );
    await user.click(within(failure).getByRole("button", { name: "Retry job" }));
    await waitFor(() =>
      expect(api.state.jobs[createdId]?.[0]?.state).toBe("queued"),
    );
    expect(api.state.jobs[createdId]?.[0]?.attempt).toBe(2);
    expect(
      api.calls.some((call) => call.method === "retryRender"),
    ).toBe(true);
    await waitFor(() =>
      expect(
        document.querySelector('[data-render-job][data-job-state="queued"]'),
      ).not.toBeNull(),
    );
    expect(
      document.querySelector('[data-studio-notice="studio.render.retried"]')?.textContent,
    ).toBe("Render job re-queued");

    // Non-retryable failure shows the honest terminal state without a retry action.
    api.state.jobs[createdId] = [
      {
        ...api.state.jobs[createdId]![0]!,
        state: "failed",
        retryable: false,
        failure_class: "task_attributable",
        failure_code: "build_failed",
        failure_message: "Build failed.",
      },
    ];
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    await waitFor(() =>
      expect(document.querySelector("[data-render-failure]")).not.toBeNull(),
    );
    const terminal = document.querySelector("[data-render-failure]") as HTMLElement;
    expect(within(terminal).getByText("This job cannot be retried.")).toBeInTheDocument();
    expect(within(terminal).queryByRole("button", { name: "Retry job" })).toBeNull();
    expect(terminal.textContent).toContain(
      "Task-attributable failure — check the project build or config.",
    );
    unmount();

    // Brief helpers round-trip plain-text constraints.
    const composed = composeBrief("Main brief", "One\ntwo");
    expect(composed).toBe("Main brief\n\nConstraints:\nOne\ntwo");
    expect(splitBriefConstraints(composed)).toEqual({
      brief: "Main brief",
      constraints: "One\ntwo",
    });
    expect(composeBrief("", "")).toBeNull();
  });
});

describe("Studio variant strip, viewport controls, compare grid and fullscreen", () => {
  it("switches variants/previews/viewports with keyboard and geometry, opens fullscreen and restores focus on Esc", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const { unmount } = await renderLoadedStudy(api);

    // Variant strip rendered from server variants.
    const strip = document.querySelector("[data-variant-strip]") as HTMLElement;
    const options = within(strip).getAllByRole("option");
    expect(options).toHaveLength(2);
    const desktopOption = screen.getByRole("option", {
      name: "Select variant Desktop 1440",
    });
    const tabletOption = screen.getByRole("option", { name: "Select variant Tablet 768" });
    expect(desktopOption).toHaveAttribute("aria-selected", "true");
    expect(desktopOption).toHaveClass("focus-visible:ring-focus-ring");
    expect(desktopOption).toHaveClass("motion-reduce:transition-none");
    expect(desktopOption).toHaveAttribute("data-variant-state", "ready");

    const iframe = document.querySelector("iframe") as HTMLIFrameElement;
    expect(iframe).not.toBeNull();
    expect(iframe.getAttribute("title")).toBe("Preview of Desktop 1440");
    expect(iframe.getAttribute("src")).toBe(
      api.variantPreviewUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_A_ID,
      }),
    );
    const metadata = document.querySelector("[data-variant-metadata]") as HTMLElement;
    expect(metadata.textContent).toContain("playwright-web");
    expect(metadata.textContent).toContain("1.2.0");
    expect(metadata.textContent).toContain("abcdef123456");

    // Initial viewport uses the variant viewport with visible dimensions/geometry.
    let viewport = document.querySelector("[data-preview-viewport]") as HTMLElement;
    expect(viewport).toHaveAttribute("data-preview-width", "1440");
    expect(viewport).toHaveAttribute("data-preview-height", "900");
    expect(viewport).toHaveAttribute("data-viewport-preset", "variant");
    expect(viewport.style.width).toBe("1440px");
    expect(viewport.style.height).toBe("900px");
    expect(screen.getByText("1440 × 900 px")).toBeInTheDocument();

    // Arrow key variant navigation updates selection and preview URL.
    desktopOption.focus();
    await user.keyboard("{ArrowRight}");
    await waitFor(() =>
      expect(tabletOption).toHaveAttribute("aria-selected", "true"),
    );
    expect(desktopOption).toHaveAttribute("aria-selected", "false");
    await waitFor(() =>
      expect(document.querySelector("iframe")?.getAttribute("title")).toBe(
        "Preview of Tablet 768",
      ),
    );
    expect(document.querySelector("iframe")?.getAttribute("src")).toBe(
      api.variantPreviewUrl({
        projectId: STUDIO_PROJECT_ID,
        studyId: STUDIO_STUDY_ID,
        variantId: STUDIO_VARIANT_B_ID,
      }),
    );
    // Variant preset follows the selected variant's viewport.
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-preview-width",
        "768",
      ),
    );
    // Enter/Space select through the same handler.
    desktopOption.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(desktopOption).toHaveAttribute("aria-selected", "true"));

    // Viewport presets (radiogroup) + keyboard arrow selection.
    const desktopPreset = screen.getByRole("radio", { name: "Desktop" });
    const tabletPreset = screen.getByRole("radio", { name: "Tablet" });
    const phonePreset = screen.getByRole("radio", { name: "Phone" });
    const variantPreset = screen.getByRole("radio", { name: "Variant" });
    await user.click(phonePreset);
    viewport = document.querySelector("[data-preview-viewport]") as HTMLElement;
    expect(phonePreset).toHaveAttribute("aria-checked", "true");
    expect(viewport).toHaveAttribute("data-viewport-preset", "phone");
    expect(viewport.style.width).toBe("390px");
    expect(viewport.style.height).toBe("844px");
    expect(screen.getByText("390 × 844 px")).toBeInTheDocument();
    desktopPreset.focus();
    await user.keyboard("{ArrowRight}");
    await waitFor(() => expect(tabletPreset).toHaveAttribute("aria-checked", "true"));
    expect(screen.getByText("768 × 1024 px")).toBeInTheDocument();
    await user.click(variantPreset);
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-viewport-preset",
        "variant",
      ),
    );
    expect(screen.getByText("1440 × 900 px")).toBeInTheDocument();

    // Custom width input and keyboard resizer geometry.
    const widthInput = screen.getByLabelText("Custom width") as HTMLInputElement;
    fireEvent.change(widthInput, { target: { value: "1024" } });
    await waitFor(() =>
      expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
        "data-preview-width",
        "1024",
      ),
    );
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
      "data-viewport-preset",
      "custom",
    );
    expect(screen.getByText("1024 × 900 px")).toBeInTheDocument();
    const resizer = screen.getByRole("separator", { name: "Resize preview width" });
    expect(resizer).toHaveAttribute("aria-valuenow", "1024");
    expect(resizer).toHaveAttribute("aria-valuemin", "240");
    expect(resizer).toHaveAttribute("aria-valuemax", "7680");
    expect(resizer).toHaveClass("focus-visible:ring-focus-ring");
    resizer.focus();
    expect(resizer).toHaveFocus();
    await user.keyboard("{ArrowRight}");
    expect(resizer).toHaveAttribute("aria-valuenow", "1044");
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(resizer).toHaveAttribute("aria-valuenow", "944");
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute(
      "data-preview-width",
      "944",
    );

    // Zoom select scales the preview viewport wrapper geometry.
    await user.selectOptions(screen.getByLabelText("Zoom"), "50");
    expect(document.querySelector("[data-preview-viewport]")).toHaveAttribute("data-zoom", "50");
    const wrap = document.querySelector("[data-preview-frame-wrap]") as HTMLElement;
    expect(wrap.style.width).toBe("472px");
    expect(
      (document.querySelector("[data-preview-viewport]") as HTMLElement).style.transform,
    ).toContain("scale(0.5)");
    await user.selectOptions(screen.getByLabelText("Zoom"), "fit");

    // Compare grid shows all variants and clicking a card selects it.
    await user.click(screen.getByRole("button", { name: "Compare grid" }));
    const grid = document.querySelector("[data-compare-grid]") as HTMLElement;
    expect(grid).not.toBeNull();
    expect(document.querySelectorAll("[data-compare-card]")).toHaveLength(2);
    const tabletCardButton = within(
      document.querySelector(`[data-compare-card="${STUDIO_VARIANT_B_ID}"]`) as HTMLElement,
    ).getByRole("button", { name: "Select variant Tablet 768" });
    await user.click(tabletCardButton);
    expect(
      document.querySelector(`[data-compare-card="${STUDIO_VARIANT_B_ID}"]`),
    ).toHaveAttribute("data-selected", "true");
    expect(screen.getByRole("option", { name: "Select variant Tablet 768" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await user.click(screen.getByRole("button", { name: "Single" }));

    // Fullscreen compare dialog opens, traps modal content, closes on Esc and restores focus.
    const fullscreenTrigger = document.querySelector(
      "[data-fullscreen-trigger]",
    ) as HTMLButtonElement;
    await user.click(fullscreenTrigger);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-studio-fullscreen", "true");
    expect(within(dialog).getAllByText("Fullscreen preview — Tablet 768").length).toBeGreaterThan(0);
    expect(
      within(dialog.querySelector("[data-variant-strip]") as HTMLElement).getAllByRole("option"),
    ).toHaveLength(2);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(fullscreenTrigger).toHaveFocus());

    // Explicit exit button also closes the fullscreen dialog.
    await user.click(fullscreenTrigger);
    const reopened = await screen.findByRole("dialog");
    await user.click(within(reopened).getByRole("button", { name: "Exit fullscreen (Esc)" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    unmount();
  });
});

describe("Studio comments and history timeline", () => {
  it("adds plain-text comments attached to the selected round/variant, escapes XSS and shows decision history", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi({
      comments: [makeComment({ body: "Existing <b>plain</b> note" })],
      decisions: [
        makeDecision({ decision: "approve_brief", feedback: "Good brief <script>alert(1)</script>" }),
      ],
    });
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Comments" }));

    // Existing comment is rendered as literal text, never HTML.
    const existingComment = document.querySelector("[data-comment-id]") as HTMLElement;
    expect(within(existingComment).getByText("Existing <b>plain</b> note")).toBeInTheDocument();
    expect(document.querySelector("[data-comment-id] b")).toBeNull();
    // History timeline contains the brief decision and existing comment.
    const timeline = document.querySelector("[data-history-timeline]") as HTMLElement;
    expect(timeline.querySelectorAll("[data-timeline-item]")).toHaveLength(2);
    expect(timeline.textContent).toContain("Good brief <script>alert(1)</script>");
    expect(timeline.querySelector("script")).toBeNull();
    expect(timeline.textContent).toContain("Human session");

    const textarea = screen.getByLabelText("Write a plain-text comment…");
    await user.type(textarea, 'Check totals <img src=x onerror="alert(1)">');
    await user.click(screen.getByRole("button", { name: "Add comment" }));
    await waitFor(() => expect(api.state.comments[STUDIO_STUDY_ID]).toHaveLength(2));
    const created = api.state.comments[STUDIO_STUDY_ID]![0]!;
    expect(created.body).toBe('Check totals <img src=x onerror="alert(1)">');
    expect(created.round_id).toBe(STUDIO_ROUND1_ID);
    expect(created.variant_id).toBe(STUDIO_VARIANT_A_ID);
    expect(created.author_account_id).toBe(api.state.session.account.id);
    const commentItems = document.querySelectorAll("[data-comment-id]");
    expect(
      Array.from(commentItems).some((item) =>
        item.textContent?.includes('Check totals <img src=x onerror="alert(1)">'),
      ),
    ).toBe(true);
    await waitFor(() =>
      expect(document.querySelector("[data-timeline-item]")?.textContent).toContain(
        'Check totals <img src=x onerror="alert(1)">',
      ),
    );
    expect(document.querySelector('img[src="x"]')).toBeNull();
    expect(document.querySelectorAll("script")).toHaveLength(0);
    expect(document.querySelector('[data-studio-notice="studio.comments.added"]')).not.toBeNull();
  });

  it("shows an optimistic pending comment and rolls back with a draft restore on failure", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    let rejectRequest: ((error: unknown) => void) | undefined;
    api.createComment = vi.fn(
      () =>
        new Promise<never>((_resolve, reject) => {
          rejectRequest = reject;
        }),
    );
    await renderLoadedStudy(api);
    await user.click(screen.getByRole("tab", { name: "Comments" }));
    const textarea = screen.getByLabelText("Write a plain-text comment…") as HTMLTextAreaElement;
    await user.type(textarea, "Will fail to save");
    await user.click(screen.getByRole("button", { name: "Add comment" }));
    const pending = document.querySelector('[data-comment-pending="true"]') as HTMLElement;
    expect(pending).not.toBeNull();
    expect(pending.textContent).toContain("Sending…");
    expect(pending.textContent).toContain("Will fail to save");
    expect(textarea.value).toBe("");
    rejectRequest?.(new StudioApiError(500, { code: "internal_error", message: "boom" }));
    await waitFor(() =>
      expect(document.querySelector('[data-comment-pending="true"]')).toBeNull(),
    );
    expect(textarea.value).toBe("Will fail to save");
    expect(
      await screen.findByText(/Could not add the comment\. The draft was restored\./),
    ).toBeInTheDocument();
    expect(api.state.comments[STUDIO_STUDY_ID]).toHaveLength(0);
  });
});

describe("Studio visual proof slot seam", () => {
  it("shows the clean P5-06 handoff seam with the linked task link when no compare component is passed", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    const openTask = vi.fn();
    await renderLoadedStudy(api, { openTask });
    await user.click(screen.getByRole("tab", { name: "Proof" }));
    const seam = document.querySelector('[data-proof-compare="handoff-seam"]') as HTMLElement;
    expect(seam).not.toBeNull();
    expect(seam.getAttribute("data-proof-task")).toBe(STUDIO_TASK_ID);
    expect(seam.textContent).toContain(
      "Visual proof comparison (P5-06) is not mounted in this build.",
    );
    expect(seam.textContent).toContain("Task 0193b7a2-5c1…");
    await user.click(within(seam).getByRole("button", { name: "Open task" }));
    expect(openTask).toHaveBeenCalledWith(STUDIO_TASK_ID, STUDIO_PROJECT_ID);
  });

  it("mounts an injected P5-06 VisualProofCompare component with project/task/variant/handoff context", async () => {
    const user = userEvent.setup();
    const handoff = makeHandoff();
    const api = createFakeStudioApi({
      study: makeStudy({
        state: "approved",
        status: "approved",
        selected_variant_id: STUDIO_VARIANT_A_ID,
      }),
      variants: [
        makeVariant({ state: "approved", status: "approved" }),
        makeSecondVariant({ state: "superseded", status: "rejected" }),
      ],
      handoff,
    });
    const FakeCompare = (ctx: {
      projectId: string;
      studyId: string;
      taskId?: string;
      variantId?: string;
      implementationTaskId?: string;
      locale: string;
    }) => (
      <div data-fake-proof="true">{`${ctx.projectId}|${ctx.studyId}|${ctx.taskId}|${ctx.variantId}|${ctx.implementationTaskId}|${ctx.locale}`}</div>
    );
    render(
      <StudioModule
        api={api}
        locale="cs"
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(api)}
        visualProofCompare={FakeCompare}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await user.click(screen.getByRole("tab", { name: "Důkaz" }));
    const injected = document.querySelector('[data-proof-compare="injected"]') as HTMLElement;
    expect(injected).not.toBeNull();
    expect(document.querySelector("[data-fake-proof]")?.textContent).toBe(
      `${STUDIO_PROJECT_ID}|${STUDIO_STUDY_ID}|${handoff.handoff.implementation_task_id}|${STUDIO_VARIANT_A_ID}|${handoff.handoff.implementation_task_id}|cs`,
    );
  });

  it("supports a render-function visual proof slot", async () => {
    const user = userEvent.setup();
    const api = createFakeStudioApi();
    render(
      <StudioModule
        api={api}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(api)}
        visualProofSlot={(ctx) => <div data-slot-proof="true">{ctx.studyId}</div>}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    await user.click(screen.getByRole("tab", { name: "Proof" }));
    expect(document.querySelector('[data-proof-compare="slot"]')).not.toBeNull();
    expect(document.querySelector("[data-slot-proof]")?.textContent).toBe(STUDIO_STUDY_ID);
  });
});

describe("Studio EN/CS catalogs, locale formatting and bootstrap states", () => {
  it("keeps EN/CS catalogs complete and renders Czech labels", async () => {
    const enKeys = Object.keys(catalogs.en).sort();
    const csKeys = Object.keys(catalogs.cs).sort();
    expect(csKeys).toEqual(enKeys);
    for (const key of enKeys) {
      expect(catalogs.en[key as keyof typeof catalogs.en].trim().length).toBeGreaterThan(0);
      expect(catalogs.cs[key as keyof typeof catalogs.cs].trim().length).toBeGreaterThan(0);
    }
    expect(catalogs.cs["studio.tabs.brief"]).toBe("Zadání");
    expect(catalogs.en["studio.tabs.brief"]).toBe("Brief");
    const cs = createStudioI18n("cs");
    const en = createStudioI18n("en");
    expect(cs.t("studio.studies.new")).toBe("Nová studie");
    expect(en.t("studio.studies.new")).toBe("New study");
    expect(cs.formatDate("2026-12-15T12:30:00.000Z")).not.toBe(
      en.formatDate("2026-12-15T12:30:00.000Z"),
    );
    expect(formatDateTime("en", undefined)).toBe("—");

    const user = userEvent.setup();
    const api = createFakeStudioApi();
    render(
      <StudioModule
        api={api}
        locale="cs"
        runtime={runtimeFor(api)}
        initialStudyId={STUDIO_STUDY_ID}
      />,
    );
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zpět na studie" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Zadání" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Vykreslení" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Komentáře" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Rozhodnutí" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Důkaz" })).toBeInTheDocument();
    expect(screen.getByText("Zpět na studie")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Rozhodnutí" }));
    expect(screen.getByText("Pouze lidé")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Schválit variantu" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Zamítnout variantu" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve variant" })).toBeNull();
    // Czech labels fit in compact controls without raw colors.
    expect(screen.getByRole("button", { name: "Schválit variantu" })).toHaveClass(
      "focus-visible:ring-focus-ring",
    );
  });

  it("handles bootstrap loading, offline/revoked errors, empty projects/studies and detail retry", async () => {
    const user = userEvent.setup();

    // Bootstrap loading then success (no injected runtime).
    const api = createFakeStudioApi();
    let resolveSession: ((value: StudioSessionView) => void) | undefined;
    const originalGetSession = api.getSession.bind(api);
    api.getSession = vi.fn(
      () =>
        new Promise<StudioSessionView>((resolve) => {
          resolveSession = resolve;
        }),
    );
    const first = render(<StudioModule api={api} />);
    expect(await screen.findByText("Loading Atrium Design…")).toBeInTheDocument();
    resolveSession?.(await originalGetSession());
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    first.unmount();

    // Bootstrap offline error with retry recovery.
    const offlineApi = createFakeStudioApi();
    offlineApi.sessionError = new StudioApiError(0, { code: "network_error", message: "down" });
    const second = render(<StudioModule api={offlineApi} />);
    const offline = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(offline.textContent).toContain("Offline");
    expect(offline.textContent).toContain("The Atrium server is unreachable.");
    offlineApi.sessionError = null;
    await user.click(within(offline).getByRole("button", { name: "Retry" }));
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    second.unmount();

    // Revoked session.
    const revokedApi = createFakeStudioApi();
    revokedApi.sessionError = new StudioApiError(401, {
      code: "session_expired",
      message: "Session expired.",
    });
    const third = render(<StudioModule api={revokedApi} />);
    const revoked = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="revoked"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(revoked.textContent).toContain("Access revoked");
    third.unmount();

    // Empty projects state.
    const emptyApi = createFakeStudioApi();
    const fourth = render(
      <StudioModule
        api={emptyApi}
        runtime={{ session: emptyApi.state.session, projects: [] }}
      />,
    );
    const emptyProjects = await waitFor(() => {
      const node = document.querySelector('[data-studio-state="empty"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(emptyProjects.textContent).toContain("No projects available yet.");
    fourth.unmount();

    // Empty studies list.
    const emptyStudies = createFakeStudioApi();
    for (const id of Object.keys(emptyStudies.state.studies)) {
      delete emptyStudies.state.studies[id];
    }
    const fifth = render(
      <StudioModule api={emptyStudies} runtime={runtimeFor(emptyStudies)} />,
    );
    expect(await screen.findByText("No design studies yet.")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "New study" }).length).toBeGreaterThan(0);
    fifth.unmount();

    // Studies list offline error and retry.
    const listError = createFakeStudioApi();
    listError.failNext.listStudies = new StudioApiError(0, {
      code: "network_error",
      message: "offline",
    });
    const sixth = render(<StudioModule api={listError} runtime={runtimeFor(listError)} />);
    const listOffline = await waitFor(() => {
      const node = document.querySelector('[data-studies-state="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    await user.click(within(listOffline).getByRole("button", { name: "Retry" }));
    expect(
      await screen.findByRole("button", { name: "Open study Checkout redesign" }),
    ).toBeInTheDocument();
    sixth.unmount();

    // Detail load failure panel with retry.
    const detailError = createFakeStudioApi();
    detailError.failNext.getStudy = new StudioApiError(0, {
      code: "network_error",
      message: "offline",
    });
    render(
      <StudioModule
        api={detailError}
        initialStudyId={STUDIO_STUDY_ID}
        runtime={runtimeFor(detailError)}
      />,
    );
    const detailOffline = await waitFor(() => {
      const node = document.querySelector('[data-study-detail="offline"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    await user.click(within(detailOffline).getByRole("button", { name: "Retry" }));
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
  });
});

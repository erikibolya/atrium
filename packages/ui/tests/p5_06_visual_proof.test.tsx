import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as React from "react";
import { VisualProofCompare } from "../src/visual-proof";
import type {
  VisualProofAnnotation,
  VisualProofCompareView,
  VisualProofRoundView,
} from "../src/visual-proof/types";

// Fixture colors stand in for normalized #RRGGBB annotation wire values. atrium-allow-raw-color
function annotation(overrides: Partial<VisualProofAnnotation>): VisualProofAnnotation {
  return {
    id: "ann",
    type: "rectangle",
    x: 0.1,
    y: 0.2,
    width: 0.3,
    height: 0.4,
    style: {
      color: "#14B8A6", // atrium-allow-raw-color
      stroke_width: 0.003,
      opacity: 1,
    },
    note: null,
    ...overrides,
  };
}

const ORIGINAL_ANNOTATIONS: VisualProofAnnotation[] = [
  annotation({
    id: "a1",
    note: "Move <script>window.__xss=1</script> button",
  }),
  annotation({
    id: "a2",
    type: "pin",
    x: 0.5,
    y: 0.6,
    width: undefined,
    height: undefined,
    number: 1,
    note: "Spacing <img src=x onerror=alert(1)>",
  }),
];

const PROOF_ANNOTATIONS: VisualProofAnnotation[] = [
  annotation({
    id: "p1",
    type: "pin",
    x: 0.25,
    y: 0.75,
    width: undefined,
    height: undefined,
    number: 1,
    note: "Checked footer <script>alert('proof')</script>",
  }),
];

function round(overrides: Partial<VisualProofRoundView>): VisualProofRoundView {
  return {
    schema_version: 1,
    id: "r1",
    project_id: "project-1",
    task_id: "task-1",
    run_id: null,
    capture_id: "capture-1",
    kind: "intake",
    round_number: 1,
    previous_round_id: null,
    created_at: "2026-12-15T12:34:56.789Z",
    created_by: { kind: "user", id: "user-1" },
    summary: null,
    artifacts: [],
    status: "submitted",
    source_client: "extension",
    submitted_at: "2026-12-15T12:34:56.789Z",
    annotations: [],
    artifact_details: [],
    is_original: false,
    is_latest_proof: false,
    ...overrides,
  };
}

function compareView(overrides: Partial<VisualProofCompareView> = {}): VisualProofCompareView {
  const originalRound = round({
    id: "r1",
    kind: "intake",
    round_number: 1,
    summary: "Checkout button overlaps the footer.",
    is_original: true,
    annotations: ORIGINAL_ANNOTATIONS,
    artifact_details: [
      {
        kind: "screenshot",
        artifact_id: "artifact-original",
        sha256: "sha256:" + "a".repeat(64),
        filename: "original.png",
        mime: "image/png",
        size_bytes: 48213,
        width: 1440,
        height: 900,
        available: true,
      },
    ],
    artifacts: [
      {
        kind: "screenshot",
        artifact_id: "artifact-original",
        sha256: "sha256:" + "a".repeat(64),
      },
    ],
  });
  const proofRound = round({
    id: "r2",
    kind: "proof",
    round_number: 2,
    run_id: "run-1",
    previous_round_id: "r1",
    created_by: { kind: "worker", id: "worker-1" },
    summary: "Fixed footer padding and verified 1440px.",
    is_latest_proof: true,
    annotations: PROOF_ANNOTATIONS,
    artifact_details: [
      {
        kind: "screenshot",
        artifact_id: "artifact-proof",
        sha256: "sha256:" + "b".repeat(64),
        filename: "proof.png",
        mime: "image/png",
        size_bytes: 51234,
        width: 1440,
        height: 900,
        available: true,
      },
      {
        kind: "trace",
        artifact_id: "artifact-trace",
        sha256: "sha256:" + "c".repeat(64),
        filename: "trace.json",
        mime: "application/json",
        size_bytes: 1200,
        available: true,
      },
    ],
    artifacts: [
      {
        kind: "screenshot",
        artifact_id: "artifact-proof",
        sha256: "sha256:" + "b".repeat(64),
      },
      {
        kind: "trace",
        artifact_id: "artifact-trace",
        sha256: "sha256:" + "c".repeat(64),
      },
    ],
  });
  return {
    project_id: "project-1",
    task_id: "task-1",
    task: {
      id: "task-1",
      project_id: "project-1",
      title: "Checkout footer overlap",
      kind: "visual_task",
      status: "review",
      priority: 1,
      revision: 4,
    },
    original_round: originalRound,
    latest_proof_round: proofRound,
    rounds: [originalRound, proofRound],
    original_capture: {
      id: "capture-1",
      annotations: ORIGINAL_ANNOTATIONS,
    },
    original_annotations: ORIGINAL_ANNOTATIONS,
    proof_annotations: PROOF_ANNOTATIONS,
    annotation_diff: {
      original_count: 2,
      proof_count: 1,
      added_notes: ["Checked footer"],
      removed_notes: ["Spacing"],
      persisting_notes: [],
      truncated: false,
    },
    original_artifacts: originalRound.artifact_details,
    proof_artifacts: proofRound.artifact_details,
    confirmations: [],
    latest_confirmation: null,
    latest_run: { id: "run-1", status: "waiting_for_approval", attempt_number: 1 },
    verify: { passed: true, exit_code: 0, command: "cargo test", timed_out: false },
    review: { awaiting_human: true, reviewer_verdict: "approve" },
    latest_review_decision: null,
    needs_attention: ["proof_ready", "awaiting_human_review"],
    chain_valid: true,
    latest_proof_is_latest_round: true,
    latest_proof_confirmed: false,
    needs_confirmation: true,
    has_original: true,
    has_proof: true,
    proof_is_evidence_only: true,
    requires_explicit_review_decision: true,
    automerge_permitted: false,
    revision: 4,
    generated_at: "2026-12-15T13:00:00.000Z",
    ...overrides,
  };
}

describe("VisualProofCompare", () => {
  it("renders original vs latest proof with normalized overlay geometry, artifacts and gate status", () => {
    const onConfirm = vi.fn().mockResolvedValue(undefined);
    const { container } = render(
      <VisualProofCompare view={compareView()} onConfirm={onConfirm} />,
    );

    expect(screen.getByRole("heading", { name: "Visual proof comparison" })).toBeInTheDocument();
    expect(screen.getByText("Checkout footer overlap")).toBeInTheDocument();
    expect(
      screen.getByText(/Proof is evidence only\. Verify and review still decide merges\./),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Verify: Passed").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Review: Awaiting human review").length).toBeGreaterThan(0);
    expect(screen.getByText("proof_ready")).toBeInTheDocument();
    expect(screen.getByText("awaiting_human_review")).toBeInTheDocument();

    const originalPane = screen.getByTestId("original-pane");
    const proofPane = screen.getByTestId("proof-pane");
    expect(originalPane).toHaveClass("bg-panel", "border-subtle");
    expect(proofPane).toHaveClass("bg-panel", "border-subtle");
    expect(within(originalPane).getByText("Original intake")).toBeInTheDocument();
    expect(within(proofPane).getByText("Latest proof")).toBeInTheDocument();
    expect(within(proofPane).getByTestId("proof-image")).toHaveAttribute(
      "src",
      "/api/v1/artifacts/artifact-proof",
    );
    expect(within(originalPane).getByTestId("original-image")).toHaveAttribute(
      "src",
      "/api/v1/artifacts/artifact-original",
    );
    expect(within(originalPane).getByTestId("original-image")).toHaveClass("object-contain");
    expect(within(proofPane).getByRole("link", { name: /Download trace\.json/ })).toHaveAttribute(
      "href",
      "/api/v1/artifacts/artifact-trace",
    );

    const rect = container.querySelector(
      '[data-testid="original-overlay"] [data-annotation-id="a1"]',
    ) as HTMLElement;
    expect(rect).not.toBeNull();
    expect(rect.style.left).toBe("10%");
    expect(rect.style.top).toBe("20%");
    expect(rect.style.width).toBe("30%");
    expect(rect.style.height).toBe("40%");
    expect(rect).toHaveClass("absolute", "border-2");
    const pin = container.querySelector(
      '[data-testid="original-overlay"] [data-annotation-id="a2"]',
    ) as HTMLElement;
    expect(pin.style.left).toBe("50%");
    expect(pin.style.top).toBe("60%");
    expect(pin).toHaveTextContent("1");

    expect(
      screen.getByText(
        "Acknowledgement only — this does not approve a merge or change verify/review.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByTestId("confirm-proof-button")).toBeEnabled();
    expect(screen.queryByRole("button", { name: /merge/i })).not.toBeInTheDocument();
    expect(container.querySelector('[data-slot="visual-proof-compare"]')).toHaveClass(
      "bg-window",
      "border-subtle",
    );
  });

  it("toggles annotation overlay, switches rounds, supports slider mode and keyboard focus", async () => {
    const user = userEvent.setup();
    const { container } = render(
      <VisualProofCompare view={compareView()} onConfirm={vi.fn()} />,
    );

    expect(container.querySelector('[data-testid="original-overlay"]')).not.toBeNull();
    const toggle = screen.getByTestId("annotation-overlay-toggle");
    expect(toggle).toBeChecked();
    await user.click(toggle);
    expect(toggle).not.toBeChecked();
    expect(container.querySelector('[data-testid="original-overlay"]')).toBeNull();
    expect(container.querySelector('[data-testid="proof-overlay"]')).toBeNull();
    await user.click(toggle);
    expect(container.querySelector('[data-testid="original-overlay"]')).not.toBeNull();

    const select = screen.getByTestId("proof-round-select");
    expect(select).toHaveValue("r2");
    expect(screen.getByRole("option", { name: "Round 1 · intake" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Round 2 · proof" })).toBeInTheDocument();
    await user.selectOptions(select, "r1");
    expect(select).toHaveValue("r1");
    expect(screen.getByTestId("proof-pane")).toHaveTextContent(
      "Checkout button overlaps the footer.",
    );
    expect(screen.getByTestId("proof-pane")).toHaveTextContent("Selected round");

    await user.click(screen.getByRole("button", { name: "Slider" }));
    const proofLayer = screen.getByTestId("slider-proof-layer");
    expect(proofLayer.style.clipPath).toContain("50%)");
    const slider = screen.getByRole("slider", { name: "Overlay position" });
    expect(slider).toHaveValue("50");
    fireEvent.change(slider, { target: { value: "25" } });
    await waitFor(() => {
      expect(screen.getByTestId("slider-proof-layer").style.clipPath).toContain("25%)");
    });

    // Keyboard navigation focuses controls with semantic focus-visible rings.
    await user.tab();
    await user.tab();
    const focused = document.activeElement as HTMLElement;
    expect(focused).not.toBeNull();
    const confirmButton = screen.getByTestId("confirm-proof-button");
    expect(confirmButton.className).toContain("focus-visible:ring-focus-ring");
    toggle.focus();
    await user.keyboard(" ");
    expect(toggle).not.toBeChecked();
  });

  it("acknowledges proof without implying merge and handles errors", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn().mockResolvedValue(undefined);
    render(
      <VisualProofCompare
        view={compareView()}
        onConfirm={onConfirm}
        locale="cs"
      />,
    );
    expect(screen.getByRole("heading", { name: "Porovnání vizuálního důkazu" })).toBeInTheDocument();
    expect(screen.getByTestId("confirm-proof-button")).toHaveTextContent("Potvrdit důkaz");
    expect(
      screen.getByText(
        "Pouze potvrzení — neschvaluje sloučení a nemění ověření ani recenzi.",
      ),
    ).toBeInTheDocument();

    const note = screen.getByLabelText("Poznámka k potvrzení (volitelné)");
    await user.type(note, "Vypadá dobře");
    await user.click(screen.getByTestId("confirm-proof-button"));
    expect(onConfirm).toHaveBeenCalledWith("r2", "Vypadá dobře");
    await waitFor(() => {
      expect(screen.getByTestId("confirm-proof-button")).toBeDisabled();
      expect(screen.getByTestId("confirm-proof-button")).toHaveTextContent("Potvrzeno");
    });
  });

  it("shows confirm failure without marking the round acknowledged", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn().mockRejectedValue(new Error("offline"));
    render(<VisualProofCompare view={compareView()} onConfirm={onConfirm} locale="en" />);
    await user.click(screen.getByTestId("confirm-proof-button"));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(
        "Acknowledgement could not be saved. Try again.",
      );
    });
    expect(screen.getByTestId("confirm-proof-button")).toBeEnabled();
  });

  it("renders notes as plain text (no HTML/script execution) and escapes injected content", () => {
    const { container } = render(
      <VisualProofCompare view={compareView()} onConfirm={vi.fn()} />,
    );
    const notes = screen.getByTestId("notes-panel");
    expect(notes).toHaveTextContent("Move <script>window.__xss=1</script> button");
    expect(notes).toHaveTextContent("Spacing <img src=x onerror=alert(1)>");
    expect(notes).toHaveTextContent("Checked footer <script>alert('proof')</script>");
    expect(notes.querySelector("script")).toBeNull();
    expect(notes.querySelector("img")).toBeNull();
    expect(container.querySelector("script")).toBeNull();
    expect(container.innerHTML).not.toContain("onerror=alert(1)><");
    expect(notes).toHaveTextContent("Added notes");
    expect(notes).toHaveTextContent("Removed notes");
  });

  it("supports video proof, unavailable artifacts and empty/loading/error states", () => {
    const videoRound = {
      ...compareView().latest_proof_round!,
      artifact_details: [
        {
          kind: "video" as const,
          artifact_id: "artifact-video",
          sha256: "sha256:" + "d".repeat(64),
          filename: "proof.webm",
          mime: "video/webm",
          size_bytes: 1000,
          available: true,
        },
      ],
    };
    const videoView = compareView({
      rounds: [],
      proof_artifacts: videoRound.artifact_details,
      latest_proof_round: videoRound,
    });
    const { rerender, container } = render(
      <VisualProofCompare view={videoView} onConfirm={vi.fn()} />,
    );
    const video = screen.getByTestId("proof-video");
    expect(video.tagName.toLowerCase()).toBe("video");
    expect(video).toHaveAttribute("controls");
    expect(video.querySelector("source")).toHaveAttribute("src", "/api/v1/artifacts/artifact-video");

    const unavailableRound = {
      ...compareView().latest_proof_round!,
      artifact_details: [
        {
          kind: "screenshot" as const,
          artifact_id: "artifact-gone",
          sha256: "sha256:" + "e".repeat(64),
          filename: "gone.png",
          mime: "image/png",
          size_bytes: 100,
          available: false,
        },
      ],
    };
    const unavailable = compareView({
      rounds: [],
      proof_artifacts: unavailableRound.artifact_details,
      latest_proof_round: unavailableRound,
    });
    rerender(<VisualProofCompare view={unavailable} onConfirm={vi.fn()} />);
    expect(screen.getAllByText("Artifact unavailable (deleted or expired).").length).toBeGreaterThan(0);
    expect(container.querySelector('[data-testid="proof-image"]')).toBeNull();

    rerender(<VisualProofCompare view={null} loading />);
    expect(screen.getByRole("status")).toHaveTextContent("Loading visual proof…");
    const retry = vi.fn();
    rerender(
      <VisualProofCompare view={null} error="Server unavailable" onRetry={retry} />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Visual proof could not be loaded.");
    expect(screen.getByRole("alert")).toHaveTextContent("Server unavailable");

    rerender(
      <VisualProofCompare
        view={compareView({
          original_round: null,
          latest_proof_round: null,
          rounds: [],
          has_original: false,
          has_proof: false,
        })}
        onConfirm={vi.fn()}
      />,
    );
    expect(screen.getByText("No visual proof yet")).toBeInTheDocument();
  });

  it("loads compare data asynchronously and retries after failure", async () => {
    const view = compareView();
    const loadCompare = vi.fn().mockResolvedValue(view);
    render(<VisualProofCompare taskId="task-1" projectId="project-1" loadCompare={loadCompare} />);
    expect(screen.getByRole("status")).toHaveTextContent("Loading visual proof…");
    await waitFor(() => {
      expect(screen.getByText("Checkout footer overlap")).toBeInTheDocument();
    });
    expect(loadCompare).toHaveBeenCalledWith("task-1", "project-1");

    const secondView = compareView();
    secondView.task = { ...secondView.task, title: "Second visual task" };
    const failing = vi
      .fn()
      .mockRejectedValueOnce(new Error("boom"))
      .mockResolvedValueOnce(secondView);
    const user = userEvent.setup();
    render(<VisualProofCompare taskId="task-2" loadCompare={failing} />);
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent("Visual proof could not be loaded.");
    });
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => {
      expect(screen.getByText("Second visual task")).toBeInTheDocument();
    });
    expect(failing).toHaveBeenCalledTimes(2);
  });
});

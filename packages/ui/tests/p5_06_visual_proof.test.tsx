import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

function videoCompare() {
  const view = compareView();
  for (const [index, item] of view.rounds!.entries()) {
    item.artifact_details!.splice(0, 2, {
      ...item.artifact_details![0]!, kind: "video", mime: index ? "video/webm" : "video/mp4",
      width: undefined, height: undefined, size_bytes: 8 * 1024 * 1024,
    });
    const { artifact_id, sha256 } = item.artifact_details![0]!;
    item.artifacts = [{ kind: "video", artifact_id, sha256 }];
    item.annotations = [
      annotation({ id: "always" }),
      annotation({ id: "point", time: { at_ms: 1250 } }),
      annotation({ id: "range", time: { start_ms: 2000, end_ms: 3000 } }),
    ];
  }
  view.original_annotations = view.rounds![0]!.annotations!;
  view.original_capture!.media = { artifact_id: "artifact-original", mime: "video/mp4" };
  view.proof_annotations = view.rounds![1]!.annotations!;
  return view;
}

function metadata(video: HTMLElement, duration: number, event = "loadedmetadata") {
  Object.defineProperty(video, "duration", { configurable: true, value: duration });
  fireEvent(video, new Event(event));
}

describe("VisualProofCompare", () => {
  it.each(["video", "screenshot", "annotated_png", "contact_sheet"] as const)(
    "keeps historical proof times as text when another %s ref is missing from available details",
    kind => {
      const view = videoCompare();
      const older = view.latest_proof_round!;
      older.is_latest_proof = false;
      older.annotations![1]!.note = "Historical marker";
      older.artifacts.push({ kind, artifact_id: "gone", sha256: "sha256:" + "d".repeat(64) });
      const latest = round({ id: "latest", kind: "proof", round_number: 3, is_latest_proof: true });
      view.rounds!.push(latest);
      view.latest_proof_round = latest;
      view.original_round!.artifacts.push({ ...older.artifacts[1]!, kind: "annotated_png" });
      render(<VisualProofCompare view={view} selectedRoundId={older.id} />);
      for (const side of ["original", "proof"]) {
        const video = screen.getByTestId(`${side}-video`) as HTMLVideoElement;
        metadata(video, 5);
        for (const [seconds, shape] of [[1.25, "point"], [2.5, "range"]] as const) {
          video.currentTime = seconds;
          fireEvent.timeUpdate(video);
          const overlay = screen.getByTestId(`${side}-overlay`);
          expect(overlay.querySelector('[data-annotation-id="always"]')).toBeVisible();
          expect(Boolean(overlay.querySelector(`[data-annotation-id="${shape}"]`))).toBe(side === "original");
        }
      }
      const notes = screen.getByTestId("notes-panel");
      expect(notes).toHaveTextContent("Historical marker");
      expect(within(notes).getAllByText("time 1250 ms")).toHaveLength(2);
      expect(within(notes).getAllByText("2000–3000 ms")).toHaveLength(2);
      expect(within(notes).getAllByRole("button")).toHaveLength(2);
      expect(within(notes).getByRole("button", { name: /Original annotations: Go to time/ })).toBeEnabled();
    },
  );

  it("never moves proof timecodes to a replacement video on reorder, expiry or revision", () => {
    const view = videoCompare();
    const proof = view.latest_proof_round!;
    const first = proof.artifact_details![0]!;
    const second = { ...first, artifact_id: "second", sha256: "sha256:" + "e".repeat(64) };
    const trace = { ...first, kind: "trace" as const, artifact_id: "trace" };
    proof.artifacts.push(trace);
    const { rerender } = render(<VisualProofCompare view={view} />);
    function check(id: string, active: boolean) {
      const video = screen.getByTestId("proof-video") as HTMLVideoElement;
      expect(video.querySelector("source")).toHaveAttribute("src", `/api/v1/artifacts/${id}`);
      metadata(video, 5);
      video.currentTime = 1.25;
      fireEvent.seeked(video);
      expect(Boolean(screen.getByTestId("proof-overlay").querySelector('[data-annotation-id="point"]'))).toBe(active);
      expect(within(screen.getByTestId("notes-panel")).queryAllByRole("button")).toHaveLength(active ? 2 : 0);
    }
    check(first.artifact_id, true);
    proof.artifacts.push(second);
    proof.artifact_details = [first, { ...second, available: false }];
    rerender(<VisualProofCompare view={{ ...view }} />);
    check(first.artifact_id, false);
    proof.artifacts.reverse();
    proof.artifact_details = [second, first];
    rerender(<VisualProofCompare view={{ ...view }} />);
    check(second.artifact_id, false);
    proof.artifact_details = [{ ...first, available: false }, second];
    const revised = { ...view, revision: 5, task: { ...view.task, revision: 5 } };
    rerender(<VisualProofCompare view={revised} />);
    check(second.artifact_id, false);
    proof.artifact_details = [second];
    for (const refs of [[], [first], [{ ...second, sha256: first.sha256 }], [second]]) {
      proof.artifacts = refs;
      rerender(<VisualProofCompare view={{ ...revised }} />);
      check(second.artifact_id, refs[0] === second);
    }
  });

  it("only overlays a proof range covered by this player's decoded duration", () => {
    const view = videoCompare();
    render(<VisualProofCompare view={view} />);
    const video = screen.getByTestId("proof-video") as HTMLVideoElement;
    video.currentTime = 2.25;
    fireEvent.timeUpdate(video);
    const range = () => screen.getByTestId("proof-overlay").querySelector('[data-annotation-id="range"]');
    expect(range()).toBeNull();
    metadata(video, 3);
    expect(range()).toBeVisible();
    metadata(video, 2.5, "durationchange");
    expect(range()).toBeNull();
    expect(screen.getByTestId("notes-panel")).toHaveTextContent("2000–3000 ms");
  });

  it("removes old media and notes on the first commit and ignores late replies even after returning", async () => {
    let finish!: (view: VisualProofCompareView) => void;
    const pending = new Promise<VisualProofCompareView>(resolve => { finish = resolve; });
    const loadCompare = vi.fn().mockResolvedValueOnce(compareView()).mockReturnValueOnce(pending)
      .mockResolvedValueOnce(videoCompare());
    const commits: boolean[] = [];
    function Host({ taskId, projectId }: { taskId?: string; projectId: string }) {
      React.useLayoutEffect(() => {
        commits.push(Boolean(document.querySelector("img, video, [data-testid=notes-panel]")));
      });
      return <VisualProofCompare taskId={taskId} projectId={projectId} loadCompare={loadCompare} />;
    }
    const first = <Host taskId="task-1" projectId="project-1" />;
    const { rerender, container } = render(first);
    await screen.findByTestId("proof-image");
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "private draft" } });
    rerender(<Host taskId="task-2" projectId="project-2" />);
    expect(commits.at(-1)).toBe(false);
    expect(container).not.toHaveTextContent(/Checkout|Checked footer/);
    rerender(first);
    await screen.findByTestId("proof-video");
    expect(screen.getByRole("textbox")).toHaveValue("");
    await act(async () => finish(compareView()));
    expect(screen.getByTestId("proof-video")).toBeVisible();
    rerender(<Host projectId="project-1" />);
    expect(commits.at(-1)).toBe(false);
    expect(screen.getByText("No visual proof yet")).toBeVisible();
  });

  it("invalidates the same task on loader, base path, revision and project changes", async () => {
    const props = { taskId: "task-1", projectId: "project-1", revision: 4 };
    const loadCompare = vi.fn().mockResolvedValue(compareView());
    const { rerender } = render(<VisualProofCompare {...props} loadCompare={loadCompare} />);
    await screen.findByTestId("proof-image");
    const other = vi.fn().mockResolvedValue(compareView());
    const next = { ...props, loadCompare: other };
    for (const change of [{}, { apiBasePath: "/new" }, { apiBasePath: "/new", revision: 5 },
      { apiBasePath: "/new", projectId: "other" }]) {
      rerender(<VisualProofCompare {...next} {...change} />);
      expect(screen.queryByTestId("notes-panel")).toBeNull();
      if ("revision" in change || "projectId" in change) await screen.findByRole("alert");
      else await screen.findByTestId("proof-image");
    }
  });

  it("checks explicit views against supplied identity and never falls back to loaded data", async () => {
    const view = compareView();
    const loadCompare = vi.fn().mockResolvedValue(view);
    const { rerender } = render(<VisualProofCompare taskId="task-1" loadCompare={loadCompare} />);
    await screen.findByTestId("proof-image");
    for (const mismatch of [{ taskId: "other" }, { implementationTaskId: "other" },
      { projectId: "other" }, { revision: 3 }, { view: { ...view, task: { ...view.task, id: "other" } } }]) {
      rerender(<VisualProofCompare view={view} loadCompare={loadCompare} {...mismatch} />);
      expect(screen.queryByTestId("notes-panel")).toBeNull();
    }
    rerender(<VisualProofCompare view={view} />);
    expect(screen.getByTestId("notes-panel")).toBeVisible();
    expect(loadCompare).toHaveBeenCalledTimes(1);
  });

  it.each(["original", "proof"])("bounds seeks independently with the shorter %s video", short => {
    const view = videoCompare();
    for (const row of view.rounds!) row.annotations!.push(
      annotation({ id: "late", time: { at_ms: 15000 } }),
      annotation({ id: "over", time: { start_ms: 1000, end_ms: 5001 } }),
      annotation({ id: "reverse", time: { start_ms: 4000, end_ms: 1000 } }),
      annotation({ id: "mixed", time: { at_ms: 100, start_ms: 200, end_ms: 300 } }),
    );
    const props = { view, locale: "cs" as const, readOnly: true };
    const commits: number[] = [];
    function Host({ src }: { src: string }) {
      React.useLayoutEffect(() => {
        commits.push(screen.getByTestId("notes-panel").querySelectorAll("button").length);
      });
      return <VisualProofCompare {...props} artifactUrl={() => src} />;
    }
    const { rerender } = render(<Host src="blob:first" />);
    const notes = within(screen.getByTestId("notes-panel"));
    const small = screen.getByTestId(`${short}-video`);
    const large = screen.getByTestId(short === "proof" ? "original-video" : "proof-video");
    metadata(small, 5);
    metadata(large, 15);
    expect(notes.getAllByRole("button")).toHaveLength(6);
    expect(notes.getAllByText("čas 15000 ms")).toHaveLength(2);
    fireEvent.click(notes.getByRole("button", { name: /Přejít na čas 15000 ms/ }));
    expect(large).toHaveProperty("currentTime", 15);
    expect(small).toHaveProperty("currentTime", 0);
    metadata(large, 2.5, "durationchange");
    expect(notes.getAllByRole("button")).toHaveLength(3);
    metadata(small, Infinity, "durationchange");
    expect(notes.getAllByRole("button")).toHaveLength(1);
    rerender(<Host src="blob:second" />);
    expect(commits.at(-1)).toBe(0);
    metadata(large, 20);
    expect(notes.queryByRole("button")).toBeNull();
    metadata(screen.getByTestId("proof-video"), 5);
    expect(notes.getAllByRole("button")).toHaveLength(2);
    const proof = screen.getByTestId("proof-video");
    Object.defineProperty(proof, "duration", { value: 1 });
    fireEvent.click(notes.getByRole("button", { name: /1250 ms/ }));
    expect(proof).toHaveProperty("currentTime", 0);
  });
  it("never falls back to server transport or artifact URLs in read-only mode", () => {
    const fetcher = vi.fn().mockRejectedValue(new Error("unexpected network request"));
    const { container, rerender } = render(<VisualProofCompare readOnly taskId="task-1" fetcher={fetcher} />);
    expect(fetcher).not.toHaveBeenCalled();
    rerender(<VisualProofCompare readOnly view={videoCompare()} apiBasePath="blob:fake" />);
    expect(container.querySelector("video, source, a")).toBeNull();
  });

  it("plays only bounded, verified local videos and handles source and decoder errors", () => {
    const view = videoCompare();
    const props = { view, readOnly: true, locale: "cs" as const, artifactUrl: (id: string) => `blob:${id}` };
    const { container, rerender } = render(<VisualProofCompare {...props} />);
    expect(container.querySelector("a, [autoplay]")).toBeNull();
    expect(screen.getByRole("button", { name: "Posuvník" })).toBeDisabled();
    for (const side of ["original", "proof"]) {
      const video = screen.getByTestId(`${side}-video`);
      expect(video).toHaveAttribute("controls");
      expect(video).toHaveAttribute("preload", "metadata");
      expect(video).toHaveClass("h-auto", "w-full");
      expect(video.querySelector("source")).toHaveAttribute("src", `blob:artifact-${side}`);
      fireEvent.error(side === "proof" ? video.querySelector("source")! : video);
      expect(within(screen.getByTestId(`${side}-pane`)).getByRole("status")).toHaveTextContent("Video nelze přehrát");
      expect(screen.queryByTestId(`${side}-overlay`)).toBeNull();
    }
    expect(within(screen.getByTestId("notes-panel")).queryByRole("button")).toBeNull();
    for (const url of ["https://example.org/file", "data:video/mp4;base64,AA", "/video", "blob:", ""]) {
      rerender(<VisualProofCompare {...props} artifactUrl={() => url} />);
      expect(container.querySelector("video, source, a")).toBeNull();
    }
    for (const invalid of [{ size_bytes: 0 }, { size_bytes: -1 }, { size_bytes: 8388609 },
      { mime: "video/ogg" }, { available: false }]) {
      const invalidView = videoCompare();
      for (const item of invalidView.rounds!) Object.assign(item.artifact_details![0]!, invalid);
      const artifactUrl = vi.fn(() => "blob:invalid");
      rerender(<VisualProofCompare {...props} view={invalidView} artifactUrl={artifactUrl} />);
      expect(artifactUrl).not.toHaveBeenCalled();
      expect(container.querySelector("video, source, a")).toBeNull();
    }
  });

  it("seeks independently by keyboard, filters decoded frames and resets on round or blob changes", async () => {
    const user = userEvent.setup();
    const view = videoCompare();
    const props = { view, readOnly: true, artifactUrl: () => "blob:shared" };
    const { rerender } = render(<VisualProofCompare {...props} />);
    const video = screen.getByTestId("proof-video") as HTMLVideoElement;
    const original = screen.getByTestId("original-video") as HTMLVideoElement;
    const shapes = (side = "proof") => Array.from(
      screen.getByTestId(`${side}-overlay`).querySelectorAll("[data-annotation-id]"),
      el => el.getAttribute("data-annotation-id"),
    );
    expect(within(screen.getByTestId("notes-panel")).queryByRole("button")).toBeNull();
    metadata(video, 5);
    metadata(original, 5);
    expect(shapes()).toEqual(["always"]);
    screen.getAllByRole("button", { name: /time 1250 ms/ })[1]!.focus();
    await user.keyboard("{Enter}");
    expect(video.currentTime).toBe(1.25);
    video.currentTime = 1.217;
    fireEvent.seeked(video);
    expect(shapes()).toEqual(["always", "point"]);
    expect(shapes("original")).toEqual(["always"]);
    await user.click(screen.getAllByRole("button", { name: /2000–3000 ms/ })[0]!);
    expect(original.currentTime).toBe(2);
    fireEvent.seeked(original);
    expect(shapes("original")).toEqual(["always", "range"]);
    for (const t of [1.8, 2, 3, 3.001]) {
      video.currentTime = t;
      fireEvent.timeUpdate(video);
      expect(shapes()).toEqual(t >= 2 && t <= 3 ? ["always", "range"] : ["always"]);
    }
    await user.selectOptions(screen.getByTestId("proof-round-select"), "r1");
    const next = screen.getByTestId("proof-video") as HTMLVideoElement;
    expect(next).not.toBe(video);
    expect(next.currentTime).toBe(0);
    expect(shapes()).toEqual(["always"]);
    rerender(<VisualProofCompare {...props} artifactUrl={() => ""} />);
    expect(screen.queryByTestId("proof-video")).toBeNull();
    expect(within(screen.getByTestId("notes-panel")).queryByRole("button")).toBeNull();
    rerender(<VisualProofCompare {...props} />);
    expect(screen.getByTestId("original-video")).toHaveProperty("currentTime", 0);
    expect(shapes("original")).toEqual(["always"]);
  });

  it("pauses detached video on a round change, decoder error or close", async () => {
    const props = { view: videoCompare(), readOnly: true, artifactUrl: (id: string) => `blob:${id}` };
    const { unmount } = render(<VisualProofCompare {...props} />);
    function playing(side: string) {
      const video = screen.getByTestId(`${side}-video`) as HTMLVideoElement;
      const pause = vi.spyOn(video, "pause").mockImplementation(() => {});
      Object.defineProperty(video, "paused", { value: false });
      return { video, pause };
    }
    const original = playing("original");
    const proof = playing("proof");
    await userEvent.setup().selectOptions(screen.getByTestId("proof-round-select"), "r1");
    expect(proof.pause).toHaveBeenCalledTimes(1);
    expect(original.pause).not.toHaveBeenCalled();
    const next = playing("proof");
    fireEvent.error(next.video.querySelector("source")!);
    expect(next.pause).toHaveBeenCalledTimes(1);
    unmount();
    expect(original.pause).toHaveBeenCalledTimes(1);
    expect(proof.pause).toHaveBeenCalledTimes(1);
  });

  it("waits for the controlled selection and limits the diff and acknowledgement to the latest proof", async () => {
    const view = compareView();
    const props = { view, onRoundChange: vi.fn(), onConfirm: vi.fn() };
    const { rerender } = render(<VisualProofCompare {...props} selectedRoundId="r2" />);
    const select = screen.getByRole("combobox", { name: "Round history" });
    await userEvent.setup().selectOptions(select, "r1");
    expect(props.onRoundChange).toHaveBeenCalledExactlyOnceWith("r1");
    expect(select).toHaveValue("r2");
    expect(screen.getByTestId("notes-panel")).toHaveTextContent("Added notes");
    rerender(<VisualProofCompare {...props} selectedRoundId="r1" />);
    expect(select).toHaveValue("r1");
    expect(screen.getByTestId("proof-pane")).toHaveTextContent("Selected round");
    expect(screen.getByTestId("notes-panel")).not.toHaveTextContent(/Annotation diff|Added notes|Checked footer/);
    expect(screen.getByTestId("confirm-proof-button")).toBeDisabled();
  });

  it("does not substitute intake or revision when no proof exists", () => {
    const view = compareView({ latest_proof_round: null, has_proof: false });
    view.rounds = [view.original_round!, round({ id: "rev", kind: "revision" })];
    render(<VisualProofCompare view={view} selectedRoundId="rev" />);
    expect(screen.getByTestId("proof-pane")).toHaveTextContent("No proof round");
    expect(screen.queryByTestId("proof-image")).toBeNull();
    expect(screen.getByTestId("notes-panel")).not.toHaveTextContent(/Annotation diff|Checked footer/);
    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("keeps earlier acknowledgement and gates in read-only mode with local images only", () => {
    const view = compareView({ latest_confirmation: {
      task_id: "task-1", project_id: "project-1", round_id: "previous",
      actor_account_id: "user", note: "Dřívější potvrzení", acknowledgement_only: true,
      created_at: "2026-12-15T12:34:56.789Z",
    } });
    const props = { view, readOnly: true, onConfirm: vi.fn(), locale: "cs" as const };
    const { container, rerender } = render(<VisualProofCompare {...props} artifactUrl={id => `blob:${id}`} />);
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByTestId("confirm-proof-button")).toBeNull();
    const status = screen.getByTestId("proof-status-panel");
    expect(status).toHaveTextContent("Dřívější potvrzení");
    expect(status).toHaveTextContent("Pouze potvrzení");
    expect(status).toHaveTextContent("výslovné rozhodnutí recenze");
    expect(status).toHaveTextContent("automatické sloučení");
    expect(screen.getByTestId("proof-image")).toHaveAttribute("src", "blob:artifact-proof");
    expect(container.querySelector("a")).toBeNull();
    rerender(<VisualProofCompare {...props} artifactUrl={() => "https://example.org/unverified"} />);
    expect(container.querySelector("img, a, video")).toBeNull();
    rerender(<VisualProofCompare view={view} artifactUrl={id => id === "artifact-trace" ? "" : `blob:${id}`} />);
    expect(container.querySelector("a")).toBeNull();
  });

  it("prefers an available screenshot and announces pending media until loading ends", () => {
    const view = compareView();
    const photo = view.proof_artifacts![0]!;
    view.proof_artifacts!.unshift({ ...photo, kind: "video", artifact_id: "video", available: false });
    const artifactUrl = vi.fn((id: string) => `blob:${id}`);
    const props = { readOnly: true, artifactUrl, locale: "cs" as const };
    const { rerender } = render(<VisualProofCompare {...props} view={view} />);
    expect(screen.getByTestId("proof-image")).toHaveAttribute("src", "blob:artifact-proof");
    expect(artifactUrl).not.toHaveBeenCalledWith("video");
    photo.available = false;
    rerender(<VisualProofCompare {...props} view={{ ...view }} mediaLoading />);
    const pane = screen.getByTestId("proof-pane");
    expect(within(pane).getByRole("status")).toHaveTextContent("Načítání");
    expect(pane).not.toHaveTextContent("není dostupný");
    rerender(<VisualProofCompare {...props} view={{ ...view }} />);
    expect(within(pane).getByRole("status")).toHaveTextContent("není dostupný");
    expect(screen.getByRole("button", { name: "Posuvník" })).toBeDisabled();
  });

  it("stacks narrow panels and clips only the aligned image and annotations", async () => {
    const { container } = render(<VisualProofCompare view={compareView()} />);
    expect(container.firstElementChild).toHaveClass("@container");
    expect(screen.getByTestId("proof-pane").parentElement).toHaveClass("@2xl:grid-cols-2");
    await userEvent.setup().click(screen.getByRole("button", { name: "Slider" }));
    for (const side of ["original", "proof"]) {
      const layer = screen.getByTestId(`slider-${side}-layer`);
      expect(layer).toHaveClass("col-start-1", "row-start-1");
      expect(layer.querySelector("a, header, button, video")).toBeNull();
      expect(within(layer).getByTestId(`${side}-image`)).toHaveClass("w-full", "h-auto");
      expect(within(layer).getByTestId(`${side}-overlay`)).toBeInTheDocument();
    }
  });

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
    secondView.task_id = "task-2";
    secondView.task = { ...secondView.task, id: "task-2", title: "Second visual task" };
    for (const row of secondView.rounds!) row.task_id = "task-2";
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

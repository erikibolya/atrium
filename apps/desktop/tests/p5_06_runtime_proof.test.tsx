import { createHash, webcrypto } from "node:crypto";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { settleWorkspaceImports } from "./helpers/workspace";
import { App } from "../src/app/App";
import type { ApiResponse, ProxyRequest } from "../src/lib/runtime/types";
import { defaultAnnotationStyle } from "../src/modules/capture/annotation-state";
import {
  makeHandoff, makeImportedTask, makeStudy, STUDIO_IMPL_TASK_ID as task,
  STUDIO_STUDY_ID as study, STUDIO_TASK_ID as backingTask, STUDIO_VARIANT_A_ID,
} from "./p6_04_fakes";
import {
  createRuntimeForTest, makeRuntimeServer, RUNTIME_PROJECT_ID as project,
  RUNTIME_PROJECT_ID_2 as other, RUNTIME_TIME as time,
} from "./p6_05_runtime_fakes";

const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64",
);
const digest = `sha256:${createHash("sha256").update(png).digest("hex")}`;
const id = (n: number) => `0193b7a2-5c1e-7f30-9a44-2b8f1c6d${String(n).padStart(4, "0")}`;
const comparePath = `/api/v1/tasks/${task}/visual-proof`;
const preview = (n: number) => `/api/v1/artifacts/${id(100 + n)}/preview`;
const json = (body: unknown, status = 200): ApiResponse => ({ body: JSON.stringify(body), status });
const initialUrl = window.location.href;

function snapshot(count = 3) {
  const rounds = Array.from({ length: count }, (_, i) => {
    const ref = { kind: "screenshot", artifact_id: id(101 + i), sha256: digest };
    const annotation = {
      id: id(201 + i), type: "rectangle", style: defaultAnnotationStyle(),
      x: 0.1, y: 0.2, width: 0.3, height: 0.4,
      note: ["Original <script> text", "Earlier observation", "Button moved"][i],
    };
    return {
      schema_version: 1, id: id(i + 1), capture_id: id(90), project_id: project, task_id: task,
      run_id: i ? id(300 + i) : null, status: "submitted", kind: i ? "proof" : "intake",
      is_original: !i, is_latest_proof: i > 0 && i === count - 1, round_number: i + 1,
      previous_round_id: i ? id(i) : null, created_at: time, created_by: { id: id(80), kind: "user" },
      artifacts: [ref], annotations: [annotation], artifact_details: [{
        ...ref, available: true, filename: `proof-${i + 1}.png`,
        size_bytes: png.length, width: 1, height: 1, mime: "image/png",
      }],
    };
  });
  const first = rounds[0];
  const last = count > 1 ? rounds.at(-1) : undefined;
  return {
    project_id: project, task_id: task, task: makeImportedTask({ project_id: project }),
    revision: 1, generated_at: time, chain_valid: true, has_original: !!first, has_proof: !!last,
    proof_is_evidence_only: true, requires_explicit_review_decision: true, automerge_permitted: false,
    latest_proof_confirmed: false, needs_confirmation: !!last, latest_proof_is_latest_round: !!last,
    original_round: first, latest_proof_round: last, rounds,
    original_capture: first ? { id: first.capture_id, project_id: project, task_id: task } : undefined,
    original_annotations: first?.annotations ?? [], proof_annotations: last?.annotations ?? [],
    original_artifacts: first?.artifact_details ?? [], proof_artifacts: last?.artifact_details ?? [],
    annotation_diff: { original_count: first ? 1 : 0, proof_count: last ? 1 : 0,
      added_notes: [], removed_notes: [], persisting_notes: [], truncated: false },
    latest_run: { id: id(302), project_id: project, task_id: task, attempt_number: 1, status: "running" },
    verify: { passed: false, exit_code: 1 }, review: { awaiting_human: true },
  };
}

function setup(locale: "en" | "cs" = "en") {
  vi.stubGlobal("crypto", webcrypto);
  const create = vi.fn((_blob: Blob) => `blob:proof-${++sequence}`);
  const revoke = vi.fn();
  let sequence = 0;
  vi.stubGlobal("URL", Object.assign(class extends URL {}, { createObjectURL: create, revokeObjectURL: revoke }));
  const server = makeRuntimeServer({ preferencesLocale: locale });
  const { fake, runtime } = createRuntimeForTest({ server, locale });
  const handoff = makeHandoff({ implementation_task: makeImportedTask({ project_id: project }) },
    { project_id: project });
  const state = {
    handoff: true, view: snapshot(), proofStatus: 200, binary: png, descriptorProject: project,
    mediaStatus: 200,
    videos: new Map<string, {
      metadata: Record<string, unknown>; bytes: Buffer; type: string;
      metadataStatus?: number; holdMetadata?: Promise<void>;
    }>(),
    holdCompare: undefined as Promise<void> | undefined,
    hold: undefined as Promise<void> | undefined,
  };
  server.designStudies.set(study, { ...makeStudy({
    project_id: project, task_id: backingTask, state: "approved", status: "approved",
    selected_variant_id: STUDIO_VARIANT_A_ID,
  }) });
  const requests: ProxyRequest[] = [];
  vi.spyOn(fake.bridge, "apiRequest").mockImplementation(async (_profile, req) => {
    requests.push(req);
    if (req.path.endsWith("/decision-handoff")) return state.handoff ? json(handoff) : server.handler(req);
    const path = req.path.split("?")[0];
    if (path === `/api/v1/tasks/${task}`) return json(handoff.implementation_task);
    const page = { items: [], has_more: false, next_cursor: null };
    if (path === `/api/v1/tasks/${task}/feedback`) return json({
      project_id: project, task_id: task, task_revision: 1, decisions: page,
    });
    if (path === `/api/v1/projects/${project}/tasks`) return json({ ...page, items: [handoff.implementation_task] });
    if (path?.endsWith("/runs") || path?.endsWith("/comments") || path?.endsWith("/artifacts") ||
      path?.endsWith("/deployments")) return json(page);
    if (req.path === comparePath) {
      const response = json(state.view, state.proofStatus);
      if (state.holdCompare) await state.holdCompare;
      return response;
    }
    const raw = /^\/api\/v1\/artifacts\/([^/]+)(\/metadata)?$/.exec(req.path);
    const item = raw && state.videos.get(raw[1]!);
    if (item) {
      if (raw[2]) {
        await item.holdMetadata;
        return json(item.metadata, item.metadataStatus);
      }
      if (state.hold) await state.hold;
      return { status: state.mediaStatus, body: "", content_type: item.type, body_base64: item.bytes.toString("base64") };
    }
    const match = /^\/api\/v1\/artifacts\/([^/]+)\/preview(\/descriptor)?$/.exec(req.path);
    if (!match) return server.handler(req);
    if (match[2]) return json({
      artifact_id: match[1], project_id: state.descriptorProject, state: "available",
      sha256: digest, mime: "image/png", size_bytes: png.length, preview_url: "https://invalid.example/private",
    });
    if (state.hold) await state.hold;
    return { status: state.mediaStatus, body: "", content_type: "image/png", preview_state: "available",
      body_base64: state.binary.toString("base64") };
  });
  window.history.replaceState(null, "", `?project_id=${project}&study_id=${study}`);
  const user = userEvent.setup();
  const view = render(<App runtime={runtime} initialSettings={fake.state.settings} initialLabel="studio" locale={locale} />);
  const proofTab = async () => {
    await settleWorkspaceImports();
    return screen.findByRole("tab", { name: locale === "cs" ? "Důkaz" : "Proof" });
  };
  const open = async () => user.click(await proofTab());
  return { ...view, user, proofTab, open, handoff, state, requests, create, revoke, fake };
}

// Compact container headers for the bridge tests. The browser test uses two
// actual VP8 recordings served by the Rust fixture.
function videoCase(locale: "en" | "cs" = "en", mime = "video/webm", override?: Buffer) {
  const app = setup(locale);
  const { view, videos } = app.state;
  const media = { width: 320, height: 180, duration_ms: 1000 };
  for (const index of [0, 2]) {
    const row = view.rounds[index]!;
    const file = row.artifact_details[0]!;
    const bytes = override ?? Buffer.from(mime === "video/webm"
      ? "1a45dfa3874282847765626d18538067ff1f43b67580"
      : "000000186674797069736f6d0000020069736f6d6d703432000000086d6f6f76000000096d64617400", "hex");
    const sha256 = `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
    Object.assign(row.artifacts[0]!, { sha256, kind: "video" });
    Object.assign(file, { ...row.artifacts[0], mime, filename: `video-${index}`, size_bytes: bytes.length, width: 320, height: 180 });
    Object.assign(row.annotations[0]!, { time: { at_ms: 500 } });
    if (index) row.created_by = { kind: "worker", id: id(82) };
    else {
      Object.assign(view.original_capture!, {
        kind: "video", status: "submitted", created_by: row.created_by, round_id: row.id,
        media: { ...media, artifact_id: file.artifact_id, mime, size_bytes: bytes.length, sha256 },
      });
      Reflect.deleteProperty(file, "width");
      Reflect.deleteProperty(file, "height");
    }
    videos.set(file.artifact_id, {
      type: mime, bytes, metadata: {
        id: file.artifact_id, project_id: project, task_id: task, filename: file.filename,
        mime, size_bytes: bytes.length, sha256, active_content: false,
        ...(index ? {
          kind: "video", source: "worker", worker_id: row.created_by.id, worker_command_id: id(81),
          run_id: row.run_id, metadata: { media: { ...media } },
        } : { kind: "capture_media", source: "upload", uploaded_by: row.created_by.id, metadata: {} }),
      },
    });
  }
  return { ...app, original: videos.get(id(101))!, proof: videos.get(id(103))! };
}

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", initialUrl);
  localStorage.clear();
  sessionStorage.clear();
});

it("restores the implementation handoff through the desktop bridge and reads only the visible proof", async () => {
  const { user, proofTab, open, requests, create, revoke, unmount } = setup();
  await proofTab();
  expect(requests.some(r => r.path.endsWith("/visual-proof"))).toBe(false);
  await open();
  const original = await screen.findByTestId("original-image");
  const proof = await screen.findByTestId("proof-image");
  expect(original.getAttribute("src")).toMatch(/^blob:proof-/);
  expect(proof.getAttribute("src")).toMatch(/^blob:proof-/);
  const old = proof.getAttribute("src");
  expect(requests.filter(r => r.path.endsWith("/visual-proof"))).toEqual([{ method: "GET", path: comparePath }]);
  expect(requests.filter(r => r.response_binary).map(r => r.path).sort()).toEqual([preview(1), preview(3)]);
  expect(create).toHaveBeenCalledTimes(2);
  expect(screen.getByText("Original <script> text")).toBeVisible();
  expect(screen.getByText("Button moved")).toBeVisible();
  expect(screen.getByTestId("proof-status-panel")).toHaveTextContent("Verify: Failed");
  expect(screen.queryByTestId("confirm-proof-button")).toBeNull();
  expect(screen.getByTestId("original-pane").querySelector("a")).toBeNull();
  await user.selectOptions(screen.getByRole("combobox", { name: "Round history" }), id(2));
  expect(await screen.findByText("Earlier observation")).toBeVisible();
  expect(screen.queryByText("Button moved")).toBeNull();
  await waitFor(() => expect(revoke).toHaveBeenCalledWith(old));
  await screen.findByTestId("proof-image");
  expect(requests.filter(r => r.response_binary).map(r => r.path).sort()).toEqual([preview(1), preview(2), preview(3)]);
  const expand = screen.getByRole("button", { name: "Expand comparison" });
  await user.click(expand);
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByTestId("proof-round-select")).toHaveValue(id(2));
  await user.click(dialog.getByRole("button", { name: "Slider" }));
  expect(dialog.getByRole("slider")).toBeVisible();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(expand).toHaveFocus());
  expect(create).toHaveBeenCalledTimes(3);
  unmount();
  expect(revoke.mock.calls.map(([url]) => url).sort()).toEqual(["blob:proof-1", "blob:proof-2", "blob:proof-3"]);
});

it("does not mistake the Design backing task for an implementation task", async () => {
  const { state, open, requests } = setup("cs");
  state.handoff = false;
  await open();
  expect(await screen.findByText(/Studie zatím nemá implementační úkol/)).toBeVisible();
  expect(requests.some(r => r.path.endsWith("/visual-proof"))).toBe(false);
});

it.each(["project", "missing task link", "study", "variant", "task link", "backing task"])(
  "refuses an ambiguous or cross-project handoff (%s) before requesting its evidence", async field => {
  const { open, handoff, requests } = setup();
  if (field === "project") handoff.implementation_task.project_id = other;
  if (field === "missing task link") Reflect.deleteProperty(handoff.handoff, "implementation_task_id");
  if (field === "study") handoff.handoff.study_id = other;
  if (field === "variant") handoff.handoff.variant_id = other;
  if (field === "task link") handoff.handoff.implementation_task_id = other;
  if (field === "backing task") handoff.handoff.implementation_task_id = handoff.implementation_task.id = backingTask;
  await open();
  expect(await screen.findByText(/Could not verify the linked implementation task/)).toBeVisible();
  expect(requests.some(r => r.path.endsWith("/visual-proof"))).toBe(false);
});

it("distinguishes no intake from a pending proof without writing to the task", async () => {
  const { state, open, requests, user } = setup();
  state.view = snapshot(0);
  await open();
  expect(await screen.findByText("This task has no original capture yet.")).toBeVisible();
  expect(screen.getByRole("button", { name: "Open task" })).toBeVisible();
  state.view = snapshot(1);
  await user.click(screen.getByRole("button", { name: "Refresh evidence" }));
  expect(await screen.findByText("No proof round has been submitted yet.")).toBeVisible();
  await screen.findByTestId("original-image");
  expect(screen.queryByTestId("proof-image")).toBeNull();
  expect(requests.some(r => r.method !== "GET" && /tasks|captures|rounds/.test(r.path))).toBe(false);
});

it("opens the implementation in Hub, requests proof only on demand and releases it on collapse", async () => {
  const { open, user, requests, revoke } = setup();
  await open();
  await screen.findByTestId("proof-image");
  await user.click(screen.getByRole("button", { name: "Open task" }));
  const show = await screen.findByRole("button", { name: "Show visual proof" });
  expect(show).toHaveAttribute("aria-expanded", "false");
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(1);
  expect(screen.queryByText("Button moved")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(2);
  await user.click(show);
  expect(await screen.findByTestId("proof-image")).toBeVisible();
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
  expect(screen.getByText("Button moved")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Hide visual proof" }));
  expect(screen.queryByText("Button moved")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(4);
});

it.each(["task", "project", "proof", "artifact", "capture", "decision", "gate", "chain", "run", "verify", "style", "link",
  "annotation count", "task kind", "revision", "conflicting metadata"])(
  "rejects a mismatched %s in the comparison before requesting media", async field => {
    const { state, open, requests, handoff } = setup();
    const view = state.view;
    if (field === "task") view.task.id = backingTask;
    if (field === "project") view.project_id = other;
    if (field === "proof") view.rounds[1]!.task_id = other;
    if (field === "artifact") view.proof_artifacts[0]!.sha256 = `sha256:${"a".repeat(64)}`;
    if (field === "capture") view.original_capture!.project_id = other;
    if (field === "decision") Object.assign(view, { latest_confirmation: { task_id: other } });
    if (field === "gate") view.automerge_permitted = true;
    if (field === "chain") view.chain_valid = false;
    if (field === "run") view.latest_run.task_id = backingTask;
    if (field === "verify") view.verify.passed = true;
    if (field === "style") view.rounds[1]!.annotations[0]!.style.color = "url(https://invalid.example/)";
    if (field === "link") view.rounds[1]!.previous_round_id = id(3);
    if (field === "annotation count") view.annotation_diff.original_count = 0;
    if (field === "task kind") view.task.kind = "visual_task";
    if (field === "revision") handoff.implementation_task.revision++;
    if (field === "conflicting metadata") {
      const duplicate = view.rounds[1]!;
      duplicate.artifacts[0]!.artifact_id = duplicate.artifact_details[0]!.artifact_id = id(101);
      duplicate.artifact_details[0]!.size_bytes++;
    }
    await open();
    expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
    expect(screen.queryByText("Button moved")).toBeNull();
    expect(requests.some(r => r.path.includes("/artifacts/"))).toBe(false);
  },
);

it.each(["digest", "descriptor"])("withholds unverified media on %s mismatch", async mode => {
  const { state, open, create, requests } = setup();
  if (mode === "digest") {
    state.binary = Buffer.from(png);
    state.binary[45] = state.binary[45]! ^ 1;
  } else state.descriptorProject = other;
  await open();
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable"));
  expect(screen.queryByTestId("original-image")).toBeNull();
  expect(create).not.toHaveBeenCalled();
  expect(requests.filter(r => r.response_binary)).toHaveLength(mode === "descriptor" ? 0 : 2);
});

it("drops a late preview after leaving Proof and clears all notes on loss of access", async () => {
  const { state, user, open, requests, create } = setup();
  let release!: () => void;
  state.hold = new Promise<void>(resolve => { release = resolve; });
  await open();
  await waitFor(() => expect(requests.filter(r => r.response_binary)).toHaveLength(2));
  await user.click(screen.getByRole("tab", { name: "Brief" }));
  await act(async () => release());
  state.proofStatus = 403;
  await open();
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(screen.queryByText("Original <script> text")).toBeNull();
  expect(create).not.toHaveBeenCalled();
  state.proofStatus = 200;
  await user.click(within(screen.getByRole("alert")).getByRole("button", { name: "Retry" }));
  await screen.findByTestId("original-image");
});

it("clears the open comparison on project changes, including in-flight binary requests", async () => {
  const { open, user, state, requests, create, revoke } = setup();
  await open();
  await screen.findByTestId("proof-image");
  let release!: () => void;
  state.hold = new Promise<void>(resolve => { release = resolve; });
  await user.selectOptions(screen.getByRole("combobox", { name: "Round history" }), id(2));
  await waitFor(() => expect(requests.some(r => r.path === preview(2))).toBe(true));
  await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
  await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
  await act(async () => release());
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(screen.queryByTestId("original-image")).toBeNull();
  expect(create).toHaveBeenCalledTimes(2);
  expect(revoke).toHaveBeenCalledTimes(2);
});

it("closes a private expanded comparison on account revocation", async () => {
  const { open, user, fake, revoke } = setup();
  await open();
  await screen.findByTestId("proof-image");
  await user.click(screen.getByRole("button", { name: "Expand comparison" }));
  await act(async () => fake.emit("atrium://auth-revoked", { profile_id: "profile-b" }));
  expect(within(screen.getByRole("dialog")).getByTestId("proof-image")).toBeVisible();
  fake.state.credentials.delete("profile-test");
  await act(async () => fake.emit("atrium://auth-revoked", { profile_id: "profile-test" }));
  await screen.findByRole("heading", { name: "Sign in to Atrium" });
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(2);
});

it("rechecks read permission on window focus and discards stale images immediately", async () => {
  const { open, state, revoke, requests } = setup();
  await open();
  await screen.findByTestId("proof-image");
  state.proofStatus = 403;
  fireEvent.focus(window);
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(2);
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
});

it.each(["403", "404", "project", "revision", "notes", "offline"])(
  "withdraws the comparison when a denied history preview cannot be reauthorized (%s)", async reason => {
    const { open, state, user, revoke, requests } = setup();
    await open();
    await screen.findByTestId("original-image");
    await screen.findByTestId("proof-image");
    state.mediaStatus = reason === "403" ? 403 : 404;
    if (reason === "403" || reason === "404") state.proofStatus = Number(reason);
    if (reason === "offline") state.proofStatus = 503;
    if (reason === "project") state.view.project_id = other;
    if (reason === "revision") state.view.revision = state.view.task.revision = 2;
    if (reason === "notes") state.view.rounds[1]!.annotations[0]!.note = "Changed";
    await user.selectOptions(screen.getByTestId("proof-round-select"), id(2));
    await waitFor(() => expect(requests.filter(r => r.path === comparePath)).toHaveLength(2));
    expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
    expect(screen.queryByTestId("notes-panel")).toBeNull();
    expect(screen.queryByTestId("original-image")).toBeNull();
    expect(revoke.mock.calls.map(([url]) => url).sort()).toEqual(["blob:proof-1", "blob:proof-2"]);
  },
);

it("keeps the original blob after a file-only denial with a fresh generation timestamp", async () => {
  const { open, state, requests, user, revoke } = setup();
  await open();
  const src = (await screen.findByTestId("original-image")).getAttribute("src");
  await screen.findByTestId("proof-image");
  state.view.generated_at = new Date(Date.parse(time) + 1000).toISOString();
  state.mediaStatus = 404;
  await user.selectOptions(screen.getByTestId("proof-round-select"), id(2));
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable"));
  expect(screen.getByText("Earlier observation")).toBeVisible();
  expect(screen.getByTestId("original-image")).toHaveAttribute("src", src);
  expect(revoke).not.toHaveBeenCalledWith(src);
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
  expect(requests.filter(r => r.response_binary)).toHaveLength(3);
});

it("shares a pending access check and ignores its denial after a fresh opening", async () => {
  const { open, state, requests, create } = setup();
  let releaseMedia!: () => void;
  state.hold = new Promise(resolve => { releaseMedia = resolve; });
  await open();
  await waitFor(() => expect(requests.filter(r => r.response_binary)).toHaveLength(2));
  state.mediaStatus = 404;
  state.proofStatus = 403;
  let releaseCheck!: () => void;
  state.holdCompare = new Promise(resolve => { releaseCheck = resolve; });
  await act(async () => releaseMedia());
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  state.holdCompare = undefined;
  state.mediaStatus = state.proofStatus = 200;
  // Keep the old 403 pending until both fresh previews have passed verification.
  await act(async () => { fireEvent.focus(window); });
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(3);
  expect(requests.filter(r => r.response_binary).map(r => r.path).sort())
    .toEqual([preview(1), preview(1), preview(3), preview(3)]);
  const original = await screen.findByTestId("original-image");
  const proof = await screen.findByTestId("proof-image");
  await act(async () => releaseCheck());
  expect(original).toBeVisible();
  expect(proof).toBeVisible();
  expect(screen.getByText("Button moved")).toBeVisible();
  expect(create).toHaveBeenCalledTimes(2);
});

it("treats a blocked preview as a per-file restriction but clears the view after session expiry", async () => {
  const { open, state, user, create, requests } = setup();
  state.mediaStatus = 403;
  await open();
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable"));
  expect(screen.getByText("Button moved")).toBeVisible();
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
  expect(requests.filter(r => r.response_binary)).toHaveLength(2);
  state.mediaStatus = 401;
  await user.click(screen.getByRole("button", { name: "Refresh evidence" }));
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(create).not.toHaveBeenCalled();
});

it("withdraws a failed image and its overlay from the slider, with a working refresh", async () => {
  const { open, user, revoke } = setup();
  await open();
  await screen.findByTestId("proof-image");
  await user.click(screen.getByRole("button", { name: "Slider" }));
  const picture = screen.getByTestId("proof-image");
  const broken = picture.getAttribute("src");
  fireEvent.error(picture);
  expect(screen.queryByTestId("proof-image")).toBeNull();
  expect(screen.queryByTestId("proof-overlay")).toBeNull();
  expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable");
  expect(screen.getByTestId("original-image")).toBeVisible();
  expect(revoke).toHaveBeenCalledWith(broken);
  await user.click(screen.getByRole("button", { name: "Refresh evidence" }));
  expect((await screen.findByTestId("proof-image")).getAttribute("src")).not.toBe(broken);
  expect(revoke.mock.calls.filter(([url]) => url === broken)).toHaveLength(1);
});

it.each(["video/webm", "video/mp4"])("binds %s playback to both authorized rounds, then releases the selected video", async mime => {
  const { open, create, requests, user, revoke, unmount } = videoCase("en", mime);
  await open();
  const original = await screen.findByTestId("original-video");
  const proof = await screen.findByTestId("proof-video");
  expect(create.mock.calls.map(([blob]) => blob.type)).toEqual([mime, mime]);
  expect(original).toHaveAttribute("controls");
  expect(proof).toHaveAttribute("preload", "metadata");
  expect(proof).not.toHaveAttribute("autoplay");
  const url = proof.querySelector("source")!.src;
  expect(url).toMatch(/^blob:proof-/);
  expect(screen.getByRole("button", { name: "Slider" })).toBeDisabled();
  const media = requests.filter(r => r.path.includes("/artifacts/"));
  expect(media).toHaveLength(4);
  for (const n of [101, 103]) {
    const path = `/api/v1/artifacts/${id(n)}`;
    expect(media.filter(r => r.path.startsWith(path))).toEqual([
      { method: "GET", path: `${path}/metadata` }, { method: "GET", path, response_binary: true },
    ]);
  }
  await user.selectOptions(screen.getByRole("combobox", { name: "Round history" }), id(2));
  expect(await screen.findByTestId("proof-image")).toBeVisible();
  expect(screen.queryByTestId("proof-video")).toBeNull();
  expect(screen.getByTestId("original-video")).toBe(original);
  expect(revoke).toHaveBeenCalledWith(url);
  unmount();
  expect(revoke).toHaveBeenCalledTimes(3);
});

it.each([
  ["wrong artifact", { id: id(101) }], ["wrong project", { project_id: other }],
  ["wrong task", { task_id: backingTask }], ["wrong run", { run_id: id(301) }],
  ["wrong worker", { worker_id: id(85) }], ["no command", { worker_command_id: null }],
  ["wrong source", { source: "upload" }], ["wrong kind", { kind: "capture_media" }],
  ["active", { active_content: true }], ["deleted", { deleted_at: time }],
  ["purged", { purged_at: time }], ["expired", { retention_until: "2019-01-01T00:00:00Z" }],
  ["unknown retention", { retention_until: "never" }], ["invalid type", { mime: "image/png" }],
  ["wrong size", { size_bytes: 45 }], ["wrong hash", { sha256: digest }],
  ["wrong dimensions", { metadata: { media: { width: 180, height: 320 } } }],
] as const)("withholds a video with %s metadata before download", async (_label, change) => {
  const { open, create, requests, proof } = videoCase();
  Object.assign(proof.metadata, change);
  await open();
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable"));
  expect(screen.getByTestId("original-video")).toBeVisible();
  expect(screen.queryByTestId("proof-video")).toBeNull();
  expect(requests.filter(r => r.response_binary).map(r => r.path)).toEqual([`/api/v1/artifacts/${id(101)}`]);
  expect(create).toHaveBeenCalledTimes(1);
});

it.each(["hash", "size", "MIME", "WebM signature", "MP4 signature"])("rejects mismatched video bytes: %s", async mode => {
  const invalid = mode.endsWith("signature");
  const { open, create, requests, proof } = videoCase("cs", mode === "MP4 signature" ? "video/mp4" : "video/webm",
    invalid ? png : undefined);
  if (mode === "MIME") proof.type = "text/html";
  if (mode === "size") proof.bytes = proof.bytes.subarray(1);
  if (mode === "hash") {
    proof.bytes = Buffer.from(proof.bytes);
    proof.bytes[proof.bytes.length - 1] = 3;
  }
  await open();
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Náhled není dostupný"));
  expect(screen.queryByTestId("proof-video")).toBeNull();
  expect(create).toHaveBeenCalledTimes(invalid ? 0 : 1);
  expect(requests.filter(r => r.response_binary)).toHaveLength(2);
});

it("keeps oversized or unavailable video out of the transport", async () => {
  const { open, create, requests, state } = videoCase();
  state.view.proof_artifacts[0]!.size_bytes = 8 * 1024 * 1024 + 1;
  state.view.original_artifacts[0]!.available = false;
  await open();
  await waitFor(() => expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable"));
  expect(requests.filter(r => r.path.includes("/artifacts/"))).toHaveLength(0);
  expect(create).not.toHaveBeenCalled();
});

it("accepts a copied intake but refuses the wrong capture media and a video reused as worker proof", async () => {
  const { open, original, state, requests, user, create } = videoCase();
  const capture = state.view.original_capture!;
  capture.task_id = backingTask;
  original.metadata.task_id = backingTask;
  await open();
  expect(await screen.findByTestId("original-video")).toBeVisible();
  Object.assign(capture, { media: { ...Reflect.get(capture, "media"), artifact_id: id(102) } });
  await user.click(screen.getByRole("button", { name: "Refresh evidence" }));
  await waitFor(() => expect(screen.getByTestId("original-pane")).toHaveTextContent("Preview unavailable"));
  expect(requests.filter(r => r.path.includes(id(101)))).toHaveLength(2);
  expect(create).toHaveBeenCalledTimes(3);
  const first = state.view.rounds[0]!;
  const last = state.view.rounds[2]!;
  Object.assign(capture, { media: { ...Reflect.get(capture, "media"), artifact_id: id(101) } });
  Object.assign(last.artifacts[0]!, first.artifacts[0]);
  last.artifact_details[0] = first.artifact_details[0]!;
  await user.click(screen.getByRole("button", { name: "Refresh evidence" }));
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(create).toHaveBeenCalledTimes(3);
});

it.each(["source", "video", "size", "duration"])("drops a video on %s decode error and releases its Blob URL only once", async fault => {
  const { open, revoke, unmount } = videoCase();
  await open();
  const video = await screen.findByTestId("proof-video");
  const source = video.querySelector("source")!;
  if (fault === "size" || fault === "duration") {
    Object.defineProperties(video, {
      videoWidth: { value: fault === "size" ? 640 : 320 }, videoHeight: { value: 180 },
      duration: { value: fault === "duration" ? 30 : 1 },
    });
    fireEvent.loadedMetadata(video);
  } else fireEvent.error(fault === "source" ? source : video);
  expect(screen.queryByTestId("proof-video")).toBeNull();
  expect(screen.queryByTestId("proof-overlay")).toBeNull();
  expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable");
  expect(revoke).toHaveBeenCalledWith(source.src);
  unmount();
  expect(revoke.mock.calls.filter(([url]) => url === source.src)).toHaveLength(1);
});

it("stops a playing proof at retention expiry and preserves the independently authorized intake", async () => {
  const { open, proof, revoke, unmount } = videoCase();
  const now = Date.now();
  const clock = vi.spyOn(Date, "now").mockReturnValue(now);
  proof.metadata.retention_until = new Date(now + 20_000).toISOString();
  const scheduled = vi.spyOn(window, "setTimeout");
  try {
    await open();
    const video = await screen.findByTestId("proof-video") as HTMLVideoElement;
    const original = await screen.findByTestId("original-video");
    const src = video.querySelector("source")!.src;
    const pause = vi.spyOn(video, "pause").mockImplementation(() => {});
    Object.defineProperty(video, "paused", { value: false });
    const timer = scheduled.mock.calls.find(([, delay]) => delay === 20_000)?.[0];
    if (typeof timer !== "function") throw new Error("Missing retention timer");
    clock.mockReturnValue(now + 20_000);
    act(() => timer());
    expect(screen.queryByTestId("proof-video")).toBeNull();
    expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable");
    expect(screen.getByTestId("original-video")).toBe(original);
    expect(revoke).toHaveBeenCalledExactlyOnceWith(src);
    expect(pause).toHaveBeenCalledTimes(1);
    unmount();
    expect(revoke.mock.calls.filter(([url]) => url === src)).toHaveLength(1);
  } finally {
    scheduled.mockRestore();
    clock.mockRestore();
  }
});

it.each(["resize", "durationchange", "timeupdate"])("rejects a changed video track on %s after valid metadata", async type => {
  const { open, revoke } = videoCase();
  await open();
  const video = await screen.findByTestId("proof-video") as HTMLVideoElement;
  const src = video.querySelector("source")!.src;
  Object.defineProperties(video, {
    readyState: { value: 1 }, videoWidth: { value: 320, configurable: true },
    videoHeight: { value: 180 }, duration: { value: Infinity, configurable: true },
  });
  fireEvent.loadedMetadata(video);
  expect(screen.getByTestId("proof-video")).toBe(video);
  if (type === "resize") Object.defineProperty(video, "videoWidth", { value: 4097 });
  if (type === "durationchange") Object.defineProperty(video, "duration", { value: 2 });
  if (type === "timeupdate") video.currentTime = 1.151;
  fireEvent(video, new Event(type, { bubbles: false }));
  expect(screen.queryByTestId("proof-video")).toBeNull();
  expect(revoke).toHaveBeenCalledExactlyOnceWith(src);
});

it("discards a suspended comparison before restoring a page from the back-forward cache", async () => {
  const { open, state, revoke, requests } = videoCase();
  await open();
  await screen.findByTestId("proof-video");
  await screen.findByTestId("original-video");
  state.proofStatus = 403;
  fireEvent(window, new PageTransitionEvent("pageshow", { persisted: true }));
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(2);
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(requests.filter(r => r.path === comparePath)).toHaveLength(2);
});

it("aborts a late video metadata reply on round change and withdraws the comparison after a 401", async () => {
  const { open, user, proof, requests, revoke } = videoCase();
  let release!: () => void;
  proof.holdMetadata = new Promise<void>(resolve => { release = resolve; });
  await open();
  await screen.findByTestId("original-video");
  await user.selectOptions(screen.getByRole("combobox", { name: "Round history" }), id(2));
  await screen.findByTestId("proof-image");
  await act(async () => release());
  expect(requests.filter(r => r.path.includes(id(103))).map(r => r.path)).toEqual([`/api/v1/artifacts/${id(103)}/metadata`]);
  proof.metadataStatus = 401;
  await user.selectOptions(screen.getByRole("combobox", { name: "Round history" }), id(3));
  expect(await screen.findByText("Visual proof could not be loaded.")).toBeVisible();
  expect(screen.queryByTestId("notes-panel")).toBeNull();
  expect(revoke).toHaveBeenCalledTimes(2);
});

it.each(["compare", "preview"])("times out a stalled %s and ignores a late reply", async stage => {
  const { state, open, requests, create } = setup();
  await open();
  await screen.findByTestId("proof-image");
  let release!: () => void;
  const delayed = new Promise<void>(resolve => { release = resolve; });
  if (stage === "compare") state.holdCompare = delayed;
  else state.hold = delayed;
  const bytes = () => requests.filter(r => r.response_binary).length;
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  try {
    fireEvent.click(screen.getByRole("button", { name: "Refresh evidence" }));
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(screen.getAllByText(stage === "compare" ? "Loading visual proof…" : "Loading media…").length).toBeGreaterThan(0);
    expect(bytes()).toBe(stage === "compare" ? 2 : 4);
    await act(async () => { await vi.advanceTimersByTimeAsync(15_000); });
    if (stage === "compare") expect(screen.getByText("Visual proof could not be loaded.")).toBeVisible();
    else expect(screen.getByTestId("proof-pane")).toHaveTextContent("Preview unavailable");
    await act(async () => release());
    expect(screen.queryByTestId("proof-image")).toBeNull();
    expect(bytes()).toBe(stage === "compare" ? 2 : 4);
    expect(create).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});

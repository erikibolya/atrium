import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  CaptureModule, buildOfflineBundle, serializeOfflineBundle, type CaptureCreateDesignStudyRequest,
} from "../src/modules/capture";
import {
  DRAFT_ID, DRAFT_ID_2, FIXED_NOW, PROJECT_ID, apiError, createFakeApi, createFakeProvider,
  createFakeStorage, defaultReceipt, makeDraft, makeRuntime,
} from "./p5_05_fakes";

const original = makeDraft({
  summary: "Move the title", page_title: "Overview", upload_state: "uploaded", receipt: defaultReceipt(),
});
const created = {
  project_id: PROJECT_ID, study_id: DRAFT_ID_2, title: "Overview", state: "generating",
  generation_started: true, deep_link: "",
};
const lost = () => apiError(0, "network_error", { status: null, retryable: true });

function setup(draft = original) {
  const storage = createFakeStorage([draft]);
  const api = createFakeApi();
  const createDesignStudy = vi.fn(async (_: CaptureCreateDesignStudyRequest) => created);
  const props = {
    api, storage, createDesignStudy, accountId: "alice", initialDraftId: DRAFT_ID,
    provider: createFakeProvider(), runtime: makeRuntime(), now: () => FIXED_NOW,
  };
  const open = async (locale: "en" | "cs" = "en") => {
    const view = render(<CaptureModule {...props} locale={locale} />);
    await view.findByTestId("capture-editor");
    return view;
  };
  return { api, storage, createDesignStudy, open };
}

const submit = () => fireEvent.click(screen.getByTestId("capture-create-study"));
const result = () => screen.findByTestId("capture-design-study-result");
const error = () => screen.findByTestId("capture-action-error");

afterEach(() => vi.restoreAllMocks());

describe("Capture → Studio request recovery", () => {
  it.each([
    ["en", /Check the project for an existing task/i],
    ["cs", /Zkontrolujte v projektu, jestli už úkol existuje/i],
  ] as const)("explains a conflicting task request after reopen in %s", async (locale, guidance) => {
    const { api, storage, open } = setup();
    const task = vi.spyOn(api, "createTaskFromCapture").mockRejectedValueOnce(lost())
      .mockRejectedValueOnce(apiError(409, "idempotency_conflict"));
    const first = await open(locale);
    fireEvent.click(screen.getByTestId("capture-create-task"));
    await error();
    first.unmount();
    await open(locale);
    fireEvent.click(screen.getByTestId("capture-create-task"));
    expect(await error()).toHaveTextContent(guidance);
    expect(screen.queryByTestId("capture-action-result")).toBeNull();
    expect(task.mock.calls[1]![0]).toEqual(task.mock.calls[0]![0]);
    expect(api.calls.upload).toEqual([]);
    expect(storage.snapshot()).toEqual([original]);
  });

  it("replays both untitled requests byte-for-byte after switching the desktop language", async () => {
    const { api, createDesignStudy, open } = setup({ ...original, summary: "", page_title: "" });
    const task = vi.spyOn(api, "createTaskFromCapture").mockRejectedValueOnce(lost());
    createDesignStudy.mockRejectedValueOnce(lost());
    const first = await open("cs");
    submit();
    await error();
    fireEvent.click(screen.getByTestId("capture-create-task"));
    await waitFor(() => expect(task).toHaveBeenCalledOnce());
    await error();
    first.unmount();
    await open("en");
    submit();
    await result();
    fireEvent.click(screen.getByTestId("capture-create-task"));
    await screen.findByTestId("capture-action-result");
    expect(createDesignStudy.mock.calls[1]![0]).toEqual(createDesignStudy.mock.calls[0]![0]);
    expect(task.mock.calls[1]![0]).toEqual(task.mock.calls[0]![0]);
    expect(task.mock.calls[0]![0].request.title.trim()).not.toBe("");
  });

  it("does not split a Unicode character at the study and task title limits", async () => {
    const { api, createDesignStudy, open } = setup({
      ...original, summary: `${"a".repeat(156)}🟢 more`, page_title: `${"b".repeat(199)}🟢 more`,
    });
    await open();
    submit();
    await result();
    fireEvent.click(screen.getByTestId("capture-create-task"));
    await screen.findByTestId("capture-action-result");
    expect(createDesignStudy.mock.calls[0]![0].title).toBe(`${"b".repeat(199)}🟢`);
    expect(api.calls.createTask[0]!.request.title).toBe(`${"a".repeat(156)}🟢…`);
  });

  it.each([
    ["empty title", { title: " " }],
    ["missing state", { state: "" }],
    ["unrecognized state", { state: "running" }],
    ["invalid revision", { revision: 0 }],
    ["malformed study identifier", { study_id: "bad" }],
  ])("keeps the replay key after receiving a response with %s", async (_, patch) => {
    const { createDesignStudy, open } = setup();
    createDesignStudy.mockResolvedValueOnce({ ...created, ...patch });
    await open();
    submit();
    expect(await error()).toHaveTextContent(/confirmation doesn’t match/i);
    expect(screen.queryByTestId("capture-open-design-study")).toBeNull();
    submit();
    await result();
    expect(createDesignStudy.mock.calls[1]![0]).toEqual(createDesignStudy.mock.calls[0]![0]);
  });

  it("reuses the persisted key across restart until a validated response, then rotates it for a new study", async () => {
    const { api, storage, createDesignStudy, open } = setup();
    createDesignStudy.mockRejectedValueOnce(lost())
      .mockResolvedValueOnce({ ...created, project_id: DRAFT_ID_2 });
    const first = await open();
    submit();
    await error();
    const request = createDesignStudy.mock.calls[0]![0];
    expect(request.idempotency_key).toMatch(/^desktop-design_study:/);
    first.unmount();
    const second = await open();
    submit();
    expect(await error()).toHaveTextContent(/confirmation doesn’t match/i);
    expect(createDesignStudy.mock.calls[1]![0]).toEqual(request);
    second.unmount();
    const third = await open();
    submit();
    expect(await result()).toHaveTextContent(created.study_id);
    expect(createDesignStudy.mock.calls[2]![0]).toEqual(request);
    third.unmount();
    await open();
    submit();
    await result();
    expect(createDesignStudy.mock.calls[3]![0].idempotency_key).not.toBe(request.idempotency_key);
    expect(storage.snapshot()).toEqual([original]);
    expect(serializeOfflineBundle(buildOfflineBundle(storage.snapshot()))).not.toContain("desktop-design_study:");
    expect(api.calls.upload).toEqual([]);
    expect(api.calls.createTask).toEqual([]);
  });

  it.each([
    ["variants_ready", "Variants ready"],
    ["generation_failed", "Generation failed"],
  ])("shows the actual state when replay returns a %s study", async (state, label) => {
    const { createDesignStudy, open } = setup();
    createDesignStudy.mockRejectedValueOnce(lost()).mockResolvedValueOnce({ ...created, state });
    await open();
    submit();
    await error();
    submit();
    expect(await result()).toHaveTextContent(label);
    expect(screen.queryAllByText(/generating variants/i)).toHaveLength(0);
    expect(screen.getByRole("link", { name: "Open design study" })).toHaveAttribute("data-study-id", created.study_id);
  });

  it("stops a stale editor before the POST if another window replaced the local record", async () => {
    const { storage, createDesignStudy, open } = setup();
    await open();
    const replacement = makeDraft({ summary: "Replacement" });
    storage.seed([replacement]);
    submit();
    expect(await error()).toHaveTextContent(/restore/i);
    expect(createDesignStudy).not.toHaveBeenCalled();
    expect(storage.snapshot()).toEqual([replacement]);
    expect(screen.getByLabelText("Summary")).toHaveValue(original.summary);
  });

  it("sends nothing if the reservation fails and rechecks edits before calling Studio", async () => {
    const { api, storage, createDesignStudy, open } = setup();
    const persist = storage.studyRequest.bind(storage);
    let finish!: () => void;
    const gate = new Promise<void>(resolve => { finish = resolve; });
    const write = vi.spyOn(storage, "studyRequest").mockRejectedValueOnce({ code: "draft_store_failed" })
      .mockImplementationOnce(async (...args) => { await gate; return persist(...args); });
    await open();
    submit();
    expect(await error()).toHaveTextContent("Local draft storage failed");
    expect(createDesignStudy).not.toHaveBeenCalled();
    submit();
    await waitFor(() => expect(write).toHaveBeenCalledTimes(2));
    fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Later text" } });
    await act(async () => finish());
    expect(createDesignStudy).not.toHaveBeenCalled();
    expect(api.calls.upload).toEqual([]);
    expect(screen.getByLabelText("Summary")).toHaveValue("Later text");
    expect(storage.snapshot()[0]).toEqual(original);
  });

  it("keeps the validated deep link while retrying a failed local confirmation without another POST", async () => {
    const { storage, createDesignStudy, open } = setup();
    const persist = storage.studyRequest.bind(storage);
    const write = vi.spyOn(storage, "studyRequest").mockImplementationOnce(persist)
      .mockRejectedValueOnce({ code: "draft_store_failed" });
    await open();
    submit();
    await result();
    expect(screen.getByRole("alert")).toHaveTextContent(/Studio confirmed/i);
    expect(screen.getByTestId("capture-create-study")).toBeDisabled();
    const link = screen.getByRole("link", { name: "Open design study" });
    expect(link).toHaveAttribute("data-study-id", created.study_id);
    fireEvent.click(screen.getByRole("button", { name: "Retry storage" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(screen.getByTestId("capture-create-study")).toBeEnabled();
    expect(write.mock.calls[2]).toEqual(write.mock.calls[1]);
    expect(createDesignStudy).toHaveBeenCalledOnce();
    expect(link).toBeVisible();
    expect(storage.snapshot()).toEqual([original]);
    submit();
    await result();
    expect(createDesignStudy.mock.calls[1]![0].idempotency_key)
      .not.toBe(createDesignStudy.mock.calls[0]![0].idempotency_key);
  });

  it("preserves the link when another window has confirmed the same key before this response", async () => {
    const { storage, createDesignStudy, open } = setup();
    let finish!: () => void;
    const gate = new Promise<void>(resolve => { finish = resolve; });
    createDesignStudy.mockImplementationOnce(async () => { await gate; return created; });
    await open();
    submit();
    await waitFor(() => expect(createDesignStudy).toHaveBeenCalledOnce());
    const request = createDesignStudy.mock.calls[0]![0];
    const saved = await storage.load(DRAFT_ID);
    const other = await storage.studyRequest(DRAFT_ID, request.capture_id, saved!.revision, { kind: "begin" });
    expect(request.idempotency_key).toBe(`desktop-design_study:${other.request_id}`);
    const confirmed = await storage.studyRequest(DRAFT_ID, request.capture_id, other.revision,
      { kind: "confirm", request_id: other.request_id });
    await act(async () => finish());
    expect(await result()).toHaveTextContent(created.study_id);
    expect(screen.getByRole("alert")).toHaveTextContent(/restore/i);
    expect(screen.getByTestId("capture-create-study")).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Retry storage" })).toBeNull();
    expect((await storage.load(DRAFT_ID))!.revision).toBe(confirmed.revision);
    fireEvent.click(screen.getByRole("button", { name: "Restore: Overview" }));
    await waitFor(() => expect(screen.getByTestId("capture-create-study")).toBeEnabled());
    submit();
    await result();
    expect(createDesignStudy.mock.calls[1]![0].idempotency_key).not.toBe(request.idempotency_key);
  });

  it("requires a project check before replacing an unanswered request beyond server retention", async () => {
    const { storage, createDesignStudy, open } = setup();
    const clock = vi.spyOn(Date, "now").mockReturnValue(FIXED_NOW.getTime());
    createDesignStudy.mockRejectedValueOnce(lost());
    const first = await open();
    submit();
    await error();
    first.unmount();
    clock.mockReturnValue(FIXED_NOW.getTime() + 86_400_000);
    await open();
    submit();
    expect(await error()).toHaveTextContent(/check.*Studio/i);
    expect(createDesignStudy).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: "I checked Studio. Create a new study" }));
    await result();
    expect(createDesignStudy).toHaveBeenCalledTimes(2);
    expect(createDesignStudy.mock.calls[1]![0].idempotency_key)
      .not.toBe(createDesignStudy.mock.calls[0]![0].idempotency_key);
    expect(storage.snapshot()).toEqual([original]);
  });

  it("retains the request when the old editor closes before receiving an answer", async () => {
    const { createDesignStudy, open } = setup();
    let finish!: () => void;
    const gate = new Promise<void>(resolve => { finish = resolve; });
    createDesignStudy.mockImplementationOnce(async () => { await gate; return created; });
    const first = await open();
    submit();
    await waitFor(() => expect(createDesignStudy).toHaveBeenCalledOnce());
    first.unmount();
    await open();
    await act(async () => finish());
    expect(screen.queryByTestId("capture-design-study-result")).toBeNull();
    submit();
    expect(await result()).toHaveTextContent(created.study_id);
    expect(createDesignStudy.mock.calls[1]![0]).toEqual(createDesignStudy.mock.calls[0]![0]);
  });
});

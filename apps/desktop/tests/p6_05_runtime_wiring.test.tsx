import * as React from "react";
import { flushSync } from "react-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { App } from "../src/app/App";
import { settleWorkspaceImports } from "./helpers/workspace";
import { ModuleErrorBoundary } from "../src/app/runtime/module-error-boundary";
import * as brief from "../src/modules/brief";
import { CAPTURE_PAIRING_SCOPES } from "../src/modules/capture/connection";
import {
  RUNTIME_ACCOUNT_ID,
  RUNTIME_CREATED_TOKEN,
  RUNTIME_PROJECT_ID,
  RUNTIME_PROJECT_ID_2,
  RUNTIME_STUDY_ID,
  RUNTIME_TIME,
  RUNTIME_TOKEN_ID,
  createRuntimeForTest,
  failedCaptureDraft,
  makeRuntimeServer,
  type RuntimeTokenMeta,
} from "./p6_05_runtime_fakes";
import { BRIEF_ID, createFakeBriefApi } from "./p8_01_brief_fakes";
import { createFakeProvider, PNG_DATA_URL } from "./p5_05_fakes";

async function renderWindow(options: {
  initialLabel: "hub" | "studio" | "capture" | "brief";
  locale?: "en" | "cs";
  withCaptureInvoke?: boolean;
  captureDraft?: ReturnType<typeof failedCaptureDraft> | null;
  tokens?: RuntimeTokenMeta[];
}) {
  const server = makeRuntimeServer({
    preferencesLocale: options.locale,
    tokens: options.tokens,
  });
  const { fake, runtime, commands } = createRuntimeForTest({
    server,
    locale: options.locale,
    withCaptureInvoke: options.withCaptureInvoke,
    captureDraft: options.captureDraft,
  });
  const authStatus = vi.spyOn(fake.bridge, "authStatus");
  const result = render(
    <App
      runtime={runtime}
      initialSettings={fake.state.settings}
      initialLabel={options.initialLabel}
      locale={options.locale}
    />,
  );
  await settleWorkspaceImports();
  await screen.findByRole("navigation", {
    name: /Workspace modules|Moduly pracovního prostoru/,
  });
  return { fake, runtime, server, commands, authStatus, ...result };
}

async function renderCaptureWindow(delays: Partial<Record<string, Promise<void>>> = {}) {
  const { fake, runtime, commands } = createRuntimeForTest({ withCaptureInvoke: true });
  const provider = createFakeProvider({ videoAvailable: true });
  const secondary = { id: "profile-b", name: "Beta", server_url: "https://beta.example.test" };
  fake.state.profiles.push(secondary);
  fake.state.settings.profiles = [...fake.state.profiles];
  fake.state.credentials.add(secondary.id);
  const fallback = runtime.invoke!;
  runtime.invoke = async (command, args) => {
    if (delays[command]) await delays[command];
    if (command === "capture_capabilities") return provider.capabilities();
    if (command === "capture_list_sources") return provider.listSources();
    if (command === "capture_thumbnail") return provider.captureThumbnail(args?.request as Parameters<typeof provider.captureThumbnail>[0]);
    if (command === "capture_snapshot") return provider.captureSnapshot(args?.request as Parameters<typeof provider.captureSnapshot>[0]);
    if (command === "capture_video_start") {
      const { recordingId: id } = await provider.startVideo(args?.request as Parameters<typeof provider.startVideo>[0]);
      return { recording: true, recording_id: id, started_at_ms: 1, max_duration_ms: 120000 };
    }
    if (command === "capture_video_stop") return provider.stopVideo(String(args?.recordingId));
    if (command === "capture_video_cancel") {
      await provider.cancelVideo(String(args?.recordingId));
      return { recording: false, recording_id: null, started_at_ms: null, max_duration_ms: 120000 };
    }
    return fallback(command, args);
  };
  render(<App runtime={runtime} initialSettings={fake.state.settings} initialLabel="capture" />);
  const project = await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ });
  await screen.findByRole("button", { name: /Display 1/, pressed: true });
  const user = userEvent.setup();
  const account = () => user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
  return { fake, provider, commands, project, user, account };
}

afterEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("P6-05 runtime shell module wiring", () => {
  it("returns a reused Capture window to Capture without taking a screenshot or interrupting an editor", async () => {
    const user = userEvent.setup({ delay: null });
    const { fake, commands } = await renderWindow({ initialLabel: "capture", withCaptureInvoke: true });
    const activate = () => act(async () => fake.emit("atrium://activate-capture", null));
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    await screen.findByTestId("capture-module");
    await user.click(within(rail).getByRole("button", { name: "Brief" }));
    await waitFor(() => expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull());
    await act(async () => fake.emit("atrium://prepare-update", "locked"));
    await screen.findByText("Preparing to restart Atrium…");
    await activate();
    expect(within(rail).getByRole("button", { name: "Brief", hidden: true })).toHaveAttribute("aria-current", "page");
    await act(async () => fake.emit("atrium://finish-update", "locked"));
    await waitFor(() => expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull());
    expect(screen.queryByTestId("capture-module")).toBeNull();
    await activate();
    const capture = await screen.findByTestId("capture-module");
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute("aria-current", "page");
    await activate();
    expect(screen.getByTestId("capture-module")).toBe(capture);
    expect(fake.calls.windowOpen).toEqual([]);
    expect(commands.filter(c => ["capture_snapshot", "capture_thumbnail", "capture_video_start"].includes(c.command))).toEqual([]);
  });

  it("preserves a dirty study when the Capture shortcut is pressed and the user chooses Keep editing", async () => {
    const user = userEvent.setup({ delay: null });
    const { fake } = await renderWindow({ initialLabel: "capture", withCaptureInvoke: true });
    await screen.findByTestId("capture-module");
    await user.click(screen.getByRole("button", { name: "Design" }));
    await screen.findByText("No design studies yet.");
    await user.click(screen.getAllByRole("button", { name: "New study" })[0]!);
    await user.type(await screen.findByLabelText("Study title"), "Draft checkout");
    await user.keyboard("{Escape}");
    await screen.findByText("Unsent draft");
    await act(async () => fake.emit("atrium://activate-capture", null));
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    await user.click(screen.getAllByRole("button", { name: "New study" })[0]!);
    expect(await screen.findByLabelText("Study title")).toHaveValue("Draft checkout");
    expect(screen.queryByTestId("capture-module")).toBeNull();
  });

  it("does not activate Capture in another window or treat Ctrl+Shift+4 as Ctrl+4", async () => {
    const { fake } = await renderWindow({ initialLabel: "hub" });
    await act(async () => fake.emit("atrium://activate-capture", null));
    fireEvent.keyDown(window, { key: "4", code: "Digit4", ctrlKey: true, shiftKey: true });
    expect(screen.getByRole("button", { name: "Hub" })).toHaveAttribute("aria-current", "page");
    expect(fake.calls.windowOpen).toEqual([]);
  });

  it("keeps a frozen window on its current screen if a queued deep link arrives during restart", async () => {
    const user = userEvent.setup();
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    const hub = within(rail).getByRole("button", { name: "Hub" });
    await user.click(hub);
    await waitFor(() => expect(document.querySelector('[data-hub-module="hub"]')).not.toBeNull());
    const open = () => fake.emit("atrium://deep-link", { window: "brief", project_id: RUNTIME_PROJECT_ID });
    await act(async () => fake.emit("atrium://prepare-update", "locked"));
    await screen.findByText("Preparing to restart Atrium…");
    await act(async () => open());
    expect(hub).toHaveAttribute("aria-current", "page");
    await act(async () => fake.emit("atrium://finish-update", "locked"));
    await waitFor(() => expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull());
    expect(hub).toHaveAttribute("aria-current", "page");
    await act(async () => open());
    await waitFor(() => expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute("aria-current", "page"));
    expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull();
  });

  it("preserves an unsubmitted Design study and blocks workspace shortcuts during an update", async () => {
    const user = userEvent.setup();
    const { fake, server } = await renderWindow({ initialLabel: "studio" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await screen.findByText("No design studies yet.");
    await user.click(screen.getAllByRole("button", { name: "New study" })[0]!);
    await user.type(await screen.findByLabelText("Study title"), "Draft checkout");
    await user.type(within(screen.getByRole("dialog")).getByLabelText("Brief"), "Try a compact view");
    // Let the browser dispatch change on blur before the updater takes focus.
    await user.tab();
    const before = server.requestIds.length;
    await act(async () => fake.emit("atrium://prepare-update", "while-editing"));
    await screen.findByText("Preparing to restart Atrium…");
    expect(ready).toHaveBeenCalledWith("while-editing", false);
    expect(ready).not.toHaveBeenCalledWith("while-editing", true);
    await user.keyboard("{Control>}1{/Control}");
    await act(async () => fake.emit("atrium://finish-update", "while-editing"));
    expect(await screen.findByDisplayValue("Draft checkout")).toBeVisible();
    expect(screen.getByDisplayValue("Try a compact view")).toBeVisible();
    expect(server.requestIds.slice(before).some(id => id.includes("/design/studies"))).toBe(false);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByLabelText("Study title")).toBeNull());
    expect(await screen.findByText("Unsent draft")).toBeVisible();
    await act(async () => fake.emit("atrium://prepare-update", "while-hidden"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("while-hidden", false));
    expect(ready).not.toHaveBeenCalledWith("while-hidden", true);
    await act(async () => fake.emit("atrium://finish-update", "while-hidden"));
    await waitFor(() => expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull());
    await user.click(screen.getAllByRole("button", { name: "New study" })[0]!);
    expect(await screen.findByDisplayValue("Draft checkout")).toBeVisible();
    expect(screen.getByDisplayValue("Try a compact view")).toBeVisible();
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByLabelText("Study title")).toBeNull());
    expect(screen.queryByText("Unsent draft")).toBeNull();
    await act(async () => fake.emit("atrium://prepare-update", "after-discard"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("after-discard", true));
    await act(async () => fake.emit("atrium://finish-update", "after-discard"));
  });

  it("protects the first imported screenshot before any edits or saves, then releases the editor", async () => {
    const user = userEvent.setup();
    const { fake, commands } = await renderWindow({ initialLabel: "capture", withCaptureInvoke: true });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await screen.findByTestId("capture-module");
    const image = new File([Uint8Array.from(atob(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
    ), (c) => c.charCodeAt(0))], "pasted.png", { type: "image/png" });
    const paste = () => fireEvent.paste(document.body, { clipboardData: { items: [], files: [image] } });
    await act(async () => fake.emit("atrium://prepare-update", "before-paste"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("before-paste", true));
    paste();
    await act(async () => fake.emit("atrium://finish-update", "before-paste"));
    await waitFor(() => expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull());
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    paste();
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("1×1");
    const editor = screen.getByTestId("capture-editor");
    await act(async () => fake.emit("atrium://activate-capture", null));
    expect(screen.getByTestId("capture-editor")).toBe(editor);
    expect(screen.queryByRole("button", { name: "Discard changes" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Design" }));
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByTestId("capture-editor")).toHaveTextContent("1×1");
    await act(async () => fake.emit("atrium://prepare-update", "before-save"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("before-save", false));
    await act(async () => fake.emit("atrium://finish-update", "before-save"));
    await user.click(await screen.findByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(commands.find(c => c.command === "capture_draft_save")?.args?.draft)
      .toMatchObject({ page_title: "pasted.png", media: { width: 1, height: 1 } });
    await act(async () => fake.emit("atrium://prepare-update", "after-save"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("after-save", true));
    await act(async () => fake.emit("atrium://finish-update", "after-save"));
  });

  it.each(["menu", "revoke", "palette", "settings"] as const)(
    "guards the first screenshot before sign out through %s", async route => {
      const { user, fake, commands, account } = await renderCaptureWindow();
      await user.click(screen.getByTestId("capture-capture-button"));
      expect(await screen.findByTestId("capture-editor")).toHaveTextContent("1280×720");
      const signOut = async () => {
        if (route === "palette") {
          await user.keyboard("{Control>}k{/Control}");
          await user.type(await screen.findByPlaceholderText("Type a command or search..."), "Sign out");
          await user.keyboard("{Enter}");
        } else {
          await account();
          if (route === "settings") {
            await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
            await user.click(await screen.findByRole("tab", { name: "Account" }));
            await user.click(screen.getByRole("button", { name: "Sign out" }));
          } else {
            const name = route === "revoke" ? "Sign out and revoke token" : "Sign out";
            await user.click(await screen.findByRole("menuitem", { name }));
          }
        }
      };
      await signOut();
      expect(fake.calls.logouts).toHaveLength(0);
      await user.click(await screen.findByRole("button", { name: "Keep editing" }));
      expect(screen.getByTestId("capture-editor")).toHaveTextContent("1280×720");
      expect(fake.state.credentials.has("profile-test")).toBe(true);
      await signOut();
      await user.click(await screen.findByRole("button", { name: "Discard changes" }));
      expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeVisible();
      expect(fake.calls.logouts).toEqual([{ profileId: "profile-test", revoke: route === "revoke" }]);
      expect(commands.some(c => c.command === "capture_draft_save")).toBe(false);
    },
  );

  it.each(["menu", "settings", "remove"] as const)(
    "preserves the first screenshot on a cancelled profile change through %s", async route => {
      const { user, fake, account, commands } = await renderCaptureWindow();
      await user.click(screen.getByTestId("capture-capture-button"));
      await screen.findByTestId("capture-editor");
      const changeProfile = async () => {
        await account();
        if (route === "menu") {
          await user.click(await screen.findByRole("menuitemradio", { name: "Beta" }));
        } else {
          await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
          await user.click(await screen.findByRole("tab", { name: "Profiles" }));
          if (route === "remove") {
            await user.click(screen.getByRole("button", { name: "Remove Local server" }));
            await user.click(await screen.findByRole("button", { name: "Remove" }));
          } else {
            await user.click(screen.getByRole("button", { name: "Set active" }));
          }
        }
      };
      await changeProfile();
      expect(fake.state.activeProfileId).toBe("profile-test");
      expect(fake.state.credentials.has("profile-test")).toBe(true);
      await user.click(await screen.findByRole("button", { name: "Keep editing" }));
      await user.click(screen.getByTestId("capture-save-draft"));
      await screen.findByText("Draft saved locally.");
      expect(commands.find(c => c.command === "capture_draft_save")?.args?.draft)
        .toMatchObject({ media_data_url: PNG_DATA_URL, project_id: RUNTIME_PROJECT_ID, upload_state: "local" });
      await changeProfile();
      await waitFor(() => expect(fake.state.activeProfileId).toBe("profile-b"));
      expect(fake.state.credentials.has("profile-test")).toBe(route !== "remove");
      await waitFor(() => expect(screen.queryByTestId("capture-editor")).toBeNull());
      expect(screen.queryByRole("dialog", { name: "Discard unsaved changes?" })).toBeNull();
    },
  );

  it("ignores revocation of a different profile and immediately clears the revoked owner's editor", async () => {
    const { user, fake } = await renderCaptureWindow();
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await act(async () => fake.emit("atrium://auth-revoked", { profile_id: "profile-b" }));
    await act(async () => fake.emit("atrium://auth-revoked", { profile_id: "profile-test", account_id: "previous-account" }));
    expect(screen.getByTestId("capture-editor")).toBeVisible();
    expect(fake.calls.eventsCloseAll).toBe(0);
    fake.state.credentials.delete("profile-test");
    await act(async () => fake.emit("atrium://auth-revoked", { profile_id: "profile-test" }));
    await screen.findByRole("heading", { name: "Sign in to Atrium" });
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(fake.calls.eventsCloseAll).toBeGreaterThan(0);
  });

  it("keeps local work when live project updates are forbidden, and honors a subsequent session expiry", async () => {
    const { user, fake, commands } = await renderCaptureWindow();
    const path = `/api/v1/projects/${RUNTIME_PROJECT_ID}/events`;
    await waitFor(() => expect(fake.calls.eventsOpen.map(value => value.path)).toContain(path));
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    await act(async () => fake.emitSse(path, { kind: "closed", status: 403 }));
    expect(screen.getByTestId("capture-editor")).toBeVisible();
    expect(screen.getAllByText("Live updates restricted").some(el => el.isConnected)).toBe(true);
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(commands.find(c => c.command === "capture_draft_save")?.args?.draft)
      .toMatchObject({ media_data_url: PNG_DATA_URL, upload_state: "local" });
    expect(fake.calls.eventsCloseAll).toBe(0);
    await act(async () => fake.emitSse("/api/v1/me/events", { kind: "closed", status: 401 }));
    expect(await screen.findByRole("heading", { name: "Sign in to Atrium" })).toBeVisible();
    expect(screen.queryByTestId("capture-editor")).toBeNull();
  });

  it("hides private media immediately while verifying an account switch from another window", async () => {
    const { user, fake } = await renderCaptureWindow();
    await user.click(screen.getByTestId("capture-capture-button"));
    await screen.findByTestId("capture-editor");
    let resume!: () => void;
    const delayed = new Promise<void>(resolve => { resume = resolve; });
    const status = fake.bridge.authStatus.bind(fake.bridge);
    vi.spyOn(fake.bridge, "authStatus").mockImplementationOnce(async id => {
      await delayed;
      return status(id);
    });
    fake.state.activeProfileId = "profile-b";
    await act(async () => fake.emit("atrium://auth-changed", { profile_id: "profile-b", reason: "profile_switch" }));
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent("Loading Atrium");
    await act(async () => resume());
    await screen.findByTestId("capture-capture-button");
    expect(screen.queryByTestId("capture-editor")).toBeNull();
    expect(fake.calls.eventsOpen.at(-1)?.profile_id).toBe("profile-b");
  });

  it.each(["profile", "account", "server"] as const)(
    "isolates the Capture badge, editor, queue and export after changing %s", async change => {
      const user = userEvent.setup();
      const draft = failedCaptureDraft({ page_title: "Private document", project_id: RUNTIME_PROJECT_ID });
      const { runtime, fake } = createRuntimeForTest({ withCaptureInvoke: true, captureDraft: draft });
      const profile = fake.state.profiles[0]!;
      const original = { profileId: profile.id, serverUrl: profile.server_url, accountId: RUNTIME_ACCOUNT_ID };
      const alternate = {
        ...original,
        ...(change === "profile" ? { profileId: "other-profile" } :
          change === "account" ? { accountId: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e78" } :
          { serverUrl: "https://other.example.test" }),
      };
      const second = { id: alternate.profileId, server_url: alternate.serverUrl, name: "Other profile" };
      if (change === "profile") {
        fake.state.profiles.push(second);
        fake.state.credentials.add(second.id);
      }
      const status = fake.bridge.authStatus.bind(fake.bridge);
      let switched = false;
      vi.spyOn(fake.bridge, "authStatus").mockImplementation(async id => {
        const view = await status(id);
        if (switched && change === "account" && view.session) {
          return { ...view, session: {
            ...view.session, account: { ...view.session.account, id: alternate.accountId },
            principal: { ...view.session.principal, account_id: alternate.accountId },
          } };
        }
        return view;
      });
      const originalInvoke = runtime.invoke!;
      const proxy = vi.spyOn(fake.bridge, "apiRequest");
      const events = vi.spyOn(fake.bridge, "eventsOpen");
      const reads: unknown[] = [];
      const uploads: unknown[] = [];
      runtime.invoke = async (command, args) => {
        const owner = args?.owner as typeof original | undefined;
        if (command === "capture_upload") uploads.push(owner);
        if (command === "capture_draft_list") {
          reads.push(owner);
          if (owner?.profileId === alternate.profileId && owner.accountId === alternate.accountId &&
            owner.serverUrl === alternate.serverUrl) return [];
        }
        return originalInvoke(command, args);
      };
      render(<App runtime={runtime} initialSettings={fake.state.settings} initialLabel="capture" />);
      const switchTo = async (away: boolean) => {
        switched = away;
        if (change === "profile") {
          await user.click(screen.getByRole("button", { name: "Account: Erik Bolya" }));
          await user.click(await screen.findByRole("menuitemradio", { name: away ? second.name : profile.name }));
        } else {
          if (change === "server") fake.state.profiles[0] = away ? second : profile;
          await act(async () => fake.emit("atrium://auth-changed", { profile_id: profile.id, status: "authenticated" }));
        }
      };
      const badge = () => screen.queryByRole("status", { name: "Capture: 1 failed upload" });
      await waitFor(() => expect(badge()).toBeVisible());
      await user.click(await screen.findByRole("button", { name: "Restore: Private document" }));
      expect(await screen.findByTestId("capture-editor")).toBeVisible();
      expect(proxy.mock.calls.length).toBeGreaterThan(0);
      expect(events.mock.calls.length).toBeGreaterThan(0);
      for (const [, , owner] of [...proxy.mock.calls, ...events.mock.calls]) expect(owner).toEqual(original);
      proxy.mockClear();
      events.mockClear();
      await switchTo(true);
      await waitFor(() => expect(reads).toContainEqual(alternate));
      await waitFor(() => expect(events.mock.calls.some(([, , owner]) => owner?.accountId === alternate.accountId)).toBe(true));
      expect(proxy.mock.calls.some(([, , owner]) => owner?.serverUrl === alternate.serverUrl)).toBe(true);
      expect(screen.queryByTestId("capture-editor")).toBeNull();
      expect(screen.queryByText("Private document")).toBeNull();
      expect(badge()).toBeNull();
      await user.click(screen.getByRole("button", { name: "Export offline bundle" }));
      expect(await screen.findByText("No drafts to export.")).toBeVisible();
      expect(uploads).toEqual([]);
      await switchTo(false);
      expect(await screen.findByText("Private document")).toBeVisible();
      expect(reads.at(-1)).toEqual(original);
      await waitFor(() => expect(badge()).toBeVisible());
      await user.click(screen.getByRole("button", { name: "Export offline bundle" }));
      expect(await screen.findByRole("heading", { name: "Export offline bundle" })).toBeVisible();
      const exported = within(screen.getByRole("dialog")).getByRole("textbox") as HTMLTextAreaElement;
      expect(exported.value).toContain("Private document");
      expect(exported.value).not.toContain(original.accountId);
      expect(exported.value).not.toContain(original.serverUrl);
    },
  );

  it("keeps the first screenshot on screen until capture and local saving have finished", async () => {
    let captured!: () => void;
    let saved!: () => void;
    const { user, commands } = await renderCaptureWindow({
      capture_snapshot: new Promise(resolve => { captured = resolve; }),
      capture_draft_save: new Promise(resolve => { saved = resolve; }),
    });
    await user.click(screen.getByTestId("capture-capture-button"));
    await user.keyboard("{Control>}1{/Control}");
    expect(screen.getByTestId("capture-capture-button")).toBeDisabled();
    await act(async () => captured());
    await user.click(await screen.findByTestId("capture-save-draft"));
    await user.keyboard("{Control>}1{/Control}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByTestId("capture-save-draft")).toBeDisabled();
    await act(async () => saved());
    await screen.findByText("Draft saved locally.");
    await user.keyboard("{Control>}1{/Control}");
    await waitFor(() => expect(document.querySelector("[data-hub-module]")).toBeTruthy());
    await user.keyboard("{Control>}3{/Control}");
    await user.click(await screen.findByRole("button", { name: /Restore: Display 1/ }));
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("1280×720");
    expect(commands.filter(c => c.command === "capture_draft_save")).toHaveLength(1);
  });

  it("keeps stop and cancel available during module, shortcut and project navigation", async () => {
    const { provider, project, user } = await renderCaptureWindow();
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await screen.findByTestId("capture-recording-indicator");
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    const design = within(rail).getByRole("button", { name: "Design" });
    await user.click(design);
    expect(screen.getByTestId("capture-recording-indicator")).toBeVisible();
    expect(await screen.findByText("Stop or cancel the recording before leaving Capture.")).toBeVisible();
    await user.keyboard("{Control>}4{/Control}");
    await user.click(project);
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
    expect(screen.queryByRole("dialog", { name: "Discard unsaved changes?" })).toBeNull();
    expect(screen.getByRole("button", { name: "Stop recording" })).toBeEnabled();
    expect(provider.calls.cancelVideo).toBe(0);
    await user.click(screen.getByRole("button", { name: "Cancel recording" }));
    await user.click(design);
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeVisible();
    expect(provider.calls.cancelVideo).toBe(1);
  });

  it("keeps Capture open across account and dialog actions while starting, recording and stopping", async () => {
    let started!: () => void;
    let stopped!: () => void;
    const { fake, provider, account, user, commands } = await renderCaptureWindow({
      capture_video_start: new Promise(resolve => { started = resolve; }),
      capture_video_stop: new Promise(resolve => { stopped = resolve; }),
    });
    await user.click(screen.getByRole("checkbox", { name: /record the selected source/ }));
    await user.click(screen.getByTestId("capture-video-start"));
    await user.keyboard("{Control>}2{/Control}");
    expect(screen.getByTestId("capture-video-start")).toBeDisabled();
    await account();
    await user.click(await screen.findByRole("menuitemradio", { name: "Beta" }));
    expect(fake.state.activeProfileId).toBe("profile-test");
    await act(async () => started());
    await screen.findByTestId("capture-recording-indicator");
    await account();
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    await user.keyboard("{Control>}k{/Control}");
    expect(screen.queryByRole("dialog")).toBeNull();
    await account();
    await user.click(await screen.findByRole("menuitem", { name: "Sign out and revoke token" }));
    expect(fake.calls.logouts).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Stop recording" }));
    await user.keyboard("{Control>}4{/Control}");
    expect(screen.getByRole("button", { name: "Stop recording" })).toBeDisabled();
    await act(async () => stopped());
    expect(await screen.findByTestId("capture-editor")).toHaveTextContent("video/webm");
    await user.keyboard("{Control>}4{/Control}");
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(commands.find(c => c.command === "capture_draft_save")?.args?.draft)
      .toMatchObject({ project_id: RUNTIME_PROJECT_ID, kind: "video", capture_source_id: "screen-1" });
    expect(provider.calls.stopVideo).toBe(1);
    expect(provider.calls.cancelVideo).toBe(0);
  });

  it("keeps a partially entered server profile across an update check from another settings tab", async () => {
    const user = userEvent.setup();
    const { fake } = await renderWindow({ initialLabel: "hub" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    vi.spyOn(fake.bridge, "updaterCheck").mockResolvedValue({
      configured: true, current_version: "0.1.3", channel: "dev", status: "update_available",
      offer: { id: "local", version: "0.1.4", size_bytes: 4096, notes: "" },
    });
    await user.click(await screen.findByRole("button", { name: "Account: Erik Bolya" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const settings = await screen.findByRole("dialog", { name: "Settings" });
    await user.click(within(settings).getByRole("tab", { name: "Profiles" }));
    await user.type(within(settings).getByLabelText("Profile name"), "Unfinished profile");
    await user.click(within(settings).getByRole("tab", { name: "General" }));
    await user.click(within(settings).getByRole("button", { name: "Check for updates" }));
    expect(await screen.findByRole("button", { name: "Install and restart" })).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent(/Save your changes/);
    await act(async () => fake.emit("atrium://prepare-update", "profiles"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("profiles", false));
    await act(async () => fake.emit("atrium://finish-update", "profiles"));
    await user.click(within(screen.getByRole("dialog", { name: "Check for updates" })).getByRole("button", { name: "Close" }));
    await user.click(within(settings).getByRole("tab", { name: "Profiles" }));
    expect(within(settings).getByDisplayValue("Unfinished profile")).toBeVisible();
    await user.clear(within(settings).getByLabelText("Profile name"));
    await user.tab();
    await act(async () => fake.emit("atrium://prepare-update", "after-clear"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("after-clear", true));
    await act(async () => fake.emit("atrium://finish-update", "after-clear"));
  });

  it("keeps an edited Brief open and its recovery copy intact across a refused restart", async () => {
    const user = userEvent.setup();
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await screen.findByText("Live updates");
    await user.click(await screen.findByRole("button", { name: "Open brief: Checkout brief" }));
    await user.click(await screen.findByRole("button", { name: "Add node" }));
    const draft = () => Object.entries(localStorage).find(([key]) => key.startsWith("atrium.brief.draft.v1:"));
    await waitFor(() => expect(draft()).toBeDefined());
    const before = draft();
    await act(async () => fake.emit("atrium://prepare-update", "new-release"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("new-release", false));
    expect(ready).not.toHaveBeenCalledWith("new-release", true);
    await act(async () => fake.emit("atrium://finish-update", "new-release"));
    expect(screen.getByLabelText("Brief graph canvas").querySelectorAll("[data-node-id]")).toHaveLength(4);
    expect(draft()).toEqual(before);
  });

  it("keeps Brief decisions disabled for a read-only account in the desktop shell", async () => {
    const api = createFakeBriefApi({ project_id: RUNTIME_PROJECT_ID, status: "in_review" });
    vi.spyOn(brief, "createBriefApi").mockReturnValue(api);
    const server = makeRuntimeServer();
    server.session.principal.read_only = true;
    const { fake, runtime } = createRuntimeForTest({ server });
    render(<App runtime={runtime} initialSettings={fake.state.settings} initialLabel="brief" />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Open brief: Checkout brief" }));
    expect(await screen.findByRole("button", { name: "Approve brief" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Request changes" })).toBeDisabled();
    expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(0);
  });

  it.each([
    { status: "draft", label: "Submission note (optional)", button: "Submit for review", method: "submitReview" },
    { status: "in_review", label: "Feedback (required to request changes)", button: "Request changes", method: "requestChanges" },
    { status: "in_review", label: "Feedback (required to request changes)", button: "Approve brief", method: "approveBrief" },
  ] as const)("protects unsent text in a hidden Brief until cleared or sent: $button", async ({ status, label, button, method }) => {
    const user = userEvent.setup();
    const api = createFakeBriefApi({ project_id: RUNTIME_PROJECT_ID, status });
    vi.spyOn(brief, "createBriefApi").mockReturnValue(api);
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await screen.findByText("Live updates");
    await user.click(await screen.findByRole("button", { name: "Open brief: Checkout brief" }));
    const input = await screen.findByLabelText(label);
    const send = screen.getByRole("button", { name: button });
    const restartWhileHidden = async (id: string, allowed: boolean) => {
      const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
      const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
      // Mount the modal inside this act call: user-event dispatches additional
      // focus events when Radix focuses it in a hidden window.
      await act(async () => flushSync(() => fake.emit("atrium://prepare-update", id)));
      expect(ready).toHaveBeenCalledWith(id, allowed);
      expect(ready).not.toHaveBeenCalledWith(id, !allowed);
      await act(async () => fake.emit("atrium://finish-update", id));
      hidden.mockRestore();
      visibility.mockRestore();
    };

    await user.type(input, "First draft");
    await user.tab();
    await restartWhileHidden("unsent", false);
    expect(input).toHaveValue("First draft");
    await user.clear(input);
    await user.tab();
    await restartWhileHidden("cleared", true);

    let failSend!: () => void;
    vi.spyOn(api, method).mockImplementationOnce(() =>
      new Promise<never>((_, reject) => { failSend = () => reject(new Error("Review failed")); }));
    await user.type(input, "Check the total");
    await user.click(send);
    const confirm = () => within(screen.getByRole("dialog")).getByRole("button", { name: button });
    expect(api[method]).not.toHaveBeenCalled();
    await restartWhileHidden("confirming", false);
    await user.click(confirm());
    await waitFor(() => expect(api[method]).toHaveBeenCalledOnce());
    await restartWhileHidden("sending", false);
    expect(input).toBeDisabled();
    await act(async () => failSend());
    expect(await screen.findByText("Review failed")).toBeVisible();
    await restartWhileHidden("failed", false);
    expect(input).toHaveValue("Check the total");
    expect(api.state.reviews.get(BRIEF_ID)).toHaveLength(0);

    await user.click(send);
    await user.click(confirm());
    await waitFor(() => expect(document.querySelector("[data-review-action]")).toHaveTextContent("Check the total"));
    expect(api.state.reviews.get(BRIEF_ID)).toEqual([expect.objectContaining({ feedback: "Check the total" })]);
    await restartWhileHidden("sent", true);
  });

  it("keeps a review note protected when the Brief workspace hides the classic editor", async () => {
    const user = userEvent.setup();
    vi.spyOn(brief, "createBriefApi").mockReturnValue(createFakeBriefApi({
      project_id: RUNTIME_PROJECT_ID, workspace: { overview: { summary: "Checkout" } },
    }));
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await screen.findByText("Live updates");
    await user.click(await screen.findByRole("button", { name: "Open brief: Checkout brief" }));
    await user.click(await screen.findByRole("button", { name: "Classic graph editor" }));
    await user.type(screen.getByLabelText("Submission note (optional)"), "Review the totals");
    await user.click(screen.getByRole("button", { name: "Brief workspace" }));
    expect(screen.queryByLabelText("Submission note (optional)")).toBeNull();
    await act(async () => fake.emit("atrium://prepare-update", "workspace"));
    expect(ready).toHaveBeenCalledExactlyOnceWith("workspace", false);
    await act(async () => fake.emit("atrium://finish-update", "workspace"));
    await user.click(screen.getByRole("button", { name: "Classic graph editor" }));
    expect(screen.getByLabelText("Submission note (optional)")).toHaveValue("Review the totals");
  });

  it("keeps a second window frozen past 30 seconds until native aborts the handoff", async () => {
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    vi.useFakeTimers();
    try {
      await act(async () => fake.emit("atrium://prepare-update", "slow"));
      expect(ready).toHaveBeenCalledWith("slow", true);
      await act(async () => { await vi.advanceTimersByTimeAsync(30_001); });
      expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
      expect(fireEvent.keyDown(document.body, { key: "a" })).toBe(false);
      await act(async () => fake.emit("atrium://finish-update", "slow"));
      expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull();
      expect(fireEvent.keyDown(document.body, { key: "a" })).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("recovers a missed finish only after native confirms expiry, even if a readiness reply is lost", async () => {
    const { fake } = await renderWindow({ initialLabel: "brief" });
    const ready = vi.spyOn(fake.bridge, "updaterReady")
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("IPC interrupted"))
      .mockImplementationOnce(() => new Promise<void>(() => {}))
      .mockRejectedValueOnce({ code: "update_expired", message: "Request ended" });
    vi.useFakeTimers();
    try {
      await act(async () => fake.emit("atrium://prepare-update", "missed"));
      await act(async () => { await vi.advanceTimersByTimeAsync(60_000); });
      expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
      await act(async () => { await vi.advanceTimersByTimeAsync(30_000); });
      expect(ready).toHaveBeenLastCalledWith("missed", true);
      expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull();
      await act(async () => { await vi.advanceTimersByTimeAsync(30_000); });
      expect(ready).toHaveBeenCalledTimes(4);
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not unlock the current restart when an earlier readiness reply expires late", async () => {
    const { fake } = await renderWindow({ initialLabel: "hub" });
    let rejectFirst!: () => void;
    const ready = vi.spyOn(fake.bridge, "updaterReady").mockImplementationOnce(() =>
      new Promise<void>((_, reject) => { rejectFirst = () => reject({ code: "update_expired", message: "Request ended" }); }));
    await act(async () => fake.emit("atrium://prepare-update", "first"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("first", true));
    await act(async () => fake.emit("atrium://finish-update", "first"));
    await act(async () => fake.emit("atrium://prepare-update", "second"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("second", true));
    await act(async () => rejectFirst());
    expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
    await act(async () => fake.emit("atrium://finish-update", "second"));
    expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull();
  });

  it("vetoes an update in another window until the Capture draft is safely stored", async () => {
    const user = userEvent.setup();
    const { fake, commands } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: failedCaptureDraft(),
    });
    const ready = vi.spyOn(fake.bridge, "updaterReady");
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    await user.type(await screen.findByLabelText("Summary"), " unsaved changes");
    await user.tab();
    await act(async () => fake.emit("atrium://prepare-update", "first"));
    expect(await screen.findByText("Preparing to restart Atrium…")).toBeVisible();
    expect(ready).toHaveBeenCalledWith("first", false);
    await act(async () => fake.emit("atrium://finish-update", "other-request"));
    expect(screen.getByText("Preparing to restart Atrium…")).toBeVisible();
    await act(async () => fake.emit("atrium://finish-update", "first"));
    expect(screen.getByDisplayValue(/unsaved changes/)).toBeVisible();
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(commands.some(c => c.command === "capture_draft_save" &&
      JSON.stringify(c.args).includes("unsaved changes"))).toBe(true);
    await act(async () => fake.emit("atrium://prepare-update", "second"));
    await waitFor(() => expect(ready).toHaveBeenCalledWith("second", true));
    await act(async () => fake.emit("atrium://finish-update", "second"));
    expect(screen.queryByText("Preparing to restart Atrium…")).toBeNull();
  });

  it("keeps Brief graph edits on cancelled project and shortcut navigation", async () => {
    const user = userEvent.setup();
    await renderWindow({ initialLabel: "brief" });
    await within(screen.getByRole("contentinfo", { name: "Status bar" })).findByText("Live updates");
    await screen.findByRole("button", { name: "Open brief: Checkout brief" });
    // The list refreshes during connection setup; click the currently mounted row.
    fireEvent.click(screen.getByRole("button", { name: "Open brief: Checkout brief" }));
    await user.click(await screen.findByRole("button", { name: "Add node" }));
    await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
    await user.keyboard("{Control>}2{/Control}");
    await user.keyboard("{Escape}");
    expect(screen.getByLabelText("Brief graph canvas").querySelectorAll("[data-node-id]")).toHaveLength(4);
    const storedDraft = () => Object.keys(localStorage).some(key => key.startsWith("atrium.brief.draft.v1:"));
    await waitFor(() => expect(storedDraft()).toBe(true));
    await user.keyboard("{Control>}2{/Control}");
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeVisible();
    expect(storedDraft()).toBe(false);
  });

  it("guards Capture edits until saved, then allows rail navigation", async () => {
    const user = userEvent.setup();
    const { commands } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: failedCaptureDraft(),
    });
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    await user.type(await screen.findByLabelText("Summary"), " edited");
    const design = screen.getByRole("button", { name: "Design" });
    await user.click(design);
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByDisplayValue(/edited/)).toBeVisible();
    await user.click(screen.getByTestId("capture-save-draft"));
    await screen.findByText("Draft saved locally.");
    expect(JSON.stringify(commands.find(c => c.command === "capture_draft_save")?.args)).toContain("edited");
    await user.click(design);
    expect(await screen.findByRole("heading", { name: "Atrium Design" })).toBeVisible();
  });

  it("uses one project switcher and reloads Studio for each selection", async () => {
    const user = userEvent.setup();
    const { server } = await renderWindow({ initialLabel: "studio" });
    await screen.findByText("No design studies yet.");
    await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    expect(document.getElementById("studio-project-switcher")).toBeNull();
    const billing = screen.getByRole("button", { name: /Switch project .*Billing Portal/ });
    expect(billing).toBeVisible();
    await waitFor(() => expect(server.requestIds.some(id =>
      id.includes(`/projects/${RUNTIME_PROJECT_ID_2}/design/studies`))).toBe(true));
    const before = server.requestIds.length;
    await user.click(billing);
    await user.click(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" }));
    expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
    await waitFor(() => expect(server.requestIds.slice(before).some(id =>
      id.includes(`/projects/${RUNTIME_PROJECT_ID}/design/studies`))).toBe(true));
  });

  it("discards Capture edits only after confirming a project switch", async () => {
    const user = userEvent.setup();
    const original = failedCaptureDraft();
    const { commands } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: original,
    });
    await screen.findByRole("button", { name: /Switch project .*Checkout Revamp/ });
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    await user.type(await screen.findByLabelText("Summary"), " unsaved");
    const switchProject = async () => {
      await user.click(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ }));
      await user.click(await screen.findByRole("menuitemradio", { name: "Billing Portal" }));
    };
    await switchProject();
    await user.click(await screen.findByRole("button", { name: "Keep editing" }));
    expect(screen.getByDisplayValue(/unsaved/)).toBeVisible();
    await waitFor(() => expect(commands.some(c => c.command === "capture_draft_save")).toBe(true));
    const copy = commands.find(c => c.command === "capture_draft_save")!.args!.draft as typeof original;
    expect(copy.draft_id).not.toBe(original.draft_id);
    expect(copy.upload_state).toBe("local");
    expect(copy.summary).toContain("unsaved");
    expect(commands.some(c => c.command === "capture_draft_delete")).toBe(false);
    await switchProject();
    await user.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(screen.getByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
    expect(screen.queryByDisplayValue(/unsaved/)).toBeNull();
    await waitFor(() => expect(commands).toContainEqual({
      command: "capture_draft_delete", args: {
        draftId: copy.draft_id,
        expectedRevision: expect.any(String),
        owner: { profileId: "profile-test", serverUrl: "http://127.0.0.1:8080", accountId: RUNTIME_ACCOUNT_ID },
      },
    }));
    for (const command of commands.filter(c => c.command === "capture_draft_save")) {
      expect(command.args?.draft).toMatchObject({ draft_id: copy.draft_id, upload_state: "local" });
    }
  });

  it("uses the routed Studio project on startup without pinning later selection", async () => {
    const user = userEvent.setup();
    const previousUrl = window.location.href;
    window.history.replaceState(null, "", `?project_id=${RUNTIME_PROJECT_ID_2}`);
    try {
      const { server } = await renderWindow({ initialLabel: "studio" });
      await screen.findByText("No design studies yet.");
      expect(server.requestIds.filter(id => id.includes("/design/studies"))).toEqual([
        expect.stringContaining(`/projects/${RUNTIME_PROJECT_ID_2}/design/studies`),
      ]);
      await user.click(screen.getByRole("button", { name: /Switch project .*Billing Portal/ }));
      await user.click(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" }));
      expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
      await waitFor(() => expect(server.requestIds.some(id =>
        id.includes(`/projects/${RUNTIME_PROJECT_ID}/design/studies`))).toBe(true));
    } finally {
      window.history.replaceState(null, "", previousUrl);
    }
  });

  it("reports failed Ops launches without claiming the browser opened", async () => {
    const user = userEvent.setup();
    const { runtime } = await renderWindow({ initialLabel: "studio" });
    vi.spyOn(runtime.native, "externalOpen").mockRejectedValueOnce(new Error("unavailable"));
    await user.click(screen.getByRole("button", { name: "Ops" }));
    expect(await screen.findByText("Could not open Atrium Ops.")).toBeVisible();
    expect(screen.queryByText(/opened in your system browser/)).toBeNull();
  });

  it("mounts HubModule in the Hub window and navigates to Design/Capture/Brief via rail, palette and shortcuts", async () => {
    const user = userEvent.setup();
    const { fake, server, authStatus } = await renderWindow({ initialLabel: "hub" });

    await waitFor(() => {
      expect(document.querySelector('[data-hub-module="hub"]')).not.toBeNull();
    });
    await waitFor(() => {
      expect(server.requestIds).toContain("GET /api/v1/me/preferences");
      expect(authStatus).toHaveBeenCalledTimes(1);
    });
    expect(await screen.findByRole("tab", { name: "Board" })).toBeInTheDocument();
    expect(await screen.findByText("No tasks in this tab.")).toBeInTheDocument();
    // The native login already validated the session. Hub must use that
    // account's shared access projection without a second auth request.
    expect(server.requestIds).not.toContain("GET /api/v1/auth/session");
    await screen.findByRole("button", { name: "Switch project (current: Checkout Revamp)" });
    expect(await screen.findByRole("heading", { name: "Checkout Revamp" })).toBeInTheDocument();
    expect(screen.getByRole("complementary", { name: "Team roster" })).toBeInTheDocument();
    expect(
      server.requestIds.some((entry) =>
        entry.startsWith(`GET /api/v1/projects/${RUNTIME_PROJECT_ID}/board`),
      ),
    ).toBe(true);
    // Old P6-01 runtime placeholder copy is gone.
    expect(
      screen.queryByText(/The full board, task detail and review surfaces are delivered/),
    ).not.toBeInTheDocument();

    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(screen.queryByRole("button", { name: "Open Atrium Design" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Atrium Capture" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Open Atrium Brief" })).not.toBeInTheDocument();

    await user.click(within(rail).getByRole("button", { name: "Design" }));
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    expect(document.querySelector('[data-studio-module="studio"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Capture" }));
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Capture");
    expect(document.querySelector('[data-testid="capture-module"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);
    await user.click(within(rail).getByRole("button", { name: "Brief" }));
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Brief");
    expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull();
    expect(fake.calls.windowOpen).toEqual([]);

    await user.keyboard("{Control>}2{/Control}");
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium Design");
    await user.keyboard("{Control>}3{/Control}");
    expect(within(rail).getByRole("button", { name: "Capture" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await user.keyboard("{Control>}4{/Control}");
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(fake.calls.windowOpen).toEqual([]);

    // Command palette switches modules in the current window too.
    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog");
    await user.type(
      within(palette).getByPlaceholderText("Type a command or search..."),
      "Design",
    );
    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => {
      expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
        "aria-current",
        "page",
      );
    });
    expect(document.title).toBe("Atrium Design");
    expect(fake.calls.windowOpen).toEqual([]);

    // Deep link to Brief opens the Brief window from Hub.
    fake.emit("atrium://deep-link", { window: "brief" });
    await waitFor(() => {
      expect(fake.calls.windowOpen).toEqual(["brief"]);
    });
    // Malicious deep-link payloads stay ignored.
    const openedBefore = fake.calls.windowOpen.length;
    fake.emit("atrium://deep-link", { window: "file:///etc/passwd" });
    expect(fake.calls.windowOpen.length).toBe(openedBefore);
  });

  it("propagates the shell Czech locale into HubModule tabs", async () => {
    await renderWindow({ initialLabel: "hub", locale: "cs" });
    expect(await screen.findByRole("tab", { name: "Tabule" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Znalosti" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Metriky" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Motiv" })).toBeInTheDocument();
  });

  it("mounts StudioModule (Atrium Design) with preloaded session/projects, route state and Czech locale", async () => {
    const english = await renderWindow({ initialLabel: "studio" });
    expect(document.title).toBe("Atrium Design");
    expect(screen.getByRole("heading", { name: "Atrium Design" })).toBeInTheDocument();
    expect(document.querySelector('[data-studio-module="studio"]')).not.toBeNull();
    expect(screen.queryByText("window: studio")).not.toBeInTheDocument();
    expect(await screen.findByRole("button", {
      name: "Switch project (current: Checkout Revamp)",
    })).toBeVisible();
    expect(screen.queryByRole("combobox", { name: "Switch project" })).toBeNull();
    expect(await screen.findByText("No design studies yet.")).toBeInTheDocument();
    expect(
      english.server.requestIds.some((entry) =>
        entry.includes(`/projects/${RUNTIME_PROJECT_ID}/design/studies`),
      ),
    ).toBe(true);

    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Design" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    english.unmount();

    const czech = await renderWindow({ initialLabel: "studio", locale: "cs" });
    expect(await screen.findByText("Zatím žádné designové studie.")).toBeInTheDocument();
    expect(document.querySelector('[data-studio-module="studio"]')).toHaveAttribute(
      "data-studio-locale",
      "cs",
    );
    expect(document.title).toBe("Atrium Design");
    void czech;
  });

  it("mounts CaptureModule with P5-05 Rust commands, visible draft/queue status and the pairing wizard", async () => {
    const user = userEvent.setup();
    const consoleSpies = (["log", "debug", "info", "warn", "error"] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => undefined),
    );
    const draft = failedCaptureDraft();
    const { server, commands } = await renderWindow({
      initialLabel: "capture",
      withCaptureInvoke: true,
      captureDraft: draft,
    });
    expect(document.title).toBe("Atrium Capture");
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(document.querySelector('[data-testid="capture-module"]')).not.toBeNull();
    expect(screen.queryByText("window: capture")).not.toBeInTheDocument();

    await waitFor(() => {
      expect(commands.map((entry) => entry.command)).toEqual(
        expect.arrayContaining([
          "capture_capabilities",
          "capture_draft_list",
          "capture_draft_load",
        ]),
      );
    });
    expect(await screen.findByTestId("capture-header-drafts")).toHaveTextContent("1 draft");
    expect(screen.getByTestId("capture-header-queue")).toHaveTextContent("0 queued · 1 failed");
    const draftItem = await waitFor(() => {
      const item = document.querySelector('[data-upload-state="failed"]');
      expect(item).not.toBeNull();
      return item as HTMLElement;
    });
    expect(draftItem).toHaveTextContent("Display 1");
    expect(draftItem).toHaveTextContent("Upload failed");
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    const liveUpdates = await within(status).findByText("Live updates");
    expect(liveUpdates).toBeVisible();
    expect(liveUpdates.closest("[data-connection-state]")).toHaveAttribute("data-connection-state", "live");
    expect(screen.queryByTestId("capture-status-connection")).toBeNull();

    // Pairing wizard opens from the Capture header connectionSlot and calls the P5-01 token API.
    const trigger = screen.getByRole("button", { name: "Connect extension" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", {
      name: "Connect Atrium Capture extension",
    });
    expect(within(dialog).getByTestId("pairing-server-url")).toHaveTextContent(
      "http://127.0.0.1:8080",
    );
    expect(within(dialog).getByLabelText(/Checkout Revamp/)).toBeChecked();
    await user.click(within(dialog).getByTestId("pairing-create"));
    const tokenInput = (await within(dialog).findByLabelText(
      "One-time extension token",
    )) as HTMLInputElement;
    expect(tokenInput.value).toBe(RUNTIME_CREATED_TOKEN);
    expect(server.state.createRequests).toHaveLength(1);
    const body = server.state.createRequests[0]!;
    expect(body).toEqual({
      name: "Atrium Capture on Local server",
      scopes: [...CAPTURE_PAIRING_SCOPES],
      project_ids: [RUNTIME_PROJECT_ID],
      read_only: false,
    });
    const scopes = body.scopes as string[];
    expect(scopes).not.toContain("ops:admin");
    expect(scopes).not.toContain("token:manage");
    expect(scopes).not.toContain("audit:read");
    expect(scopes.every((scope) => !scope.includes("*"))).toBe(true);
    expect(JSON.stringify(server.state.createRequests[0])).not.toContain(RUNTIME_CREATED_TOKEN);
    expect(server.state.tokens.some((token) => token.id !== RUNTIME_TOKEN_ID)).toBe(true);
    expect(JSON.stringify(server.state.tokens)).not.toContain(RUNTIME_CREATED_TOKEN);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
    for (const spy of consoleSpies) {
      expect(JSON.stringify(spy.mock.calls)).not.toContain(RUNTIME_CREATED_TOKEN);
      spy.mockRestore();
    }

    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(document.body.textContent ?? "").not.toContain(RUNTIME_CREATED_TOKEN);
  });

  it("falls back safely in a non-Tauri runtime without capture invoke", async () => {
    await renderWindow({ initialLabel: "capture" });
    expect(screen.getByRole("heading", { name: "Atrium Capture" })).toBeInTheDocument();
    expect(
      await screen.findByText("Screen capture is unavailable on this build."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Connect extension" })).toBeInTheDocument();
    expect(document.querySelector('[data-testid="capture-drafts-empty"]')).not.toBeNull();
  });

  it("uploads a local screenshot, saves its study and opens the correct project in Studio", async () => {
    const user = userEvent.setup();
    const draft = failedCaptureDraft({
      project_id: RUNTIME_PROJECT_ID_2,
      upload_state: "local",
      last_error: null,
      summary: "Improve the billing form",
    });
    const { server, commands, fake } = await renderWindow({
      initialLabel: "capture", withCaptureInvoke: true, captureDraft: draft,
    });
    await user.click(await screen.findByRole("button", { name: /Restore.*Display 1/ }));
    expect(screen.getByText(/uses the selected screenshot’s description and notes/i)).toHaveTextContent(/original image stays out/i);
    await user.click(await screen.findByRole("button", { name: "Create design study" }));
    const link = await screen.findByRole("link", { name: "Open design study" });
    expect(commands.filter(c => c.command === "capture_upload")).toHaveLength(1);
    const saves = commands.filter(c => c.command === "capture_draft_save");
    expect(saves.map(item => item.args?.expectedRevision)).toEqual(["1", "2", "3"]);
    for (const save of saves) expect(save.args?.draft).not.toHaveProperty("media_data_url");
    expect(commands.find(c => c.command === "capture_upload")?.args).toMatchObject({
      draftId: draft.draft_id, expectedRevision: "3",
    });
    expect(commands.find(c => c.command === "capture_upload")?.args?.request).toMatchObject({
      project_id: RUNTIME_PROJECT_ID_2, media_mime: "image/png", media_base64: expect.any(String),
    });
    expect(commands.some(c => c.command.startsWith("capture_intake"))).toBe(false);
    const studyPost = fake.calls.api.find(r => r.method === "POST" && r.path.endsWith("/design/studies"));
    expect(studyPost?.body).toMatchObject({ brief: expect.stringContaining(draft.summary) });
    const attempt = commands.filter(c => c.command === "capture_draft_study").map(c => c.args);
    expect(attempt).toEqual([
      expect.objectContaining({ draftId: draft.draft_id, expectedRevision: "4", operation: { kind: "begin" } }),
      expect.objectContaining({ draftId: draft.draft_id, expectedRevision: "5", operation: {
        kind: "confirm", request_id: studyPost?.idempotency_key?.split(":")[1],
      } }),
    ]);
    expect(attempt[0]?.owner).toEqual(saves[0]?.args?.owner);
    expect(JSON.stringify(attempt)).not.toContain(draft.summary);
    expect(JSON.stringify(studyPost?.body)).not.toContain(draft.media_data_url.split(",")[1]);
    expect(fake.calls.api.filter(r => r.method === "POST" && r.path.endsWith("/design/studies"))).toEqual([
      expect.objectContaining({
        path: `/api/v1/projects/${RUNTIME_PROJECT_ID_2}/design/studies`,
        idempotency_key: expect.stringMatching(/^desktop-design_study:/),
      }),
    ]);
    expect(server.designStudies.get(RUNTIME_STUDY_ID)).toMatchObject({
      project_id: RUNTIME_PROJECT_ID_2, brief: expect.stringContaining(draft.summary), state: "generating",
    });
    await user.click(link);
    await waitFor(() => expect(document.querySelector('[data-study-detail="loaded"]')).toBeVisible());
    expect(screen.getByRole("button", { name: /Switch project .*Billing Portal/ })).toBeVisible();
    expect(document.getElementById("studio-project-switcher")).toBeNull();
    await user.click(screen.getByRole("button", { name: /Switch project .*Billing Portal/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Checkout Revamp" }));
    expect(await screen.findByText("No design studies yet.")).toBeVisible();
    expect(server.requestIds.some(id => id.includes(`/projects/${RUNTIME_PROJECT_ID}/design/studies/${RUNTIME_STUDY_ID}`))).toBe(false);
  });

  it("creates a design study from Capture via the auto-start API and opens its Studio deep link", async () => {
    const user = userEvent.setup();
    const draft = failedCaptureDraft({
      project_id: RUNTIME_PROJECT_ID,
      page_title: "Checkout page",
      summary: "Fix the overlapping checkout button",
      upload_state: "uploaded",
      last_error: null,
      receipt: {
        capture_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e30",
        round_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e31",
        round_number: 1,
        submitted_at: RUNTIME_TIME,
      },
    });
    const { server, fake } = await renderWindow({
      initialLabel: "capture",
      withCaptureInvoke: true,
      captureDraft: draft,
    });
    const restore = await screen.findByRole("button", { name: "Restore: Checkout page" });
    await user.click(restore);
    await user.click(await screen.findByTestId("capture-create-study"));
    const link = await screen.findByRole("link", { name: "Open design study" });
    const expectedDeepLink = `atrium://open?window=studio&project_id=${RUNTIME_PROJECT_ID}&study_id=${RUNTIME_STUDY_ID}`;
    expect(link).toHaveAttribute("href", expectedDeepLink);
    expect(link).toHaveAttribute("data-deep-link", expectedDeepLink);
    expect(
      server.requestIds.some((entry) =>
        entry.startsWith(
          `POST /api/v1/projects/${RUNTIME_PROJECT_ID}/design/studies`,
        ),
      ),
    ).toBe(true);
    expect(fake.calls.api.find(r => r.path.endsWith("/design/studies") && r.method === "POST")?.body).toMatchObject({
      source_capture: { capture_id: draft.receipt!.capture_id, round_id: draft.receipt!.round_id },
    });
    expect(server.designStudies.get(RUNTIME_STUDY_ID)).toMatchObject({
      brief: expect.stringContaining(draft.summary),
      title: "Checkout page",
      state: "generating",
      status: "brief_ready",
    });
    expect(
      server.requestIds.some((entry) => entry.includes("/capture-intake") || entry.includes("/tasks")),
    ).toBe(false);

    await user.click(link);
    await waitFor(() =>
      expect(document.querySelector('[data-study-detail="loaded"]')).not.toBeNull(),
    );
    expect(document.title).toBe("Atrium Design");
    expect(document.querySelector("[data-study-id]")?.getAttribute("data-study-id")).toBe(
      RUNTIME_STUDY_ID,
    );
    expect(screen.getByRole("heading", { name: "Checkout page" })).toBeInTheDocument();
    expect(document.querySelector('[data-generation-panel="true"]')).toHaveAttribute(
      "data-generation-state",
      "queued",
    );
    expect(document.querySelector('[data-variant-stage="empty"]')).toHaveAttribute(
      "data-variant-generating",
      "true",
    );
  }, 15000);

  it("mounts BriefModule in the Brief window with auth/project context, locale and deep links", async () => {
    const user = userEvent.setup();
    const english = await renderWindow({ initialLabel: "brief" });
    const { fake } = english;
    expect(document.title).toBe("Atrium Brief");
    expect(screen.getByRole("heading", { name: "Atrium Brief" })).toBeInTheDocument();
    expect(document.querySelector('[data-brief-module="brief"]')).not.toBeNull();
    expect(screen.queryByText("window: brief")).not.toBeInTheDocument();
    expect(screen.queryByText(/Shell scaffold for brief/)).not.toBeInTheDocument();
    // The shell shares one auto-selected project with Hub, Capture and Brief.
    await waitFor(() => {
      const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
      expect(briefModule).toHaveAttribute("data-brief-project-id", RUNTIME_PROJECT_ID);
      expect(screen.getByRole("button", { name: /Switch project .*Checkout Revamp/ })).toBeVisible();
    });
    expect(screen.queryByText("Select a project in the shell to author briefs.")).not.toBeInTheDocument();
    expect(screen.queryByText("Brief authoring arrives in P8-01")).not.toBeInTheDocument();
    const rail = screen.getByRole("navigation", { name: "Workspace modules" });
    expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    const status = screen.getByRole("contentinfo", { name: "Status bar" });
    expect(within(status).getByText(`v${(await import("../package.json")).version}`)).toBeInTheDocument();
    await waitFor(() => {
      expect(within(status).getByText("Live updates")).toBeInTheDocument();
    });
    await user.click(within(rail).getByRole("button", { name: "Hub" }));
    expect(within(rail).getByRole("button", { name: "Hub" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(document.title).toBe("Atrium");
    await waitFor(() => {
      expect(document.querySelector('[data-hub-module="hub"]')).not.toBeNull();
    });
    expect(fake.calls.windowOpen).not.toContain("hub");

    // Deep link into the already-open Brief window switches back and updates project context (ids only).
    fake.emit("atrium://deep-link", {
      window: "brief",
      project_id: RUNTIME_PROJECT_ID,
    });
    await waitFor(() => {
      expect(within(rail).getByRole("button", { name: "Brief" })).toHaveAttribute(
        "aria-current",
        "page",
      );
      expect(screen.getAllByText(/Checkout Revamp/).length).toBeGreaterThan(0);
    });
    const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
    expect(briefModule).toHaveAttribute("data-brief-project-id", RUNTIME_PROJECT_ID);
    expect(await within(briefModule).findByText("Checkout brief")).toBeVisible();
    expect(document.body.textContent ?? "").not.toContain("atr_pat_");
    english.unmount();

    const cs = await renderWindow({ initialLabel: "brief", locale: "cs" });
    await waitFor(() => {
      const briefModule = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
      expect(briefModule).toHaveAttribute("data-brief-project-id", RUNTIME_PROJECT_ID);
      expect(within(briefModule).getByText("Checkout brief")).toBeVisible();
    });
    expect(
      screen.queryByText("Pro tvorbu zadání vyberte v obalu aplikace projekt."),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Tvorba zadání přijde v P8-01")).not.toBeInTheDocument();
    expect(
      screen.getByRole("navigation", { name: "Moduly pracovního prostoru" }),
    ).toBeInTheDocument();
    void cs;
  });

  it("captures module failures in a value-free error boundary and recovers on reload", async () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => undefined);
    function Bomb({ throwError }: { throwError: boolean }) {
      if (throwError) throw new Error(`boom ${RUNTIME_CREATED_TOKEN}`);
      return <div>Module recovered</div>;
    }
    const { rerender } = render(
      <ModuleErrorBoundary
        title="Atrium Design"
        titleLabel="Module error"
        body="This module could not be displayed. No tokens or request data are shown."
        retryLabel="Reload module"
      >
        <Bomb throwError />
      </ModuleErrorBoundary>,
    );
    const boundary = await screen.findByTestId("module-error-boundary");
    expect(boundary).toHaveTextContent("Atrium Design · Module error");
    expect(boundary).toHaveTextContent("No tokens or request data are shown.");
    expect(boundary.textContent ?? "").not.toContain(RUNTIME_CREATED_TOKEN);
    expect(boundary.textContent ?? "").not.toContain("boom");
    rerender(
      <ModuleErrorBoundary
        title="Atrium Design"
        titleLabel="Module error"
        body="This module could not be displayed. No tokens or request data are shown."
        retryLabel="Reload module"
      >
        <Bomb throwError={false} />
      </ModuleErrorBoundary>,
    );
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Reload module" }));
    expect(await screen.findByText("Module recovered")).toBeInTheDocument();
    consoleError.mockRestore();
  });
});

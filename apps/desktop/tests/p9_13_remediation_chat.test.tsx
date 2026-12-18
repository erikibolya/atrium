import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule, createHubI18n } from "../src/modules/hub";
import type { AccountPreferencesView, PreferencesCache } from "../src/modules/hub/types";
import { PROJECT_ID, createFakeHubApi, makeSession } from "./p6_03_fakes";

function memoryCache(initial?: AccountPreferencesView): PreferencesCache {
  let stored: AccountPreferencesView | null = initial ? JSON.parse(JSON.stringify(initial)) : null;
  return {
    load: () => (stored ? JSON.parse(JSON.stringify(stored)) : null),
    save: (value) => {
      stored = JSON.parse(JSON.stringify(value)) as AccountPreferencesView;
    },
    clear: () => {
      stored = null;
    },
  };
}

const managerSession = () =>
  makeSession({
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "manager",
      },
    ],
  });

const viewerSession = () =>
  makeSession({
    available_projects: [
      {
        id: PROJECT_ID,
        name: "Checkout Revamp",
        slug: "checkout-revamp",
        status: "active",
        role: "viewer",
      },
    ],
  });

async function openTask(
  api: ReturnType<typeof createFakeHubApi>,
  user: ReturnType<typeof userEvent.setup>,
) {
  render(<HubModule api={api} preferencesCache={memoryCache()} />);
  await screen.findByText("Add receipt PDF export");
  await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
  const detail = await screen.findByRole("region", { name: "Overview" });
  return { detail, chat: within(detail).getByTestId("remediation-chat") };
}

describe("P9-13 remediation chat panel", () => {
  it("opens a seeded read-only chat, sends, uses guidance, closes and starts a new one", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: { session: managerSession(), remediationChats: [] },
    });
    const { chat } = await openTask(api, user);
    expect(within(chat).getByText("Remediation chat")).toBeInTheDocument();
    expect(
      within(chat).getByText(/Read-only conversation seeded with the task/),
    ).toBeInTheDocument();
    await user.click(within(chat).getByRole("button", { name: "Open remediation chat" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "openRemediationChat")).toBe(true),
    );
    const context = await within(chat).findByText(/Read-only notice: this conversation cannot edit/);
    expect(context).toBeInTheDocument();
    expect(chat.querySelector('[data-chat-kind="context"]')).not.toBeNull();
    expect(chat.getAttribute("data-chat-status")).toBe("active");
    expect(api.state.remediationChats).toHaveLength(1);
    const chatId = api.state.remediationChats[0]!.id;

    // Local empty validation does not call the server.
    await user.click(within(chat).getByRole("button", { name: "Send" }));
    expect(await within(chat).findByText("Write a message first.")).toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "sendRemediationChatMessage")).toBe(false);

    const input = within(chat).getByLabelText("Message") as HTMLTextAreaElement;
    await user.type(input, "Why does pagination fail? token=TEST_Secret_123");
    await user.click(within(chat).getByRole("button", { name: "Send" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "sendRemediationChatMessage")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "sendRemediationChatMessage")?.args).toEqual([
      PROJECT_ID,
      api.state.task.id,
      chatId,
      "Why does pagination fail? token=TEST_Secret_123",
    ]);
    expect(
      await within(chat).findByText(/Inspect the failing pagination test and rerun verification/),
    ).toBeInTheDocument();
    const messages = chat.querySelectorAll("[data-chat-message]");
    expect(messages).toHaveLength(3);
    const human = chat.querySelector('[data-chat-author="human"]') as HTMLElement;
    expect(human).not.toBeNull();
    expect(human.textContent).toContain("token=[REDACTED]");
    expect(human.textContent).not.toContain("TEST_Secret_123");
    expect(api.state.remediationChats[0]!.messages).toHaveLength(3);

    // Use the agent answer as retry guidance; the human still saves it explicitly.
    const guidanceButton = within(chat).getByRole("button", { name: "Use as retry guidance" });
    await user.click(guidanceButton);
    const dialog = await screen.findByRole("dialog", { name: "Edit retry guidance" });
    const retryField = within(dialog).getByRole("textbox") as HTMLTextAreaElement;
    expect(retryField.value).toBe(
      "Inspect the failing pagination test and rerun verification.",
    );
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    // Close preserves history and blocks sending; New creates a fresh seeded conversation.
    await user.click(within(chat).getByRole("button", { name: "Close conversation" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "closeRemediationChat")).toBe(true),
    );
    await waitFor(() => expect(chat.getAttribute("data-chat-status")).toBe("closed"));
    expect(within(chat).getByText("Conversation closed")).toBeInTheDocument();
    expect(chat.querySelectorAll("[data-chat-message]")).toHaveLength(4);
    expect(within(chat).queryByLabelText("Message")).not.toBeInTheDocument();
    expect(api.state.remediationChats[0]!.status).toBe("closed");

    await user.click(within(chat).getByRole("button", { name: "New conversation" }));
    await waitFor(() => expect(api.state.remediationChats).toHaveLength(2));
    await waitFor(() => expect(chat.getAttribute("data-chat-status")).toBe("active"));
    const newId = api.state.remediationChats[1]!.id;
    expect(newId).not.toBe(chatId);
    expect(chat.querySelectorAll("[data-chat-message]")).toHaveLength(1);
    expect(api.calls.filter((call) => call.method === "openRemediationChat").at(-1)?.args).toEqual([
      PROJECT_ID,
      api.state.task.id,
      { new: true },
    ]);
  }, 30000);

  it("keeps the chat read-only for viewers and provides EN/CS catalog strings", async () => {
    const user = userEvent.setup({ delay: null });
    const api = createFakeHubApi({
      state: { session: viewerSession(), remediationChats: [] },
    });
    const { chat } = await openTask(api, user);
    const openButton = within(chat).getByRole("button", { name: "Open remediation chat" });
    expect(openButton).toBeDisabled();
    expect(within(chat).queryByLabelText("Message")).not.toBeInTheDocument();
    expect(api.calls.some((call) => call.method === "openRemediationChat")).toBe(false);

    const en = createHubI18n("en");
    const cs = createHubI18n("cs");
    expect(en.t("task.section.chat")).toBe("Remediation chat");
    expect(en.t("chat.useGuidance")).toBe("Use as retry guidance");
    expect(cs.t("task.section.chat")).toBe("Nápravný chat");
    expect(cs.t("chat.useGuidance")).toBe("Použít jako pokyn k opakování");
  }, 30000);
});

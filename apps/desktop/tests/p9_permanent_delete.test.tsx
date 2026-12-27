import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HubModule } from "../src/modules/hub";
import { HubApiError } from "../src/modules/hub/types";
import type { AccountPreferencesView, PreferencesCache } from "../src/modules/hub/types";
import {
  createFakeHubApi,
  makeProject,
  makeSession,
  PROJECT_ID,
  TASK_ID,
} from "./p6_03_fakes";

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

async function openProjectSettings(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "More actions" }));
  await user.click(await screen.findByRole("menuitem", { name: "Project settings" }));
  return screen.findByRole("dialog", { name: "Project settings" });
}

const OTHER_PROJECT_ID = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02";

describe("P9-08 permanent delete confirmation UI", () => {
  it("requires the exact project name, supports replacement selection and calls the permanent endpoint", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        projects: [
          makeProject(),
          makeProject({
            id: OTHER_PROJECT_ID,
            name: "Payments v2",
            slug: "payments-v2",
            status: "archived",
            archived_at: "2026-12-01T10:00:00.000Z",
            revision: 1,
          }),
        ],
        session: makeSession({
          available_projects: [
            {
              id: PROJECT_ID,
              name: "Checkout Revamp",
              slug: "checkout-revamp",
              status: "active",
              role: "manager",
            },
            { id: OTHER_PROJECT_ID, name: "Payments v2", slug: "payments-v2", status: "archived", role: "manager" },
          ],
        }),
      },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const settings = await openProjectSettings(user);

    await user.click(within(settings).getByRole("button", { name: "Delete permanently" }));
    const dialog = await screen.findByRole("dialog", {
      name: "Permanently delete this project?",
    });
    expect(
      within(dialog).getByText(/repository checkout and user files outside owned records are kept untouched/i),
    ).toBeInTheDocument();
    const confirm = within(dialog).getByRole("button", { name: "Delete permanently" });
    expect(confirm).toBeDisabled();

    const input = within(dialog).getByLabelText("Type the exact name to confirm");
    await user.type(input, "checkout revamp");
    expect(within(dialog).getByText("The name does not match.")).toBeInTheDocument();
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(confirm).toBeDisabled();

    await user.clear(input);
    await user.type(input, "Checkout Revamp");
    expect(confirm).toBeEnabled();

    const replacement = within(dialog).getByLabelText(
      "Replacement project (required when deleting the last active project)",
    );
    await user.selectOptions(replacement, OTHER_PROJECT_ID);
    await user.click(confirm);

    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "permanentlyDeleteProject")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "permanentlyDeleteProject")?.args).toEqual([
      PROJECT_ID,
      { confirmation: "Checkout Revamp", expected_revision: 3,
        replacement_project_id: OTHER_PROJECT_ID, expected_replacement_revision: 1 },
    ]);
    expect(api.state.projects.map((project) => project.id)).toEqual([OTHER_PROJECT_ID]);
    expect(api.state.projects[0]).toMatchObject({ status: "active", revision: 2 });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Permanently delete this project?" })).not.toBeInTheDocument(),
    );
  }, 20000);

  it("requires the exact task title, shows server refusals inline and calls the task permanent endpoint", async () => {
    const user = userEvent.setup();
    const session = makeSession();
    session.available_projects[0]!.role = "manager";
    const api = createFakeHubApi({ state: { session } });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    await user.click(screen.getByRole("button", { name: /Add receipt PDF export/ }));
    await screen.findByRole("region", { name: "Overview" });

    await user.click(screen.getByRole("button", { name: "More task actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Delete permanently" }));
    let dialog = await screen.findByRole("dialog", {
      name: "Permanently delete this task?",
    });
    const confirm = within(dialog).getByRole("button", { name: "Delete permanently" });
    const input = within(dialog).getByLabelText("Type the exact task title to confirm");
    await user.type(input, "Add receipt PDF");
    expect(within(dialog).getByText("The name does not match.")).toBeInTheDocument();
    expect(confirm).toBeDisabled();
    await user.clear(input);
    await user.type(input, "Add receipt PDF export");
    expect(confirm).toBeEnabled();

    const original = api.permanentlyDeleteTask.bind(api);
    api.permanentlyDeleteTask = async () => {
      throw new HubApiError(409, {
        code: "conflict",
        message: "Task has an active run and cannot be permanently deleted.",
        details: { reason: "active_run" },
      });
    };
    await user.click(confirm);
    expect(await within(dialog).findByTestId("permanent-delete-error")).toBeInTheDocument();
    expect(api.state.board.items.some((item) => item.id === TASK_ID)).toBe(true);

    api.permanentlyDeleteTask = original;
    dialog = screen.getByRole("dialog", { name: "Permanently delete this task?" });
    await user.click(within(dialog).getByRole("button", { name: "Delete permanently" }));
    await waitFor(() =>
      expect(api.calls.some((call) => call.method === "permanentlyDeleteTask")).toBe(true),
    );
    expect(api.calls.find((call) => call.method === "permanentlyDeleteTask")?.args).toEqual([
      TASK_ID,
      { confirmation: "Add receipt PDF export", expected_revision: 4 },
    ]);
    await waitFor(() =>
      expect(api.state.board.items.some((item) => item.id === TASK_ID)).toBe(false),
    );
  }, 20000);
});

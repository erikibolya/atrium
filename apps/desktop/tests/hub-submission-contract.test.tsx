import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { TaskCreateDialog } from "../src/modules/hub/TaskCreateDialog";
import { HubI18nProvider } from "../src/modules/hub/i18n";
import { createFakeHubApi, makeRole, PROJECT_ID, TEAM_ID } from "./p6_03_fakes";

it.each(["Create task", "Save to backlog"])(
  "checks the chosen role on %s and every lookup without an explicit team",
  async name => {
    const api = createFakeHubApi({ state: { roles: [makeRole({ key: "editor", name: "Editor" })] } });
    const createTask = api.createTask;
    const createIntake = api.createIntake;
    let task!: Awaited<ReturnType<typeof createTask>>;
    let intake!: Awaited<ReturnType<typeof createIntake>>;
    const backlog = vi.spyOn(api, "createTask").mockImplementation(async (...args) => {
      task = await createTask(...args);
      return { ...task, role_key: "programmer" };
    });
    const queue = vi.spyOn(api, "createIntake").mockImplementation(async (...args) => {
      intake = await createIntake(...args);
      task = intake.task;
      return { ...intake, task: { ...task, role_key: "programmer" } };
    });
    const lookupTask = vi.fn(async () => task)
      .mockImplementationOnce(async () => ({ ...task, role_key: undefined }));
    const lookupIntake = vi.fn(async () => intake)
      .mockImplementationOnce(async () => ({ ...intake, task: { ...task, role_key: undefined } }));
    api.replayTask = lookupTask;
    api.replayIntake = lookupIntake;
    const submit = name === "Create task" ? queue : backlog;
    const lookup = name === "Create task" ? lookupIntake : lookupTask;
    const created = vi.fn();
    const close = vi.fn();
    const user = userEvent.setup({ delay: null });
    render(<HubI18nProvider locale="en">
      <TaskCreateDialog api={api} projectId={PROJECT_ID} canWrite canQueue onCreated={created} onClose={close} />
    </HubI18nProvider>);
    await user.click(screen.getByRole("button", { name: "Advanced" }));
    await user.selectOptions(screen.getByLabelText("Role"), await screen.findByRole("option", { name: /Editor/ }));
    await user.type(screen.getByLabelText("Message"), "Edit receipts");
    const send = screen.getByRole("button", { name });
    await user.click(send);
    expect(submit.mock.calls[0]?.[1]).not.toHaveProperty("team_id");
    expect(task).toMatchObject({ role_key: "editor", team_id: TEAM_ID });
    expect(close).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent("The task may already exist");
    const check = () => screen.getByRole("button", { name: "Check submission" });
    await user.click(check());
    expect(screen.getByRole("alert")).toHaveTextContent("Check again later");
    expect(send).toBeDisabled();
    expect(created).not.toHaveBeenCalled();
    await user.click(check());
    expect(created).toHaveBeenCalledWith(task);
    expect(close).toHaveBeenCalledTimes(1);
    expect(lookup.mock.calls).toEqual([...submit.mock.calls, ...submit.mock.calls]);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(api.state.board.items.filter(item => item.title === "Edit receipts")).toHaveLength(1);
  },
);

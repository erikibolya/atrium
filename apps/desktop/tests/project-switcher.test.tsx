import { useState } from "react";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { ProjectSwitcher } from "../src/app/runtime/project-switcher";
import { I18nProvider } from "../src/lib/i18n";
import { makeProject } from "./p6_03_fakes";

const projects = [
  makeProject({ id: "old", name: "CHECKOUT", slug: "old-shop", status: "archived" }),
  makeProject({ id: "east", name: "Checkout", slug: "east-shop" }),
  makeProject({ id: "west", name: "Checkout", slug: "west-shop" }),
  ...["Billing", "Delivery", "Support"].map((name) =>
    makeProject({ id: name, name, slug: name.toLowerCase() }),
  ),
];

function Picker() {
  const [id, setId] = useState("east");
  return (
    <I18nProvider locale="en">
      <ProjectSwitcher
        projects={projects}
        selectedProjectId={id}
        canCreateProject={false}
        canManageProject={false}
        onSelectProject={setId}
        onOpenProjectSettings={() => undefined}
        onCreateProject={() => undefined}
      />
    </I18nProvider>
  );
}

it("keeps duplicate names identifiable across filtering, switching and archived rows", async () => {
  const user = userEvent.setup();
  render(<Picker />);
  const trigger = screen.getByRole("button");
  expect(trigger).toHaveTextContent("east-shop");
  await user.click(trigger);
  expect(screen.queryByRole("menuitemradio", { name: /old-shop/ })).toBeNull();
  await user.click(screen.getByRole("menuitem", { name: /Archived.*1/ }));
  const archived = await screen.findByRole("menuitemradio", { name: /CHECKOUT.*old-shop/ });
  expect(archived).toHaveTextContent("Archived");
  expect(within(archived).getByText("old-shop")).toBeVisible();
  expect(screen.getByRole("menuitemradio", { name: "Billing" })).toHaveTextContent(/^BillingLive$/);
  await user.type(screen.getByRole("searchbox"), "west-shop");
  expect(screen.getAllByRole("menuitemradio")).toHaveLength(1);
  const west = screen.getByRole("menuitemradio", { name: /Checkout.*west-shop/ });
  expect(within(west).getByText("west-shop")).toBeVisible();
  await user.click(west);
  expect(trigger).toHaveAccessibleName(/Switch project.*Checkout.*west-shop/);
  expect(trigger).toHaveTextContent("west-shop");
  await user.click(trigger);
  const checked = await screen.findByRole("menuitemradio", { checked: true });
  expect(checked).toHaveAttribute("data-project-id", "west");
  expect(screen.queryByRole("menuitemradio", { name: /old-shop/ })).toBeNull();
  await user.type(screen.getByRole("searchbox"), "old-shop");
  await user.click(screen.getByRole("menuitemradio", { name: /old-shop/ }));
  expect(trigger).toHaveTextContent("Archived");
});

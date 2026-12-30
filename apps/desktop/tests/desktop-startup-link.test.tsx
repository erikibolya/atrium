import { render, screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { App } from "../src/app/App";
import { createRuntimeForTest, RUNTIME_PROJECT_ID, RUNTIME_PROJECT_ID_2 } from "./p6_05_runtime_fakes";

it("keeps a native link received during startup and never requests the default project's Brief", async () => {
  const { fake, runtime } = createRuntimeForTest();
  const subscribe = runtime.native.onEvent;
  runtime.native.onEvent = (name, handler) => {
    const subscription = subscribe(name, handler);
    if (name === "atrium://deep-link") {
      fake.emit(name, { window: "brief", project_id: RUNTIME_PROJECT_ID_2 });
    }
    return subscription;
  };
  render(<App initialLabel="brief" runtime={runtime} initialSettings={fake.state.settings} />);
  expect(await screen.findByRole("button", { name: /Switch project .*Billing Portal/ }, { timeout: 5000 })).toBeVisible();
  await waitFor(() => expect(document.querySelector("[data-brief-module]"))
    .toHaveAttribute("data-brief-project-id", RUNTIME_PROJECT_ID_2));
  expect(fake.calls.api.some(call => call.path.includes(`/${RUNTIME_PROJECT_ID}/briefs`))).toBe(false);
});

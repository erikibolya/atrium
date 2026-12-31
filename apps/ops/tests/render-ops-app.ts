import type { ReactElement } from "react";
import { act, render } from "@testing-library/react";
import { vi } from "vitest";

export async function renderOpsApp(app: ReactElement) {
  // Flush the fake session first. The section import starts only when React
  // renders the lazy shell, so each Suspense boundary needs its own act.
  const view = await act(async () => render(app));
  await act(() => vi.dynamicImportSettled());
  await act(() => vi.dynamicImportSettled());
  return view;
}

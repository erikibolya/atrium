import { act } from "@testing-library/react";
import { vi } from "vitest";

// The native auth result triggers the first lazy import on the next commit.
// Finish the module transformation before querying the rendered workspace.
export async function settleWorkspaceImports() {
  await act(async () => {});
  await act(() => vi.dynamicImportSettled());
}

import { describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  BUILT_IN_THEMES,
  getBuiltInTheme,
  validateTheme,
  type ThemeInput,
} from "@atrium/tokens";
import { ThemePicker, ThemeProvider, applyThemeToDocument, resolveTheme, useTheme } from "../src";

function ThemeReadout() {
  const { preference, resolvedThemeId, theme, isSystem } = useTheme();
  return (
    <div>
      <span data-testid="preference">{preference}</span>
      <span data-testid="resolved">{resolvedThemeId}</span>
      <span data-testid="theme-name">{theme.name}</span>
      <span data-testid="is-system">{String(isSystem)}</span>
    </div>
  );
}

function renderWithProvider(defaultTheme = "atrium-dark", customThemes?: ThemeInput[]) {
  return render(
    <ThemeProvider defaultTheme={defaultTheme} customThemes={customThemes}>
      <ThemePicker />
      <ThemeReadout />
    </ThemeProvider>,
  );
}

describe("ThemeProvider", () => {
  it("applies Atrium Dark by default with data attribute and token CSS variables", () => {
    renderWithProvider();
    const dark = getBuiltInTheme("atrium-dark")!;
    const root = document.documentElement;
    expect(root.dataset.atriumTheme).toBe("atrium-dark");
    expect(root.style.getPropertyValue("--atrium-bg-panel")).toBe(dark.tokens.surfaces["bg-panel"]);
    expect(root.style.getPropertyValue("--atrium-brand")).toBe(dark.tokens.brand.brand);
    expect(root.style.getPropertyValue("--atrium-text-primary")).toBe(
      dark.tokens.text["text-primary"],
    );
    expect(root.style.colorScheme).toBe("dark");
    expect(screen.getByTestId("theme-name")).toHaveTextContent("Atrium Dark");
    expect(screen.getByRole("button", { name: "Theme: Atrium Dark" })).toBeInTheDocument();
  });

  it("switches between all built-in themes via the theme picker", async () => {
    const user = userEvent.setup();
    renderWithProvider();
    const root = document.documentElement;
    for (const theme of BUILT_IN_THEMES) {
      await user.click(screen.getByRole("button", { name: /^Theme:/ }));
      const item = await screen.findByRole("menuitemradio", {
        name: new RegExp(theme.name),
      });
      await user.click(item);
      await waitFor(() => {
        expect(root.dataset.atriumTheme).toBe(theme.id);
      });
      expect(root.style.getPropertyValue("--atrium-brand")).toBe(theme.tokens.brand.brand);
      expect(root.style.getPropertyValue("--atrium-bg-window")).toBe(
        theme.tokens.surfaces["bg-window"],
      );
      expect(screen.getByTestId("resolved")).toHaveTextContent(theme.id);
      expect(screen.getByTestId("theme-name")).toHaveTextContent(theme.name);
      expect(
        screen.getByRole("button", { name: `Theme: ${theme.name}` }),
      ).toBeInTheDocument();
    }
  });

  it("lists System-follow and all four built-in themes in the picker", async () => {
    const user = userEvent.setup();
    renderWithProvider();
    await user.click(screen.getByRole("button", { name: /^Theme:/ }));
    expect(await screen.findByRole("menuitemradio", { name: /System/ })).toBeInTheDocument();
    for (const theme of BUILT_IN_THEMES) {
      expect(
        screen.getByRole("menuitemradio", { name: new RegExp(theme.name) }),
      ).toBeInTheDocument();
    }
  });

  it("follows prefers-color-scheme for System-follow and reacts to changes", async () => {
    let changeListener: ((event: MediaQueryListEvent) => void) | undefined;
    const mql = {
      matches: true,
      media: "(prefers-color-scheme: light)",
      addEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) => {
        changeListener = listener;
      },
      removeEventListener: vi.fn(),
    };
    const original = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockReturnValue(mql),
    });
    try {
      const user = userEvent.setup();
      renderWithProvider("system");
      const light = getBuiltInTheme("atrium-light")!;
      const dark = getBuiltInTheme("atrium-dark")!;
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");
      expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
        light.tokens.brand.brand,
      );
      expect(screen.getByTestId("is-system")).toHaveTextContent("true");
      expect(screen.getByRole("button", { name: /^Theme: System/ })).toBeInTheDocument();

      act(() => {
        changeListener?.({ matches: false } as MediaQueryListEvent);
      });
      await waitFor(() => {
        expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");
      });
      expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
        dark.tokens.brand.brand,
      );

      await user.click(screen.getByRole("button", { name: /^Theme:/ }));
      await user.click(await screen.findByRole("menuitemradio", { name: /Atrium Light/ }));
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");
      expect(screen.getByTestId("is-system")).toHaveTextContent("false");
    } finally {
      Object.defineProperty(window, "matchMedia", {
        writable: true,
        configurable: true,
        value: original,
      });
    }
  });

  it("validates and applies custom themes that extend a built-in theme", async () => {
    const light = getBuiltInTheme("atrium-light")!;
    const dark = getBuiltInTheme("atrium-dark")!;
    const customInput = {
      schemaVersion: 1,
      id: "custom-ocean",
      name: "Ocean",
      extends: "atrium-dark",
      tokens: {
        surfaces: { "bg-window": light.tokens.surfaces["bg-window"] },
        brand: { brand: light.tokens.brand.brand },
      },
    } satisfies ThemeInput;
    const validated = validateTheme(customInput);
    expect(validated.ok).toBe(true);
    if (!validated.ok) return;
    const user = userEvent.setup();
    renderWithProvider("custom-ocean", [customInput]);
    const root = document.documentElement;
    expect(root.dataset.atriumTheme).toBe("custom-ocean");
    expect(root.style.getPropertyValue("--atrium-brand")).toBe(light.tokens.brand.brand);
    expect(root.style.getPropertyValue("--atrium-bg-window")).toBe(light.tokens.surfaces["bg-window"]);
    expect(root.style.getPropertyValue("--atrium-bg-panel")).toBe(dark.tokens.surfaces["bg-panel"]);
    expect(screen.getByTestId("theme-name")).toHaveTextContent("Ocean");

    await user.click(screen.getByRole("button", { name: /^Theme:/ }));
    expect(await screen.findByText("Custom themes")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitemradio", { name: /Atrium Brand/ }));
    expect(root.dataset.atriumTheme).toBe("atrium-brand");
    await user.click(screen.getByRole("button", { name: /^Theme:/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: /Ocean/ }));
    expect(root.dataset.atriumTheme).toBe("custom-ocean");
    expect(root.style.getPropertyValue("--atrium-brand")).toBe(light.tokens.brand.brand);
  });

  it("ignores invalid custom themes and reports them", () => {
    const onInvalid = vi.fn();
    const badInput = {
      schemaVersion: 1,
      id: "custom-broken",
      name: "Broken",
      extends: "atrium-dark",
      tokens: { surfaces: { "bg-window": "not-a-color" } },
    } as unknown as ThemeInput;
    render(
      <ThemeProvider
        defaultTheme="atrium-dark"
        customThemes={[badInput]}
        onInvalidCustomTheme={onInvalid}
      >
        <ThemeReadout />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");
    expect(onInvalid).toHaveBeenCalledTimes(1);
    expect(onInvalid.mock.calls[0]?.[0]).toBe(badInput);
  });

  it("resolveTheme falls back to Atrium Dark for unknown theme ids", () => {
    const resolved = resolveTheme("does-not-exist");
    expect(resolved.themeId).toBe("atrium-dark");
  });

  it("applyThemeToDocument writes the theme id and all variables", () => {
    const brand = getBuiltInTheme("atrium-brand")!;
    applyThemeToDocument(brand);
    const root = document.documentElement;
    expect(root.dataset.atriumTheme).toBe("atrium-brand");
    expect(root.style.getPropertyValue("--atrium-brand")).toBe(brand.tokens.brand.brand);
    expect(root.style.colorScheme).toBe("dark");
  });
});

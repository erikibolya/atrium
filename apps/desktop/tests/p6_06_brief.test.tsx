import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";
import { BUILT_IN_THEMES, getBuiltInTheme } from "@atrium/tokens";

import {
  BRIEF_CATALOGS,
  BriefI18nProvider,
  BriefModule,
  briefRouteDescriptor,
  parseBriefRouteParams,
  translateBrief,
  useBriefI18n,
  type BriefMessageKey,
} from "../src/modules/brief";
import { normalizeDeepLinkAction } from "../src/lib/auth/validation";

const PROJECT = { id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10", name: "Checkout Revamp" };

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{(\w+)\}/g)].map((match) => match[1]!).sort();
}

function I18nProbe() {
  const { t, locale } = useBriefI18n();
  return (
    <div>
      <span data-testid="probe-locale">{locale}</span>
      <span data-testid="probe-title">{t("brief.title")}</span>
    </div>
  );
}

describe("P6-06 Atrium Brief shell placeholder", () => {
  it("has complete EN/CS catalogs, route descriptor and deep-link/reference validation reuse", () => {
    const enKeys = Object.keys(BRIEF_CATALOGS.en).sort();
    const csKeys = Object.keys(BRIEF_CATALOGS.cs).sort();
    expect(csKeys).toEqual(enKeys);
    expect(enKeys.length).toBeGreaterThanOrEqual(30);
    for (const key of enKeys as Array<keyof typeof BRIEF_CATALOGS.en>) {
      expect(BRIEF_CATALOGS.en[key].trim(), `en:${key}`).not.toBe("");
      expect(BRIEF_CATALOGS.cs[key].trim(), `cs:${key}`).not.toBe("");
      expect(placeholders(BRIEF_CATALOGS.cs[key]), key).toEqual(
        placeholders(BRIEF_CATALOGS.en[key]),
      );
      expect(key).not.toMatch(/^brief\.(document|briefList|newBrief)\./);
    }
    expect(translateBrief("en", "brief.title")).toBe("Atrium Brief");
    expect(translateBrief("en", "brief.placeholder.title")).toBe(
      "Brief authoring arrives in P8-01",
    );
    expect(translateBrief("cs", "brief.placeholder.title")).toBe(
      "Tvorba zadání přijde v P8-01",
    );
    expect(translateBrief("cs", "brief.project.none")).not.toBe(
      translateBrief("en", "brief.project.none"),
    );
    expect(translateBrief("cs", "brief.status.version", { version: "0.1.0" })).toBe(
      "Verze 0.1.0",
    );
    // Unknown interpolation param stays intact rather than throwing.
    expect(translateBrief("en", "brief.status.version", {})).toBe("Version {version}");

    expect(briefRouteDescriptor.id).toBe("brief");
    expect(briefRouteDescriptor.windowLabel).toBe("brief");
    expect(briefRouteDescriptor.productName).toBe("Atrium Brief");
    expect(briefRouteDescriptor.matches("brief")).toBe(true);
    expect(briefRouteDescriptor.matches("hub")).toBe(false);
    expect(briefRouteDescriptor.matches("studio")).toBe(false);
    expect(parseBriefRouteParams(`?window=brief&project_id=${PROJECT.id}`)).toEqual({
      projectId: PROJECT.id,
    });
    expect(parseBriefRouteParams("?window=brief&project_id=abc")).toEqual({});
    expect(parseBriefRouteParams("?window=brief")).toEqual({});
    expect(BriefModule).toBeTypeOf("function");

    const valid = normalizeDeepLinkAction({
      window: "brief",
      project_id: PROJECT.id,
    });
    expect(valid).toEqual({ window: "brief", project_id: PROJECT.id });
    expect(normalizeDeepLinkAction({ window: "file:///brief" })).toBeNull();
    expect(normalizeDeepLinkAction({ window: "brief", project_id: "../secret" })).toBeNull();
    expect(normalizeDeepLinkAction({ window: "brief", token: "atr_pat_nope" })).toEqual({
      window: "brief",
    });
  });

  it("renders the authenticated placeholder with theme tokens, project context, status and no fake authoring/data", async () => {
    const user = userEvent.setup();
    const onBack = vi.fn();
    render(
      <ThemeProvider defaultTheme="atrium-dark">
        <BriefModule
          authStatus="authenticated"
          connection="online"
          project={PROJECT}
          locale="en"
          version="0.1.0"
          onBackToHub={onBack}
        />
      </ThemeProvider>,
    );
    const module = document.querySelector('[data-brief-module="brief"]') as HTMLElement;
    expect(module).toHaveClass("bg-window", "text-primary", "flex", "flex-1", "flex-col");
    expect(screen.getByRole("heading", { name: "Atrium Brief" })).toBeInTheDocument();
    expect(screen.getByText("Brief authoring arrives in P8-01")).toBeInTheDocument();
    expect(
      screen.getByText(/Structured briefs, flowchart and dependency graphs, approvals/),
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Planned for P8-01" })).toBeInTheDocument();
    expect(screen.getByText("Structured briefs with human approvals and revision history")).toBeInTheDocument();
    expect(screen.getByText("Flowchart, dependency and machine graph nodes")).toBeInTheDocument();
    expect(screen.getByText("Convert selected nodes into linked tasks and goals")).toBeInTheDocument();
    const note = screen.getByRole("note");
    expect(note).toHaveTextContent(
      "No briefs, documents or project data are loaded by this shell. It makes no API calls.",
    );
    expect(note).toHaveClass("border-info-border", "bg-info-bg", "text-info");
    expect(screen.getByText(/Checkout Revamp/)).toBeInTheDocument();
    expect(screen.getAllByText("Online").length).toBeGreaterThan(0);
    expect(screen.getByText("Version 0.1.0")).toBeInTheDocument();
    const panic = screen.getByRole("status", { name: "Brief connection status" });
    expect(panic).toHaveAttribute("data-connection-state", "online");
    expect(panic.querySelector(".bg-success")).not.toBeNull();
    expect(document.querySelector('[data-slot="brief-brand-mark"]')).toHaveClass(
      "bg-brand",
      "text-on-brand",
    );
    expect(document.querySelector('[data-slot="panel"]')).toHaveClass("bg-panel");

    // Placeholder explicitly exposes no fake authoring controls/documents or data.
    expect(screen.queryByRole("button", { name: /New brief/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Create brief/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByText(/Sample brief/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/Checkout redesign/i)).not.toBeInTheDocument();

    // Keyboard accessibility: the only action is reachable with Tab and activates with Enter.
    const back = screen.getByRole("button", { name: "Back to Hub" });
    expect(back).toHaveClass("focus-visible:ring-focus-ring");
    await user.tab();
    expect(back).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("main", { name: "Atrium Brief workspace" })).toBeInTheDocument();
  });

  it("gates unauthenticated, offline and loading states without leaking project or brief data", () => {
    const { rerender } = render(
      <BriefModule
        authStatus="signed_out"
        connection="offline"
        project={PROJECT}
        locale="en"
      />,
    );
    expect(screen.getByText("Sign in to use Atrium Brief")).toBeInTheDocument();
    expect(screen.queryByText("Brief authoring arrives in P8-01")).not.toBeInTheDocument();
    expect(screen.queryByText("Checkout Revamp")).not.toBeInTheDocument();
    expect(document.querySelector('[data-brief-state="signed_out"]')).not.toBeNull();
    expect(screen.getAllByText("Offline").length).toBeGreaterThan(0);

    rerender(
      <BriefModule
        authStatus="offline"
        connection="offline"
        project={PROJECT}
        locale="en"
      />,
    );
    expect(screen.getByText("Atrium Brief is offline")).toBeInTheDocument();
    expect(screen.queryByText("Checkout Revamp")).not.toBeInTheDocument();
    expect(document.querySelector('[data-brief-state="offline"]')).not.toBeNull();

    rerender(<BriefModule authStatus="loading" locale="en" />);
    expect(document.querySelector('[data-brief-state="loading"]')).not.toBeNull();
    expect(screen.queryByText("Brief authoring arrives in P8-01")).not.toBeInTheDocument();
  });

  it("applies every built-in theme token set to the Brief shell", async () => {
    for (const theme of BUILT_IN_THEMES) {
      const { unmount } = render(
        <ThemeProvider preference={theme.id}>
          <BriefModule authStatus="authenticated" connection="online" project={PROJECT} />
        </ThemeProvider>,
      );
      await waitFor(() => {
        expect(document.documentElement.dataset.atriumTheme).toBe(theme.id);
      });
      const builtIn = getBuiltInTheme(theme.id)!;
      expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
        builtIn.tokens.brand.brand,
      );
      expect(document.documentElement.style.getPropertyValue("--atrium-bg-window")).toBe(
        builtIn.tokens.surfaces["bg-window"],
      );
      expect(document.querySelector('[data-brief-module="brief"]')).toHaveClass("bg-window");
      unmount();
    }
  });

  it("renders Czech labels and exposes the Brief i18n provider contract", () => {
    render(
      <BriefI18nProvider locale="cs">
        <I18nProbe />
        <BriefModule
          authStatus="authenticated"
          connection="reconnecting"
          project={PROJECT}
          locale="cs"
          version="0.1.0"
        />
      </BriefI18nProvider>,
    );
    expect(screen.getByTestId("probe-locale")).toHaveTextContent("cs");
    expect(screen.getByTestId("probe-title")).toHaveTextContent("Atrium Brief");
    expect(screen.getByText("Tvorba zadání přijde v P8-01")).toBeInTheDocument();
    expect(screen.getByText("Plánováno pro P8-01")).toBeInTheDocument();
    expect(screen.getAllByText("Připojování…").length).toBeGreaterThan(0);
    expect(screen.getByText("Verze 0.1.0")).toBeInTheDocument();
    expect(screen.getByText(/Checkout Revamp/)).toBeInTheDocument();
    expect(document.documentElement.lang).toBe("cs");
    // All keys rendered through the catalog are non-empty Czech strings.
    const keys = Object.keys(BRIEF_CATALOGS.cs) as BriefMessageKey[];
    expect(keys.every((key) => BRIEF_CATALOGS.cs[key].trim().length > 0)).toBe(true);
  });
});

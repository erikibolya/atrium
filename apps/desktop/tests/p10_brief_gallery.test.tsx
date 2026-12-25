import * as React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { BriefEnvironmentPrototypeGallery } from "../src/modules/brief/BriefEnvironmentPrototypeGallery";
import { createBriefI18n } from "../src/modules/brief/catalog";
import type { BriefScreenSpec, BriefWorkspaceView } from "../src/modules/brief/types";

const { t } = createBriefI18n("en");

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const originalCreateObjectUrl = Object.getOwnPropertyDescriptor(URL, "createObjectURL");
const originalRevokeObjectUrl = Object.getOwnPropertyDescriptor(URL, "revokeObjectURL");
const originalExecCommand = Object.getOwnPropertyDescriptor(document, "execCommand");
const originalAnchorClick = Object.getOwnPropertyDescriptor(
  HTMLAnchorElement.prototype,
  "click",
);

function restoreProperty(
  target: object,
  key: string,
  descriptor: PropertyDescriptor | undefined,
) {
  if (descriptor) {
    Object.defineProperty(target, key, descriptor);
  } else {
    Reflect.deleteProperty(target, key);
  }
}

afterEach(() => {
  restoreProperty(navigator, "clipboard", originalClipboard);
  restoreProperty(URL, "createObjectURL", originalCreateObjectUrl);
  restoreProperty(URL, "revokeObjectURL", originalRevokeObjectUrl);
  restoreProperty(document, "execCommand", originalExecCommand);
  restoreProperty(HTMLAnchorElement.prototype, "click", originalAnchorClick);
});

function renderGallery(
  workspace: BriefWorkspaceView,
  translate: typeof t = t,
) {
  const onChange = vi.fn();
  const view = render(
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefEnvironmentPrototypeGallery workspace={workspace} t={translate} onChange={onChange} />
    </ThemeProvider>,
  );
  return { ...view, onChange };
}

function decodeFrameHtml(iframe: HTMLIFrameElement): string {
  const src = iframe.getAttribute("src") ?? "";
  const payload = src.split("?p=")[1] ?? "";
  return Buffer.from(payload, "base64url").toString("utf8");
}

function expectSandboxedFrame(iframe: HTMLIFrameElement | null) {
  expect(iframe).not.toBeNull();
  const frame = iframe!;
  expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
  expect(frame.getAttribute("sandbox")).not.toContain("allow-same-origin");
  expect(frame.getAttribute("srcdoc")).toBeNull();
  expect(frame.getAttribute("src") ?? "").toMatch(
    /^(atriumproto:\/\/localhost|http:\/\/atriumproto\.localhost)\/preview\?p=/,
  );
}

function makeScreen(
  overrides: Partial<BriefScreenSpec> & Pick<BriefScreenSpec, "id" | "title">,
): BriefScreenSpec {
  return {
    app_key: "public",
    route: `/${overrides.id}`,
    layout: "generic",
    sections: [
      {
        id: `${overrides.id}-main`,
        kind: "text",
        title: `${overrides.title} section`,
        text: `${overrides.title} body text`,
      },
    ],
    ...overrides,
  };
}

function makeWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 2,
    mode: "mock",
    overview: {
      apps: [
        { key: "public", name: "ActiJobs Public" },
        { key: "admin", name: "ActiJobs Admin" },
      ],
    },
    screens: [
      makeScreen({
        id: "screen-home",
        app_key: "public",
        route: "/",
        title: "Home",
        layout: "public_home",
        book_slug: "public-web",
        page_slug: "home",
        summary: "Search jobs across the marketplace.",
        actions: ["Search jobs", "Sign in"],
        states: ["loading", "empty"],
        notes: "Homepage mockup generated from the workbook.",
        source_refs: [
          {
            kind: "bookstack",
            label: "Homepage design",
            url: "https://bookstack.example/home",
          },
          { kind: "legacy", label: "Unsafe legacy link", url: "javascript:alert(1)" },
        ],
        image_refs: ["https://bookstack.example/screens/home.png"],
        sections: [
          {
            id: "hero-1",
            kind: "hero",
            title: "Find a local job",
            text: "Hero copy",
            items: ["Jobs", "Companies"],
            actions: ["Search jobs"],
          },
          {
            id: "home-cards",
            kind: "cards",
            title: "Featured",
            items: ["Warehouse: Pardubice", "Cashier: Praha"],
          },
        ],
      }),
      makeScreen({
        id: "screen-detail",
        app_key: "public",
        route: "/jobs/42",
        title: "Job detail",
        layout: "detail",
        book_slug: "public-jobs",
        page_slug: "job-detail",
        summary: "Inspect a job and apply.",
        actions: ["Apply now", "Save job"],
        states: ["open", "closed"],
        notes: "Detail layout with apply CTA.",
        source_refs: [
          {
            kind: "doc",
            label: "Job detail doc",
            url: "https://example.com/job-detail",
          },
          { kind: "file", label: "Local note", path: "docs/jobs.md" },
        ],
        image_refs: [
          "https://bookstack.example/screens/detail.png",
          "https://bookstack.example/screens/detail-2.png",
        ],
        sections: [
          {
            id: "detail-kv",
            kind: "detail",
            title: "Job facts",
            items: ["Position: Senior developer", "Salary: 90k"],
          },
        ],
      }),
      makeScreen({
        id: "screen-admin",
        app_key: "admin",
        route: "/admin/tikety",
        title: "Admin tickets",
        layout: "admin_shell",
        book_slug: "admin-book",
        page_slug: "tickets",
        summary: "Back-office ticket queue.",
        actions: ["Assign ticket"],
        states: ["bucketed"],
        notes: "Admin sidebar highlights Tikety.",
        source_refs: [
          {
            kind: "bookstack",
            label: "Admin tickets page",
            url: "https://bookstack.example/admin-tickets",
          },
        ],
        sections: [
          {
            id: "tickets-table",
            kind: "list",
            title: "Tickets",
            items: ["T-100: Open", "T-101: Waiting"],
          },
        ],
      }),
    ],
    spec_nodes: [
      {
        id: "node-home-screen",
        app_key: "public",
        kind: "screen",
        title: "Home screen node",
        screen_id: "screen-home",
        route: "/",
      },
      {
        id: "node-home-search",
        app_key: "public",
        kind: "action",
        title: "Search jobs action",
        screen_id: "screen-home",
        route: "/",
      },
      {
        id: "node-detail",
        app_key: "public",
        kind: "action",
        title: "Apply to job",
        screen_id: "screen-detail",
        route: "/jobs/42",
      },
      {
        id: "node-admin",
        app_key: "admin",
        kind: "screen",
        title: "Tickets queue",
        screen_id: "screen-admin",
        route: "/admin/tikety",
      },
    ],
  };
}

describe("P10 Brief v2 prototype gallery", () => {
  it("lists screens, filters by search/app and updates the sandboxed preview", async () => {
    const user = userEvent.setup();
    renderGallery(makeWorkspace());

    expect(document.querySelector('[data-brief-gallery-count="true"]')).toHaveTextContent(
      "3 screens",
    );
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(3);

    const homeRow = document.querySelector(
      '[data-brief-gallery-screen="screen-home"]',
    ) as HTMLElement;
    expect(homeRow).toHaveAttribute("data-screen-selected", "true");
    expect(homeRow).toHaveTextContent("Home");
    expect(homeRow).toHaveTextContent("public");
    expect(homeRow).toHaveTextContent("/");
    expect(homeRow).toHaveTextContent("public_home");
    expect(homeRow.querySelector('[data-brief-gallery-row-nodes="2"]')).not.toBeNull();

    const inline = () =>
      document.querySelector(
        '[data-brief-gallery-frame="inline"]',
      ) as HTMLIFrameElement | null;

    expectSandboxedFrame(inline());
    const homeHtml = decodeFrameHtml(inline()!);
    expect(homeHtml).toContain("Find a local job");
    expect(homeHtml).toContain('data-atrium-el="hero-1"');
    expect(homeHtml).toContain("Content-Security-Policy");
    const initialSrc = inline()!.getAttribute("src");

    // Selecting another screen updates the sandboxed preview payload.
    await user.click(
      document.querySelector('[data-brief-gallery-screen="screen-detail"]') as HTMLElement,
    );
    expect(
      document.querySelector('[data-brief-gallery-screen="screen-detail"]'),
    ).toHaveAttribute("data-screen-selected", "true");
    expect(document.querySelector('[data-brief-gallery-screen="screen-home"]')).toHaveAttribute(
      "data-screen-selected",
      "false",
    );
    expect(inline()!.getAttribute("src")).not.toBe(initialSrc);
    expectSandboxedFrame(inline());
    const detailHtml = decodeFrameHtml(inline()!);
    expect(detailHtml).toContain("Job detail");
    expect(detailHtml).toContain("Job facts");
    expect(detailHtml).toContain("Senior developer");
    expect(inline()).toHaveAttribute("data-brief-gallery-frame-screen", "screen-detail");
    expect(screen.getByText("Apply to job")).toBeInTheDocument();

    // Search matches title, route, book/page slug, summary and source labels.
    const search = screen.getByLabelText("Search screens, routes, sources…");
    await user.clear(search);
    await user.type(search, "Admin tickets");
    expect(document.querySelector('[data-brief-gallery-filtered-count="true"]')).toHaveTextContent(
      "1",
    );
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-admin"]')).not.toBeNull();
    expect(document.querySelector('[data-brief-gallery-screen="screen-detail"]')).toBeNull();
    await user.click(
      document.querySelector('[data-brief-gallery-screen="screen-admin"]') as HTMLElement,
    );
    expect(decodeFrameHtml(inline()!)).toContain("Admin tickets");
    expect(inline()).toHaveAttribute("data-brief-gallery-frame-screen", "screen-admin");

    await user.clear(search);
    await user.type(search, "Homepage design");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-home"]')).not.toBeNull();

    await user.clear(search);
    await user.type(search, "public-jobs");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-detail"]')).not.toBeNull();

    await user.clear(search);
    await user.type(search, "/admin/tikety");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-admin"]')).not.toBeNull();

    await user.clear(search);
    await user.type(search, "Back-office ticket queue");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-admin"]')).not.toBeNull();

    await user.clear(search);
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(3);

    // App filter narrows the list and updates selection when needed.
    const appFilter = screen.getByLabelText("All apps");
    await user.selectOptions(appFilter, "public");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(2);
    expect(document.querySelector('[data-brief-gallery-screen="screen-admin"]')).toBeNull();
    expect(document.querySelector('[data-brief-gallery-screen="screen-home"]')).not.toBeNull();
    expect(document.querySelector('[data-brief-gallery-screen="screen-detail"]')).not.toBeNull();
    await user.selectOptions(appFilter, "admin");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    expect(document.querySelector('[data-brief-gallery-screen="screen-admin"]')).not.toBeNull();
    await user.selectOptions(appFilter, "");
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(3);

    // No matches stays graceful.
    await user.type(search, "zzzz-no-match");
    expect(document.querySelector('[data-brief-gallery-no-results="true"]')).not.toBeNull();
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(0);
  });

  it("shows screen metadata, safe source links, image references and linked nodes", async () => {
    const user = userEvent.setup();
    renderGallery(makeWorkspace());

    const meta = document.querySelector('[data-brief-gallery-meta="true"]') as HTMLElement;
    expect(meta).toHaveTextContent("Summary");
    expect(meta).toHaveTextContent("Search jobs across the marketplace.");
    expect(within(meta).getByText("public_home")).toBeInTheDocument();
    expect(meta).toHaveTextContent("loading");
    expect(meta).toHaveTextContent("empty");
    expect(meta).toHaveTextContent("Search jobs");
    expect(meta).toHaveTextContent("Sign in");
    expect(meta).toHaveTextContent("Homepage mockup generated from the workbook.");

    const linked = document.querySelector('[data-brief-gallery-linked-nodes="true"]') as HTMLElement;
    expect(linked.querySelectorAll("[data-brief-gallery-linked-node]")).toHaveLength(2);
    expect(within(linked).getByText("Home screen node")).toBeInTheDocument();
    expect(within(linked).getByText("Search jobs action")).toBeInTheDocument();
    expect(within(linked).queryByText("Apply to job")).toBeNull();

    const homeLink = within(meta).getByRole("link", { name: "Homepage design" });
    expect(homeLink).toHaveAttribute("href", "https://bookstack.example/home");
    expect(within(meta).getByText("Unsafe legacy link")).toBeInTheDocument();
    expect(within(meta).getByText("javascript:alert(1)")).toBeInTheDocument();
    expect(meta.querySelector('a[href^="javascript"]')).toBeNull();

    expect(meta).toHaveTextContent("1 BookStack screenshot references");
    expect(meta.querySelector('[data-brief-gallery-image-ref="0"]')).toHaveTextContent(
      "https://bookstack.example/screens/home.png",
    );
    expect(meta.querySelectorAll("img")).toHaveLength(0);

    await user.click(
      document.querySelector('[data-brief-gallery-screen="screen-detail"]') as HTMLElement,
    );
    const detailMeta = document.querySelector('[data-brief-gallery-meta="true"]') as HTMLElement;
    expect(within(detailMeta).getByRole("link", { name: "Job detail doc" })).toHaveAttribute(
      "href",
      "https://example.com/job-detail",
    );
    expect(within(detailMeta).getByText("Local note")).toBeInTheDocument();
    expect(within(detailMeta).getByText("docs/jobs.md")).toBeInTheDocument();
    expect(detailMeta).toHaveTextContent("2 BookStack screenshot references");
    expect(detailMeta).toHaveTextContent("Detail layout with apply CTA.");
    expect(detailMeta).toHaveTextContent("Apply to job");
    expect(detailMeta).not.toHaveTextContent("Home screen node");
  });

  it("toggles generated HTML code, copies it and downloads a Blob", async () => {
    const user = userEvent.setup();
    renderGallery(makeWorkspace());

    expect(document.querySelector('[data-brief-gallery-code="true"]')).toBeNull();
    const toggle = document.querySelector(
      '[data-brief-gallery-code-toggle="true"]',
    ) as HTMLElement;
    expect(toggle).toHaveTextContent("View HTML");
    expect(toggle).toHaveAttribute("aria-expanded", "false");

    await user.click(toggle);
    const code = document.querySelector('[data-brief-gallery-code="true"]') as HTMLElement;
    expect(code).not.toBeNull();
    expect(toggle).toHaveTextContent("Hide HTML");
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(code.textContent).toContain("<!doctype html>");
    expect(code.textContent).toContain("Find a local job");
    expect(code.textContent).toContain('data-atrium-el="hero-1"');
    expect(code.textContent).toContain("Content-Security-Policy");

    await user.click(toggle);
    expect(document.querySelector('[data-brief-gallery-code="true"]')).toBeNull();
    expect(toggle).toHaveTextContent("View HTML");

    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    await user.click(screen.getByRole("button", { name: "Copy HTML" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    const copiedHtml = writeText.mock.calls[0]![0] as string;
    expect(copiedHtml).toContain("Find a local job");
    expect(copiedHtml).toContain("Content-Security-Policy");
    expect(await screen.findByText("HTML copied to clipboard.")).toBeInTheDocument();
    expect(document.querySelector('[data-brief-gallery-copy-status="copied"]')).not.toBeNull();

    const blobs: Blob[] = [];
    const createObjectURL = vi.fn((blob: Blob) => {
      blobs.push(blob);
      return "blob:gallery-preview";
    });
    const revokeObjectURL = vi.fn();
    Object.defineProperty(URL, "createObjectURL", {
      configurable: true,
      writable: true,
      value: createObjectURL,
    });
    Object.defineProperty(URL, "revokeObjectURL", {
      configurable: true,
      writable: true,
      value: revokeObjectURL,
    });
    let clickedDownload = "";
    let clickedHref = "";
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(function (this: HTMLAnchorElement) {
        clickedDownload = this.download;
        clickedHref = this.getAttribute("href") ?? "";
      });

    await user.click(screen.getByRole("button", { name: "Download HTML" }));
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(clickedDownload).toBe("screen-home.html");
    expect(clickedHref).toBe("blob:gallery-preview");
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:gallery-preview");
    expect(blobs).toHaveLength(1);
    expect(await blobs[0]!.text()).toContain("Find a local job");
    expect(document.querySelectorAll("a[download]")).toHaveLength(0);
  });

  it("falls back to execCommand copy and reports a failed copy status", async () => {
    const user = userEvent.setup();
    renderGallery(makeWorkspace());

    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: undefined,
    });
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", {
      configurable: true,
      writable: true,
      value: execCommand,
    });

    await user.click(screen.getByRole("button", { name: "Copy HTML" }));
    await waitFor(() => expect(execCommand).toHaveBeenCalledWith("copy"));
    expect(await screen.findByText("HTML copied to clipboard.")).toBeInTheDocument();

    execCommand.mockReturnValue(false);
    await user.click(screen.getByRole("button", { name: "Copy HTML" }));
    expect(await screen.findByText("Copy failed.")).toBeInTheDocument();
    expect(document.querySelector('[data-brief-gallery-copy-status="failed"]')).not.toBeNull();
  });

  it("toggles desktop/mobile width, reloads the frame and opens the fullscreen dialog", async () => {
    const user = userEvent.setup();
    renderGallery(makeWorkspace());

    const viewportWrap = () =>
      document.querySelector("[data-brief-gallery-viewport]") as HTMLElement;
    expect(viewportWrap()).toHaveAttribute("data-brief-gallery-viewport", "desktop");
    expect(viewportWrap()).toHaveClass("w-full");

    await user.click(screen.getByRole("button", { name: "Mobile" }));
    expect(viewportWrap()).toHaveAttribute("data-brief-gallery-viewport", "mobile");
    expect(viewportWrap()).toHaveClass("w-[375px]");
    expect(screen.getByRole("button", { name: "Mobile" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );

    await user.click(screen.getByRole("button", { name: "Desktop" }));
    expect(viewportWrap()).toHaveAttribute("data-brief-gallery-viewport", "desktop");
    expect(viewportWrap()).toHaveClass("w-full");

    const beforeReload = document.querySelector('[data-brief-gallery-frame="inline"]');
    const beforeSrc = beforeReload?.getAttribute("src");
    await user.click(screen.getByRole("button", { name: "Reload" }));
    const afterReload = document.querySelector('[data-brief-gallery-frame="inline"]');
    expect(afterReload).not.toBeNull();
    expect(afterReload).not.toBe(beforeReload);
    expect(afterReload?.getAttribute("src")).toBe(beforeSrc);

    expect(screen.queryByRole("dialog")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Fullscreen" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("data-brief-gallery-fullscreen", "true");
    const fullFrame = dialog.querySelector(
      '[data-brief-gallery-frame="fullscreen"]',
    ) as HTMLIFrameElement | null;
    expectSandboxedFrame(fullFrame);
    expect(decodeFrameHtml(fullFrame!)).toContain("Find a local job");
    expect(dialog.querySelector("[data-brief-gallery-fullscreen-viewport]")).toHaveClass(
      "h-[70vh]",
    );
    expect(within(dialog).getByRole("button", { name: "Close" })).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("renders a graceful empty state when the workspace has no screens", () => {
    const first = renderGallery({ schema_version: 2 });
    expect(document.querySelector('[data-brief-gallery-empty="true"]')).toHaveTextContent(
      "No screen mockups yet.",
    );
    expect(document.querySelector('[data-brief-gallery-list="true"]')).toBeNull();
    expect(document.querySelector("iframe")).toBeNull();
    first.unmount();

    renderGallery({ schema_version: 2, screens: [] });
    expect(document.querySelector('[data-brief-gallery-empty="true"]')).toHaveTextContent(
      "No screen mockups yet.",
    );
    expect(document.querySelector("iframe")).toBeNull();
  });

  it("virtualizes a 350-screen list, bounds the DOM and finds deep screens", async () => {
    const screens: BriefScreenSpec[] = Array.from({ length: 350 }, (_, index) =>
      makeScreen({
        id: `screen-${index}`,
        app_key: index % 2 === 0 ? "public" : "admin",
        route: `/app/screen/${index}`,
        title: `Screen ${index}`,
        layout: index % 3 === 0 ? "detail" : "generic",
        book_slug: `book-${index % 10}`,
        page_slug: `page-${index}`,
        summary: `Synthetic screen number ${index}`,
        sections: [
          {
            id: `sec-${index}`,
            kind: "text",
            title: `Section ${index}`,
            text: `Body ${index}`,
          },
        ],
        source_refs: [
          {
            kind: "bookstack",
            label: `Workbook source ${index}`,
            url: `https://example.com/source/${index}`,
          },
        ],
      }),
    );
    renderGallery({ schema_version: 2, screens });

    const initialRows = document.querySelectorAll("[data-brief-gallery-screen]");
    expect(initialRows.length).toBeGreaterThan(0);
    expect(initialRows.length).toBeLessThan(60);
    expect(document.querySelector('[data-brief-gallery-screen="screen-349"]')).toBeNull();
    expect(document.querySelector('[data-brief-gallery-screen="screen-0"]')).toHaveAttribute(
      "data-screen-selected",
      "true",
    );
    expect(document.querySelector('[data-brief-gallery-count="true"]')).toHaveTextContent(
      "350 screens",
    );

    const search = screen.getByLabelText("Search screens, routes, sources…");
    fireEvent.change(search, { target: { value: "Screen 320" } });
    expect(document.querySelector('[data-brief-gallery-filtered-count="true"]')).toHaveTextContent(
      "1",
    );
    const deepRow = document.querySelector(
      '[data-brief-gallery-screen="screen-320"]',
    ) as HTMLElement | null;
    expect(deepRow).not.toBeNull();
    expect(document.querySelectorAll("[data-brief-gallery-screen]")).toHaveLength(1);
    fireEvent.click(deepRow!);

    const frame = document.querySelector(
      '[data-brief-gallery-frame="inline"]',
    ) as HTMLIFrameElement;
    expectSandboxedFrame(frame);
    const html = decodeFrameHtml(frame);
    expect(html).toContain("Screen 320");
    expect(html).toContain('data-atrium-el="sec-320"');
    expect(frame).toHaveAttribute("data-brief-gallery-frame-screen", "screen-320");
    expect(document.querySelector('[data-brief-gallery-title="true"]')).toHaveTextContent(
      "Screen 320",
    );

    fireEvent.change(search, { target: { value: "Workbook source 333" } });
    expect(document.querySelector('[data-brief-gallery-screen="screen-333"]')).not.toBeNull();
  });

  it("renders Czech v2 gallery labels, linked counts and empty-filter state", () => {
    const { t: csT } = createBriefI18n("cs");
    renderGallery(makeWorkspace(), csT);

    expect(screen.getByText("Shrnutí")).toBeInTheDocument();
    expect(screen.getByText("Rozvržení")).toBeInTheDocument();
    expect(screen.getByText("Stavy")).toBeInTheDocument();
    expect(screen.getByText("Akce")).toBeInTheDocument();
    expect(
      document.querySelector("[data-brief-gallery-row-nodes]")?.textContent ?? "",
    ).toMatch(/navázaných/);
    expect(screen.queryByText("Summary")).toBeNull();
    expect(screen.queryByText("Layout")).toBeNull();

    const search = screen.getByLabelText(csT("brief.env.prototype.searchPlaceholder"));
    fireEvent.change(search, { target: { value: "neexistujici-obrazovka-xyz" } });
    expect(document.querySelector('[data-brief-gallery-no-results="true"]')).toHaveTextContent(
      "Žádná obrazovka neodpovídá.",
    );
  });
});

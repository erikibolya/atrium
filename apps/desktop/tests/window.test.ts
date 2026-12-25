import { describe, expect, it } from "vitest";
import {
  WINDOW_LABELS,
  WINDOW_META,
  isWindowLabel,
  resolveWindowLabel,
  windowInitialSearch,
} from "../src/app/window";
import { moduleForLabel, moduleForWindowLabel, MODULES } from "../src/app/modules";

describe("resolveWindowLabel", () => {
  it("defaults to the hub window", () => {
    expect(resolveWindowLabel("")).toBe("hub");
    expect(resolveWindowLabel("?", "")).toBe("hub");
  });

  it("resolves query string window labels", () => {
    expect(resolveWindowLabel("?window=hub")).toBe("hub");
    expect(resolveWindowLabel("?window=studio")).toBe("studio");
    expect(resolveWindowLabel("?window=capture")).toBe("capture");
    expect(resolveWindowLabel("?window=brief")).toBe("brief");
    expect(resolveWindowLabel("?foo=1&window=studio")).toBe("studio");
  });

  it("accepts the design alias for the studio window label", () => {
    expect(resolveWindowLabel("?window=design")).toBe("studio");
    expect(resolveWindowLabel("?window=STUDIO")).toBe("studio");
  });

  it("resolves hash formats", () => {
    expect(resolveWindowLabel("", "#brief")).toBe("brief");
    expect(resolveWindowLabel("", "#window=capture")).toBe("capture");
    expect(resolveWindowLabel("", "#/studio")).toBe("studio");
  });

  it("falls back to hub for unknown or hostile values", () => {
    expect(resolveWindowLabel("?window=unknown")).toBe("hub");
    expect(resolveWindowLabel("?window=../../etc")).toBe("hub");
    expect(resolveWindowLabel("", "#javascript:alert(1)")).toBe("hub");
  });

  it("exposes window metadata with user-facing product names", () => {
    expect(WINDOW_LABELS).toEqual(["hub", "studio", "capture", "brief"]);
    expect(WINDOW_META.studio.productName).toBe("Atrium Design");
    expect(WINDOW_META.capture.productName).toBe("Atrium Capture");
    expect(WINDOW_META.brief.productName).toBe("Atrium Brief");
    expect(WINDOW_META.hub.title).toBe("Atrium");
    expect(isWindowLabel("studio")).toBe(true);
    expect(isWindowLabel("ops")).toBe(false);
    expect(windowInitialSearch("hub")).toBe("");
    expect(windowInitialSearch("studio")).toBe("?window=studio");
  });

  it("maps window labels and module ids to module definitions", () => {
    expect(MODULES.map((module) => module.label)).toEqual([
      "Hub",
      "Design",
      "Capture",
      "Brief",
      "Ops",
    ]);
    expect(moduleForWindowLabel("studio").id).toBe("design");
    expect(moduleForWindowLabel("hub").id).toBe("hub");
    expect(moduleForLabel("ops").productName).toBe("Atrium Ops");
    expect(moduleForLabel("missing").id).toBe("hub");
  });
});

import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

if (typeof window !== "undefined") {
  if (!("ResizeObserver" in window)) {
    class ResizeObserverStub {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    Object.defineProperty(window, "ResizeObserver", {
      writable: true,
      configurable: true,
      value: ResizeObserverStub,
    });
  }
  if (typeof Element.prototype.scrollIntoView !== "function") {
    Element.prototype.scrollIntoView = vi.fn();
  }
  if (!("DOMMatrixReadOnly" in window)) {
    class DOMMatrixReadOnlyStub {
      m22 = 1;
      constructor(_transform?: string) {}
    }
    Object.defineProperty(window, "DOMMatrixReadOnly", {
      writable: true,
      configurable: true,
      value: DOMMatrixReadOnlyStub,
    });
    Object.defineProperty(globalThis, "DOMMatrixReadOnly", {
      writable: true,
      configurable: true,
      value: DOMMatrixReadOnlyStub,
    });
  }
  const svgProto =
    typeof SVGElement !== "undefined"
      ? (SVGElement.prototype as unknown as {
          getBBox?: () => { x: number; y: number; width: number; height: number };
        })
      : null;
  if (svgProto && typeof svgProto.getBBox !== "function") {
    svgProto.getBBox = () => ({ x: 0, y: 0, width: 120, height: 48 });
  }
  if (!HTMLElement.prototype.hasPointerCapture) {
    HTMLElement.prototype.hasPointerCapture = vi.fn(() => false);
  }
  if (!HTMLElement.prototype.setPointerCapture) {
    HTMLElement.prototype.setPointerCapture = vi.fn();
  }
  if (!HTMLElement.prototype.releasePointerCapture) {
    HTMLElement.prototype.releasePointerCapture = vi.fn();
  }
  if (typeof window.matchMedia !== "function") {
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: false,
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    });
  }
}

afterEach(() => {
  cleanup();
  if (typeof document !== "undefined") {
    document.documentElement.removeAttribute("data-atrium-theme");
    document.documentElement.removeAttribute("style");
    document.title = "Atrium";
    document.body.innerHTML = "";
  }
});

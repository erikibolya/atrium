import { test } from "node:test";
import { strict as assert } from "node:assert";
import {
  BUILT_IN_THEMES,
  CORE_CONTRAST_CHECKS,
  atriumDarkTheme,
  atriumHighContrastTheme,
  checkThemeContrast,
  contrastRatio,
  contrastRatioForTokens,
  describeContrastFailures,
  formatContrastRatio,
  formatContrastReport,
  parseColor,
  relativeLuminance,
  wcagMinimum,
  type Theme,
} from "../index.js";

function approximate(actual: number, expected: number, tolerance = 1e-6): void {
  assert.ok(
    Math.abs(actual - expected) <= tolerance,
    `expected ${expected} +/- ${tolerance}, got ${actual}`,
  );
}

test("parseColor parses hex, rgb/rgba and hsl/hsla safely", () => {
  const white = parseColor("#fff");
  assert.equal(white.ok, true);
  if (white.ok) {
    assert.deepEqual(white.color, { r: 255, g: 255, b: 255, a: 1 });
    assert.equal(white.format, "hex");
  }

  const hex4 = parseColor("#0f08");
  assert.equal(hex4.ok, true);
  if (hex4.ok) {
    assert.equal(hex4.color.r, 0);
    assert.equal(hex4.color.g, 255);
    assert.equal(hex4.color.b, 0);
    approximate(hex4.color.a, 0x88 / 255, 1e-9);
  }

  const teal = parseColor("#0F766E");
  assert.equal(teal.ok, true);
  if (teal.ok) assert.deepEqual(teal.color, { r: 15, g: 118, b: 110, a: 1 });

  const hex8 = parseColor("#11223380");
  assert.equal(hex8.ok, true);
  if (hex8.ok) {
    assert.equal(hex8.color.r, 0x11);
    assert.equal(hex8.color.g, 0x22);
    assert.equal(hex8.color.b, 0x33);
    approximate(hex8.color.a, 0x80 / 255, 1e-9);
  }

  const rgb = parseColor("rgb(20, 40, 60)");
  assert.equal(rgb.ok, true);
  if (rgb.ok) assert.deepEqual(rgb.color, { r: 20, g: 40, b: 60, a: 1 });

  const rgba = parseColor("rgba(20, 40, 60, 0.5)");
  assert.equal(rgba.ok, true);
  if (rgba.ok) assert.deepEqual(rgba.color, { r: 20, g: 40, b: 60, a: 0.5 });

  const rgbPercent = parseColor("rgb(100%, 0%, 50%)");
  assert.equal(rgbPercent.ok, true);
  if (rgbPercent.ok) {
    assert.equal(rgbPercent.color.r, 255);
    assert.equal(rgbPercent.color.g, 0);
    approximate(rgbPercent.color.b, 127.5, 1e-9);
  }

  const hsl = parseColor("hsl(210, 50%, 40%)");
  assert.equal(hsl.ok, true);
  if (hsl.ok) {
    assert.equal(hsl.format, "hsl");
    approximate(hsl.color.r, 51, 1e-6);
    approximate(hsl.color.g, 102, 1e-6);
    approximate(hsl.color.b, 153, 1e-6);
    assert.equal(hsl.color.a, 1);
  }

  const hsla = parseColor("hsla(0, 100%, 50%, 0.25)");
  assert.equal(hsla.ok, true);
  if (hsla.ok) {
    approximate(hsla.color.r, 255, 1e-6);
    assert.equal(hsla.color.g, 0);
    assert.equal(hsla.color.b, 0);
    assert.equal(hsla.color.a, 0.25);
  }
});

test("parseColor rejects malformed, out-of-range and unsafe inputs", () => {
  const invalidInputs: unknown[] = [
    "",
    "   ",
    "red",
    "#12",
    "#12345",
    "#gggggg",
    "rgb(300, 0, 0)",
    "rgb(-1, 0, 0)",
    "rgb(0, 0, 0, 0.5, 1)",
    "rgba(0, 0, 0, 2)",
    "rgba(0, 0, 0, -0.1)",
    "hsl(200, 120%, 50%)",
    "hsl(200, 50%, 101%)",
    "hsl(200, 50%, 50%, 0.5, 1)",
    "var(--atrium-brand)",
    "url(#fff)",
    "#fff; color: red",
    "#fff; } body {",
    "color-mix(in srgb, red, blue)",
    null,
    42,
  ];
  for (const input of invalidInputs) {
    const result = parseColor(input);
    assert.equal(result.ok, false, `expected invalid: ${JSON.stringify(input)}`);
  }
});

test("WCAG relative luminance and contrast ratio match known reference values", () => {
  assert.equal(relativeLuminance("#000000"), 0);
  assert.equal(relativeLuminance("#ffffff"), 1);
  approximate(contrastRatio("#ffffff", "#000000"), 21, 1e-9);
  approximate(contrastRatio("#000000", "#ffffff"), 21, 1e-9);
  assert.equal(contrastRatio("#123456", "#123456"), 1);
  // Symmetry.
  approximate(contrastRatio("#0f766e", "#ffffff"), contrastRatio("#ffffff", "#0f766e"), 1e-12);
  // Classic boundary checks against white.
  approximate(contrastRatio("#767676", "#ffffff"), 4.5422, 1e-3);
  approximate(contrastRatio("#777777", "#ffffff"), 4.478, 1e-3);
  assert.ok(contrastRatio("#767676", "#ffffff") >= 4.5);
  assert.ok(contrastRatio("#777777", "#ffffff") < 4.5);
  approximate(contrastRatio("#0000ff", "#ffffff"), 8.592, 1e-3);

  // Parsed color objects are accepted as well as strings.
  approximate(contrastRatio({ r: 255, g: 255, b: 255, a: 1 }, "#000"), 21, 1e-9);
});

test("contrast ratio composites translucent colors over opaque backdrops", () => {
  approximate(contrastRatio("rgba(0, 0, 0, 0)", "#ffffff"), 1, 1e-9);
  approximate(
    contrastRatio("rgba(0, 0, 0, 0.5)", "#ffffff"),
    contrastRatio("rgb(127.5, 127.5, 127.5)", "#ffffff"),
    1e-9,
  );
  approximate(
    contrastRatio("#000000", "rgba(0, 0, 0, 0.5)"),
    contrastRatio("#000000", "rgb(127.5, 127.5, 127.5)"),
    1e-9,
  );
});

test("contrast helpers reject invalid color strings with a clear error", () => {
  assert.throws(() => contrastRatio("#fff", "not-a-color"), /Invalid color "not-a-color"/);
  assert.throws(() => relativeLuminance("rgb(999, 0, 0)"), /Invalid color/);
  assert.equal(wcagMinimum("normal-text", "AA"), 4.5);
  assert.equal(wcagMinimum("normal-text", "AAA"), 7);
  assert.equal(wcagMinimum("large-text", "AA"), 3);
  assert.equal(wcagMinimum("large-text", "AAA"), 4.5);
  assert.equal(wcagMinimum("ui", "AA"), 3);
  assert.equal(formatContrastRatio(4.5), "4.50:1");
  assert.equal(formatContrastRatio(12.345), "12.35:1");
});

test("core contrast checks cover key text-on-surface and on-brand pairs", () => {
  const requiredPairs = [
    ["text-primary", "bg-window"],
    ["text-primary", "bg-panel"],
    ["text-primary", "bg-canvas"],
    ["text-secondary", "bg-panel"],
    ["text-muted", "bg-panel"],
    ["text-link", "bg-window"],
    ["on-brand", "brand"],
    ["on-brand", "brand-hover"],
    ["on-brand", "brand-active"],
    ["brand", "bg-panel"],
    ["success", "success-bg"],
    ["warning", "warning-bg"],
    ["danger", "danger-bg"],
    ["info", "info-bg"],
    ["focus-ring", "bg-panel"],
    ["border-strong", "bg-panel"],
  ] as const;
  for (const [foreground, background] of requiredPairs) {
    assert.ok(
      CORE_CONTRAST_CHECKS.some(
        (check) => check.foreground === foreground && check.background === background,
      ),
      `missing core check: ${foreground} on ${background}`,
    );
  }
});

test("all built-in themes meet WCAG AA for core contrast pairs", () => {
  for (const theme of BUILT_IN_THEMES) {
    const report = checkThemeContrast(theme, { profile: "aa" });
    assert.ok(report.ok, formatContrastReport(report));
    assert.equal(report.failed, 0);
    assert.equal(report.total, CORE_CONTRAST_CHECKS.length);
    assert.equal(describeContrastFailures(report), "");

    const textPairs: ReadonlyArray<readonly [string, string]> = [
      ["text-primary", "bg-window"],
      ["text-primary", "bg-panel"],
      ["text-primary", "bg-panel-raised"],
      ["text-primary", "bg-input"],
      ["text-primary", "bg-toolbar"],
      ["text-primary", "bg-canvas"],
      ["text-primary", "bg-overlay"],
      ["text-primary", "bg-hover"],
      ["text-primary", "bg-active"],
      ["text-primary", "bg-selected"],
      ["text-secondary", "bg-window"],
      ["text-secondary", "bg-panel"],
      ["text-muted", "bg-window"],
      ["text-muted", "bg-panel"],
      ["text-muted", "bg-panel-raised"],
      ["text-muted", "bg-toolbar"],
      ["text-link", "bg-window"],
      ["text-link", "bg-panel"],
      ["text-link", "bg-canvas"],
      ["brand", "bg-window"],
      ["brand", "bg-panel"],
      ["on-brand", "brand"],
      ["on-brand", "brand-hover"],
      ["on-brand", "brand-active"],
      ["node-text", "node-bg"],
    ];
    for (const [foreground, background] of textPairs) {
      const ratio = contrastRatioForTokens(theme, foreground, background);
      assert.ok(
        ratio >= 4.5,
        `${theme.name}: ${foreground} on ${background} = ${formatContrastRatio(ratio)} (< 4.50:1)`,
      );
    }
    for (const surface of ["bg-window", "bg-panel", "bg-input", "bg-canvas"]) {
      const ratio = contrastRatioForTokens(theme, "focus-ring", surface);
      assert.ok(
        ratio >= 3,
        `${theme.name}: focus-ring on ${surface} = ${formatContrastRatio(ratio)} (< 3.00:1)`,
      );
    }
  }
});

test("High Contrast meets the AAA text profile while keeping UI checks at 3:1", () => {
  const report = checkThemeContrast(atriumHighContrastTheme, { profile: "aaa-text" });
  assert.ok(report.ok, formatContrastReport(report));
  assert.equal(report.failed, 0);
  for (const result of report.results) {
    if (result.category === "text") {
      assert.equal(result.required, 7);
      assert.ok(result.ratio + 1e-9 >= 7, `${result.id}: ${result.ratio}`);
    } else {
      assert.equal(result.required, 3);
    }
  }
  // Core on-brand and text pairs reach AAA in High Contrast.
  for (const [foreground, background] of [
    ["text-primary", "bg-window"],
    ["text-primary", "bg-panel"],
    ["text-primary", "bg-selected"],
    ["on-brand", "brand"],
    ["on-brand", "brand-hover"],
    ["on-brand", "brand-active"],
  ] as const) {
    const ratio = contrastRatioForTokens(atriumHighContrastTheme, foreground, background);
    assert.ok(
      ratio >= 7,
      `High Contrast: ${foreground} on ${background} = ${formatContrastRatio(ratio)} (< 7.00:1)`,
    );
  }
});

test("failing contrast checks report exact ratios and failing pairs clearly", () => {
  const broken = JSON.parse(JSON.stringify(atriumDarkTheme)) as Theme;
  broken.id = "broken-theme";
  broken.name = "Broken Theme";
  broken.tokens.text["text-primary"] = "#333333";
  broken.tokens.brand.brand = "#0f766e";

  const report = checkThemeContrast(broken, {
    checks: CORE_CONTRAST_CHECKS.filter(
      (check) =>
        (check.foreground === "text-primary" && check.background === "bg-window") ||
        (check.foreground === "on-brand" && check.background === "brand") ||
        (check.foreground === "text-primary" && check.background === "bg-panel"),
    ),
  });
  assert.equal(report.ok, false);
  assert.equal(report.failed, 3);
  assert.equal(report.passed, 0);
  const primaryOnWindow = report.results.find(
    (result) =>
      result.foregroundToken === "text-primary" && result.backgroundToken === "bg-window",
  );
  assert.ok(primaryOnWindow);
  assert.equal(primaryOnWindow.passes, false);
  assert.ok(primaryOnWindow.ratio < 4.5);
  assert.equal(primaryOnWindow.required, 4.5);

  const formatted = formatContrastReport(report);
  assert.match(formatted, /Broken Theme \(broken-theme\) \[aa\] - 0\/3 passed, 3 failed/);
  assert.ok(formatted.includes("FAIL [text] text-primary on bg-window:"));
  assert.ok(formatted.includes("(required 4.50:1; #333333 on #0f1115)"));
  assert.ok(formatted.includes("FAIL [text] on-brand on brand:"));

  const summary = describeContrastFailures(report);
  assert.ok(summary.includes("text-primary on bg-window:"));
  assert.ok(summary.includes("< 4.50:1"));
  assert.ok(summary.includes("on-brand on brand:"));

  const passing = checkThemeContrast(atriumDarkTheme, {
    checks: [
      {
        id: "text-primary on bg-window",
        foreground: "text-primary",
        background: "bg-window",
        category: "text",
        minRatio: 4.5,
      },
    ],
  });
  assert.equal(passing.ok, true);
  assert.ok(formatContrastReport(passing).includes("All checks passed."));
  assert.ok(formatContrastReport(passing, { verbose: true }).includes("PASS [text]"));
  assert.equal(describeContrastFailures(passing), "");
});

test("contrast checks fail loudly when a theme is missing a required token", () => {
  const incomplete = JSON.parse(JSON.stringify(atriumDarkTheme)) as Theme;
  delete (incomplete.tokens.text as Record<string, unknown>)["text-primary"];
  assert.throws(
    () => checkThemeContrast(incomplete),
    /missing string token "text-primary"/,
  );
});

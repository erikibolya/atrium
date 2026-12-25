import { test } from "node:test";
import { strict as assert } from "node:assert";
import { formatRawColorFindings, lintNoRawColors } from "../index.js";

test("lintNoRawColors flags hex literals with accurate line and column", () => {
  const source = [
    'const a = "#fff";',
    'const b = "color: #0F766E;";',
    'const c = "#11223380";',
    'const d = "#12345";',
    "const e = '#include';",
  ].join("\n");
  const findings = lintNoRawColors(source);
  assert.deepEqual(
    findings.map((finding) => [finding.value, finding.kind, finding.line, finding.column]),
    [
      ["#fff", "hex", 1, 12],
      ["#0F766E", "hex", 2, 19],
      ["#11223380", "hex", 3, 12],
    ],
  );
  for (const finding of findings) {
    assert.match(finding.message, /Raw color literal/);
    assert.match(finding.message, /semantic token/i);
  }
});

test("lintNoRawColors flags CSS color functions", () => {
  const source = [
    "background: rgb(10, 20, 30);",
    "border-color: rgba(0, 0, 0, 0.5);",
    "color: hsl(200, 50%, 40%);",
    "outline-color: oklch(0.5 0.1 200);",
    "fill: hsla(10, 20%, 30%, 0.4);",
  ].join("\n");
  const findings = lintNoRawColors(source);
  assert.deepEqual(
    findings.map((finding) => finding.value),
    [
      "rgb(10, 20, 30)",
      "rgba(0, 0, 0, 0.5)",
      "hsl(200, 50%, 40%)",
      "oklch(0.5 0.1 200)",
      "hsla(10, 20%, 30%, 0.4)",
    ],
  );
  assert.ok(findings.every((finding) => finding.kind === "css-function"));
  assert.deepEqual(
    findings.map((finding) => finding.line),
    [1, 2, 3, 4, 5],
  );
});

test("lintNoRawColors flags Tailwind palette utilities but not semantic token classes", () => {
  const palette = [
    'className="bg-red-500 text-white border-slate-200 hover:bg-teal-600 focus:ring-blue-400"',
    'className="bg-[#fff] text-[rgb(1,2,3)]"',
  ].join("\n");
  const findings = lintNoRawColors(palette);
  const tailwindFindings = findings.filter((finding) => finding.kind === "tailwind-palette");
  assert.deepEqual(
    tailwindFindings.map((finding) => finding.value),
    ["bg-red-500", "text-white", "border-slate-200", "bg-teal-600", "ring-blue-400"],
  );
  assert.ok(findings.some((finding) => finding.kind === "hex" && finding.value === "#fff"));
  assert.ok(findings.some((finding) => finding.kind === "css-function" && finding.value === "rgb(1,2,3)"));

  const withoutPalette = lintNoRawColors(palette, { includeTailwindPaletteClasses: false });
  assert.equal(withoutPalette.filter((finding) => finding.kind === "tailwind-palette").length, 0);

  const semantic = [
    'className="bg-panel text-primary border-default ring-2 focus-visible:ring-2 text-xs rounded-md z-modal"',
    'className="hover:bg-hover data-[state=open]:bg-active bg-scrim text-link on-brand"',
    "color: var(--atrium-text-primary);",
    "background: var(--atrium-bg-panel);",
    "border: 1px solid var(--atrium-border-default);",
  ].join("\n");
  assert.deepEqual(lintNoRawColors(semantic), []);
});

test("lintNoRawColors honors the per-line allow directive", () => {
  const source = [
    'const keep = "#fff"; // atrium-allow-raw-color - logo asset exception',
    'const flagged = "#000";',
    'const alsoFlagged = "#fff";',
  ].join("\n");
  const findings = lintNoRawColors(source);
  assert.deepEqual(
    findings.map((finding) => [finding.value, finding.line]),
    [
      ["#000", 2],
      ["#fff", 3],
    ],
  );

  const customDirective = 'const line = "#abc"; // color-ok\nconst bad = "#def";';
  assert.deepEqual(
    lintNoRawColors(customDirective, { allowDirective: "color-ok" }).map((finding) => finding.value),
    ["#def"],
  );
});

test("lintNoRawColors does not double-report overlapping matches", () => {
  const findings = lintNoRawColors('const x = "color: rgb(0, 0, 0) #000 #fff";');
  assert.deepEqual(
    findings.map((finding) => finding.value),
    ["rgb(0, 0, 0)", "#000", "#fff"],
  );
  assert.deepEqual(lintNoRawColors(""), []);
});

test("formatRawColorFindings prints file, line, column and guidance", () => {
  const findings = lintNoRawColors('const color = "#ff0000";\nconst other = "red";');
  assert.equal(findings.length, 1);
  const formatted = formatRawColorFindings(findings, "src/Button.tsx");
  assert.match(formatted, /^src\/Button\.tsx:1:16: Raw color literal "#ff0000" found \(hex\)\./);
  assert.ok(formatted.includes("var(--atrium-*)"));
  const withoutFile = formatRawColorFindings(findings);
  assert.match(withoutFile, /^1:16: /);
  assert.equal(formatRawColorFindings([]), "");
});

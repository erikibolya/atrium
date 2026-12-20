#!/usr/bin/env node
// Validates the ActiJobs Brief v2 model and optionally exports static HTML mockups.
// Usage:
//   node scripts/actijobs-scaffold/export-mockups.mjs                 # validate only, print stats
//   node scripts/actijobs-scaffold/export-mockups.mjs --out <dir>     # also export screens + node HTMLs

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { buildActijobsV2 } from "./build-actijobs-v2.mjs";
import { renderWireframeHtml, WIREFRAME_HTML_MAX_BYTES } from "../../apps/desktop/src/modules/brief/wireframe.ts";

const outIndex = process.argv.indexOf("--out");
const outDir = outIndex >= 0 ? process.argv[outIndex + 1] : null;
const built = buildActijobsV2();

const errors = [];
const warnings = [];

for (const [variantName, variant] of Object.entries(built.variants)) {
  const w = variant.workspace;
  const nodeIds = new Set(w.spec_nodes.map((node) => node.id));
  const screenIds = new Set(w.screens.map((screen) => screen.id));
  if (nodeIds.size !== w.spec_nodes.length) errors.push(`${variantName}: duplicate node ids`);
  if (screenIds.size !== w.screens.length) errors.push(`${variantName}: duplicate screen ids`);
  for (const node of w.spec_nodes) {
    if (node.parent_id && !nodeIds.has(node.parent_id)) errors.push(`${variantName}: node ${node.id} missing parent ${node.parent_id}`);
    if (node.screen_id && !screenIds.has(node.screen_id)) errors.push(`${variantName}: node ${node.id} missing screen ${node.screen_id}`);
    if (["page", "action", "rule", "state"].includes(node.kind) && !node.screen_id) {
      errors.push(`${variantName}: ${node.kind} ${node.id} has no linked screen`);
    }
    if (!(node.source_refs?.length ?? 0) && !["portfolio", "app", "shelf", "book"].includes(node.kind)) {
      warnings.push(`${variantName}: node ${node.id} has no source refs`);
    }
    for (const ref of node.source_refs ?? []) {
      if (ref.url && !/^https?:\/\//i.test(ref.url)) errors.push(`${variantName}: node ${node.id} invalid source url`);
      if (!ref.label) errors.push(`${variantName}: node ${node.id} source ref without label`);
    }
  }
  for (const edge of w.spec_edges) {
    if (!nodeIds.has(edge.from)) errors.push(`${variantName}: edge ${edge.id} missing from ${edge.from}`);
    if (!nodeIds.has(edge.to)) errors.push(`${variantName}: edge ${edge.id} missing to ${edge.to}`);
  }
  const screenById = new Map(w.screens.map((screen) => [screen.id, screen]));
  for (const screen of w.screens) {
    if (!screen.sections?.length) errors.push(`${variantName}: screen ${screen.id} has no sections`);
    if (!(screen.source_refs?.length ?? 0)) errors.push(`${variantName}: screen ${screen.id} has no source refs`);
    const html = renderWireframeHtml(screen, { appName: screen.app_key });
    const bytes = new TextEncoder().encode(html).length;
    if (bytes > WIREFRAME_HTML_MAX_BYTES) errors.push(`${variantName}: screen ${screen.id} HTML ${bytes} exceeds cap`);
    if (!html.includes("<!doctype html>")) errors.push(`${variantName}: screen ${screen.id} missing doctype`);
    if (!html.includes("Statický HTML náčrt")) errors.push(`${variantName}: screen ${screen.id} missing static wireframe banner`);
  }
  for (const node of w.spec_nodes) {
    if (!["action", "rule", "state"].includes(node.kind)) continue;
    const screen = screenById.get(node.screen_id);
    if (!screen) {
      errors.push(`${variantName}: ${node.kind} ${node.id} has no linked screen`);
      continue;
    }
    const html = renderWireframeHtml(screen, {
      appName: screen.app_key,
      highlightElementId: node.element_id,
      highlightLabel: node.title,
    });
    if (!html.includes('data-atrium-highlight="true"')) {
      errors.push(`${variantName}: ${node.kind} ${node.id} mockup has no highlight anchor`);
    }
  }
  const pages = w.spec_nodes.filter((node) => node.kind === "page");
  const actions = w.spec_nodes.filter((node) => node.kind === "action");
  const rules = w.spec_nodes.filter((node) => node.kind === "rule");
  const states = w.spec_nodes.filter((node) => node.kind === "state");
  const crossEdges = w.spec_edges.filter((edge) => edge.kind === "cross_app");
  console.log(
    `${variantName.padEnd(8)} nodes=${String(w.spec_nodes.length).padStart(4)} pages=${String(pages.length).padStart(3)} actions=${String(actions.length).padStart(4)} rules=${String(rules.length).padStart(3)} states=${String(states.length).padStart(3)} screens=${String(w.screens.length).padStart(3)} edges=${String(w.spec_edges.length).padStart(3)} (cross=${crossEdges.length}) bytes=${built.sizes[variantName]}`,
  );
}

if (warnings.length) console.log(`\nWARNINGS ${warnings.length}:\n` + warnings.slice(0, 10).join("\n"));
if (errors.length) {
  console.error(`\nERRORS ${errors.length}:\n` + errors.slice(0, 30).join("\n"));
  process.exit(1);
}
console.log("\nValidation OK");

if (outDir) {
  const screensDir = path.join(outDir, "screens");
  const nodesDir = path.join(outDir, "nodes");
  fs.mkdirSync(screensDir, { recursive: true });
  fs.mkdirSync(nodesDir, { recursive: true });
  const master = built.variants.master.workspace;
  const index = [];
  let screenFiles = 0;
  let nodeFiles = 0;
  for (const screen of master.screens) {
    const html = renderWireframeHtml(screen, { appName: screen.app_key });
    const file = path.join(screensDir, `${screen.id}.html`);
    fs.writeFileSync(file, html, "utf8");
    screenFiles += 1;
  }
  for (const node of master.spec_nodes) {
    if (!node.screen_id) continue;
    const screen = master.screens.find((item) => item.id === node.screen_id);
    if (!screen) continue;
    const html = renderWireframeHtml(screen, {
      appName: screen.app_key,
      highlightElementId: node.element_id,
      highlightLabel: node.kind === "page" ? "" : node.title,
    });
    const file = path.join(nodesDir, `${node.id}.html`);
    fs.writeFileSync(file, html, "utf8");
    nodeFiles += 1;
    index.push({
      node_id: node.id,
      node_kind: node.kind,
      title: node.title,
      screen_id: screen.id,
      file: path.relative(outDir, file).replace(/\\/g, "/"),
      screen_file: path.relative(outDir, path.join(screensDir, `${screen.id}.html`)).replace(/\\/g, "/"),
    });
  }
  fs.writeFileSync(
    path.join(outDir, "index.json"),
    JSON.stringify({ generated_at: built.generated_at, screens: screenFiles, node_mockups: nodeFiles, stats: built.stats, items: index }, null, 2),
  );
  console.log(`Exported ${screenFiles} screens and ${nodeFiles} node mockups to ${outDir}`);
}

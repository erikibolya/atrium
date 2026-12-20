#!/usr/bin/env node
// Seeds ActiJobs Brief Workspace v2:
//   - parent project ActiJobs (master portfolio brief)
//   - independent subprojects ActiJobs Admin / Business / Public (own team/loop/brief)
// All loops are explicitly paused; no tasks are created or materialized.
//
// Usage:
//   ATRIUM_URL=https://atrium.ibolya.cz ATRIUM_EMAIL=admin@ibolya.cz \
//   ATRIUM_PASSWORD_FILE=/path/to/password.txt node scripts/actijobs-scaffold/seed-v2.mjs

import fs from "node:fs";
import process from "node:process";
import { buildActijobsV2 } from "./build-actijobs-v2.mjs";

const BASE = (process.env.ATRIUM_URL ?? "https://atrium.ibolya.cz").replace(/\/$/, "");
const EMAIL = process.env.ATRIUM_EMAIL ?? "admin@ibolya.cz";
const PASSWORD = process.env.ATRIUM_PASSWORD
  ? process.env.ATRIUM_PASSWORD.trim()
  : process.env.ATRIUM_PASSWORD_FILE
    ? fs.readFileSync(process.env.ATRIUM_PASSWORD_FILE, "utf8").trim()
    : "";
if (!PASSWORD) {
  console.error("Set ATRIUM_PASSWORD_FILE or ATRIUM_PASSWORD.");
  process.exit(2);
}

let sessionCookie = "";
let csrfCookie = "";
function extractCookies(response) {
  const list = typeof response.headers.getSetCookie === "function" ? response.headers.getSetCookie() : [response.headers.get("set-cookie")].filter(Boolean);
  for (const raw of list) {
    const [name, ...rest] = raw.split(";")[0].split("=");
    const value = rest.join("=");
    if (name === "atrium_session") sessionCookie = value;
    if (name === "atrium_csrf") csrfCookie = value;
  }
}
async function request(method, path, { body, csrfToken = "" } = {}) {
  const headers = { Accept: "application/json" };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  headers.Cookie = `atrium_session=${sessionCookie}; atrium_csrf=${csrfCookie}`;
  if (csrfToken) headers["X-CSRF-Token"] = csrfToken;
  const response = await fetch(`${BASE}${path}`, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  extractCookies(response);
  const text = await response.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch { json = null; }
  if (!response.ok) {
    const message = json?.error?.message ?? json?.error?.code ?? text.slice(0, 300);
    throw new Error(`${method} ${path} -> HTTP ${response.status}: ${message}`);
  }
  return json;
}

const REPO_URL = "https://gitea.vpn.actijobs.com/ActiUnit/ActiJobs.git";
const PROJECTS = {
  master: {
    slug: "actijobs",
    name: "ActiJobs",
    description:
      "ActiJobs – master projekt (architektura, integrace a cross-app vazby). Tři nezávislé aplikace Admin, Business a Public mají vlastní Atrium subprojekty, týmy, briefy a mockupy. Úkoly zatím nespouštět.",
    briefTitle: "ActiJobs – architektura a integrace (read-only)",
    briefDescription: "Master brief: funkční pavouk všech tří aplikací, cross-app toky, ER model a mockupy.",
    scope: "cross",
  },
  admin: {
    slug: "actijobs-admin",
    name: "ActiJobs Admin",
    description: "ActiJobs Admin – samostatný subprojekt administrace (vlastní tým, loop, brief a mockupy). Read-only scaffolding bez spuštěných úkolů.",
    briefTitle: "ActiJobs Admin – zadání a mockupy (read-only)",
    briefDescription: "App-scoped brief Adminu: funkční pavouk, 114 BookStack obrazovek, wireframy, ER model a plán.",
    scope: "admin",
  },
  business: {
    slug: "actijobs-business",
    name: "ActiJobs Business",
    description: "ActiJobs Business – samostatný subprojekt firemního portálu (vlastní tým, loop, brief a mockupy). Read-only scaffolding bez spuštěných úkolů.",
    briefTitle: "ActiJobs Business – zadání a mockupy (read-only)",
    briefDescription: "App-scoped brief Businessu: funkční pavouk, 128 BookStack obrazovek, wireframy, ER model a plán.",
    scope: "business",
  },
  public: {
    slug: "actijobs-public",
    name: "ActiJobs Public",
    description: "ActiJobs Public – samostatný subprojekt portálu uchazečů (vlastní tým, loop, brief a mockupy). Read-only scaffolding bez spuštěných úkolů.",
    briefTitle: "ActiJobs Public – zadání a mockupy (read-only)",
    briefDescription: "App-scoped brief Publicu: funkční pavouk, 52 BookStack obrazovek, wireframy, ER model a plán.",
    scope: "public",
  },
};

const login = await request("POST", "/api/v1/auth/login", { body: { email: EMAIL, password: PASSWORD } });
const csrf = login.csrf_token;

async function ensureProject(spec) {
  const projects = await request("GET", "/api/v1/projects?limit=200");
  let project = (projects?.items ?? []).find((item) => item.slug === spec.slug || item.name === spec.name);
  if (!project) {
    project = await request("POST", "/api/v1/projects", {
      csrfToken: csrf,
      body: {
        name: spec.name,
        slug: spec.slug,
        description: spec.description,
        default_branch: "dev",
        repository_url: REPO_URL,
      },
    });
    console.log(`created project ${spec.slug} ${project.id}`);
  } else {
    console.log(`reusing project ${spec.slug} ${project.id}`);
  }
  // Safety: never let the supervisor process scaffolding work.
  const loop = await request("GET", `/api/v1/projects/${project.id}/loop`);
  if (loop?.state && !["paused", "stopped"].includes(loop.state)) {
    await request("POST", `/api/v1/projects/${project.id}/loop/pause`, {
      csrfToken: csrf,
      body: { expected_revision: loop.revision },
    });
    console.log(`  paused loop for ${spec.slug}`);
  } else if (loop?.state) {
    console.log(`  loop state: ${loop.state}`);
  }
  return project;
}

async function ensureBrief(project, spec, placeholderScope) {
  const briefs = await request("GET", `/api/v1/projects/${project.id}/briefs?limit=200`);
  let brief = null;
  for (const item of briefs?.items ?? []) {
    if (item.title === spec.briefTitle) { brief = item; break; }
  }
  if (!brief && spec.slug === "actijobs") {
    brief = (briefs?.items ?? []).find((item) => item.title.startsWith("ActiJobs")) ?? null;
  }
  if (!brief) {
    brief = await request("POST", `/api/v1/projects/${project.id}/briefs`, {
      csrfToken: csrf,
      body: {
        title: spec.briefTitle,
        description: spec.briefDescription,
        workspace: { schema_version: 2, app_scope: placeholderScope },
      },
    });
    console.log(`  created brief ${brief.id} rev ${brief.revision}`);
  } else {
    console.log(`  reusing brief ${brief.id} rev ${brief.revision} (${brief.status})`);
  }
  return brief;
}

const projects = {};
for (const [key, spec] of Object.entries(PROJECTS)) {
  projects[key] = await ensureProject(spec);
}
const briefs = {};
for (const [key, spec] of Object.entries(PROJECTS)) {
  briefs[key] = await ensureBrief(projects[key], spec, PROJECTS[key].scope);
}

const projectRefs = {};
for (const key of ["admin", "business", "public"]) {
  projectRefs[key] = { projectId: projects[key].id, briefId: briefs[key].id };
}
const built = buildActijobsV2({ projectRefs });
const variants = {
  master: { ...PROJECTS.master, project: projects.master, brief: briefs.master, generated: built.variants.master },
  admin: { ...PROJECTS.admin, project: projects.admin, brief: briefs.admin, generated: built.variants.admin },
  business: { ...PROJECTS.business, project: projects.business, brief: briefs.business, generated: built.variants.business },
  public: { ...PROJECTS.public, project: projects.public, brief: briefs.public, generated: built.variants.public },
};

for (const [key, variant] of Object.entries(variants)) {
  const workspace = JSON.parse(JSON.stringify(variant.generated.workspace));
  workspace.portfolio = {
    parent_project_id: projects.master.id,
    parent_brief_id: briefs.master.id,
    note: key === "master" ? "Master brief zastřešuje tři app subprojekty." : `App-scoped brief projektu ${variant.project.slug}; master brief je v projektu ActiJobs.`,
  };
  if (key !== "master") {
    // App-scoped brief still references the master parent and sibling briefs.
    workspace.overview.overview_note = `Tento brief je v subprojektu ${variant.project.slug}; master brief je ${briefs.master.id} v projektu ${projects.master.id}.`;
  }
  // Refresh brief list to get the latest revision before patching.
  const briefsNow = await request("GET", `/api/v1/projects/${variant.project.id}/briefs?limit=200`);
  const latest = (briefsNow?.items ?? []).find((item) => item.id === variant.brief.id) ?? variant.brief;
  if (latest.status === "in_review") {
    console.log(`SKIP ${key}: brief ${latest.id} is in_review (read-only)`);
  } else if (latest.status === "approved") {
    console.log(`SKIP ${key}: brief ${latest.id} is approved (read-only; create a new draft/revision first)`);
  } else {
    const updated = await request("PATCH", `/api/v1/projects/${variant.project.id}/briefs/${latest.id}`, {
      csrfToken: csrf,
      body: {
        title: variant.briefTitle,
        description: variant.briefDescription,
        workspace,
        expected_revision: latest.revision,
      },
    });
    console.log(`UPDATED ${key}: project=${variant.project.id} brief=${updated.id} rev=${updated.revision} nodes=${workspace.spec_nodes.length} screens=${workspace.screens.length} bytes=${Buffer.byteLength(JSON.stringify(workspace))}`);
  }
}

console.log("\nSUMMARY");
console.log(JSON.stringify({
  projects: Object.fromEntries(Object.entries(projects).map(([k, p]) => [k, { id: p.id, slug: p.slug, name: p.name }])),
  briefs: Object.fromEntries(Object.entries(briefs).map(([k, b]) => [k, { id: b.id }])),
  stats: built.stats,
  workspace_bytes: built.sizes,
}, null, 2));

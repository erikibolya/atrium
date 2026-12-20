#!/usr/bin/env node
// Seeds the Atrium Brief demo project with synthetic workspace data.
// Usage:
//   ATRIUM_URL=https://atrium.ibolya.cz \
//   ATRIUM_EMAIL=admin@ibolya.cz \
//   ATRIUM_PASSWORD_FILE=/path/to/password.txt \
//   node scripts/brief-demo/seed.mjs
// or set ATRIUM_PASSWORD directly. The script never prints credentials.

import fs from "node:fs";
import process from "node:process";
import { demoProject } from "./actijobs-workspace.mjs";
import { buildDemoV2 } from "./build-demo-v2.mjs";

const { workspace: demoWorkspace, stats: demoStats } = buildDemoV2();
const demoDescription =
  "Mockovací projekt pro ladění Atrium Brief Workspace v2. Kurátorovaný výběr ze scaffoldingu ActiJobs (BookStack + repo) pro ladění funkční mapy, ER modelu a mockup galerie; nejde o spuštění reálných úkolů.";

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
  const list =
    typeof response.headers.getSetCookie === "function"
      ? response.headers.getSetCookie()
      : [response.headers.get("set-cookie")].filter(Boolean);
  for (const raw of list) {
    const [name, ...rest] = raw.split(";")[0].split("=");
    const value = rest.join("=");
    if (name === "atrium_session") sessionCookie = value;
    if (name === "atrium_csrf") csrfCookie = value;
  }
}

async function request(method, path, { body, csrfToken = "", allowStatus = [] } = {}) {
  const headers = { Accept: "application/json" };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  headers.Cookie = `atrium_session=${sessionCookie}; atrium_csrf=${csrfCookie}`;
  if (csrfToken) headers["X-CSRF-Token"] = csrfToken;
  const response = await fetch(`${BASE}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  extractCookies(response);
  const text = await response.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  if (!response.ok && !allowStatus.includes(response.status)) {
    const message = json?.error?.message ?? json?.error?.code ?? text.slice(0, 300);
    throw new Error(`${method} ${path} -> HTTP ${response.status}: ${message}`);
  }
  return { status: response.status, body: json };
}

const login = await request("POST", "/api/v1/auth/login", {
  body: { email: EMAIL, password: PASSWORD },
});
const csrfToken = login.body?.csrf_token;
if (!csrfToken) throw new Error("Login did not return a csrf token.");

let project = null;
const projects = await request("GET", "/api/v1/projects?limit=200");
for (const item of projects.body?.items ?? []) {
  if (item.slug === demoProject.slug || item.name === demoProject.name) {
    project = item;
    break;
  }
}
if (!project) {
  const created = await request("POST", "/api/v1/projects", {
    csrfToken,
    body: {
      name: demoProject.name,
      slug: demoProject.slug,
      description: demoDescription,
      default_branch: demoProject.default_branch,
    },
  });
  project = created.body;
  console.log(`created project ${project.id} (${project.slug})`);
} else {
  console.log(`reusing project ${project.id} (${project.slug})`);
}

// Keep the demo project safe: do not let the supervisor run anything for it.
const loop = await request("GET", `/api/v1/projects/${project.id}/loop`);
if (loop.body && loop.body.state && !["paused", "stopped"].includes(loop.body.state)) {
  await request("POST", `/api/v1/projects/${project.id}/loop/pause`, {
    csrfToken,
    body: { expected_revision: loop.body.revision },
  });
  console.log("paused project loop");
} else if (loop.body) {
  console.log(`project loop state: ${loop.body.state}`);
}

const title = "ActiJobs – Briefing Demo (mock)";
const briefs = await request("GET", `/api/v1/projects/${project.id}/briefs?limit=200`);
let brief = null;
for (const item of briefs.body?.items ?? []) {
  if (item.title === title) {
    brief = item;
    break;
  }
}
if (!brief) {
  const created = await request("POST", `/api/v1/projects/${project.id}/briefs`, {
    csrfToken,
    body: {
      title,
      description: demoDescription,
      workspace: demoWorkspace,
    },
  });
  brief = created.body;
  console.log(`created brief ${brief.id} revision ${brief.revision}`);
} else if (brief.status === "in_review" || brief.status === "approved" || brief.archived_at) {
  console.log(`brief ${brief.id} is ${brief.status}${brief.archived_at ? " (archived)" : ""} and read-only; skipping workspace update`);
} else {
  const updated = await request("PATCH", `/api/v1/projects/${project.id}/briefs/${brief.id}`, {
    csrfToken,
    body: {
      title,
      description: demoDescription,
      workspace: demoWorkspace,
      expected_revision: brief.revision,
    },
  });
  brief = updated.body;
  console.log(`updated brief ${brief.id} to revision ${brief.revision}`);
}

console.log(JSON.stringify({ project_id: project.id, brief_id: brief.id, revision: brief.revision, stats: demoStats }, null, 2));

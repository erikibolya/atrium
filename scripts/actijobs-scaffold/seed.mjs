#!/usr/bin/env node
// Adds the ActiJobs project to Atrium and seeds its read-only scaffolding brief workspace.
// Usage:
//   ATRIUM_URL=https://atrium.ibolya.cz ATRIUM_EMAIL=admin@ibolya.cz \
//   ATRIUM_PASSWORD_FILE=/path/to/password.txt node scripts/actijobs-scaffold/seed.mjs

import fs from "node:fs";
import process from "node:process";
import { actijobsProject, actijobsWorkspace } from "./actijobs-workspace.mjs";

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

async function request(method, path, { body, csrfToken = "" } = {}) {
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
  if (!response.ok) {
    const message = json?.error?.message ?? json?.error?.code ?? text.slice(0, 300);
    throw new Error(`${method} ${path} -> HTTP ${response.status}: ${message}`);
  }
  return json;
}

const login = await request("POST", "/api/v1/auth/login", {
  body: { email: EMAIL, password: PASSWORD },
});
const csrfToken = login.csrf_token;

let project = null;
const projects = await request("GET", "/api/v1/projects?limit=200");
for (const item of projects?.items ?? []) {
  if (item.slug === actijobsProject.slug || item.name === actijobsProject.name) {
    project = item;
    break;
  }
}
if (!project) {
  project = await request("POST", "/api/v1/projects", {
    csrfToken,
    body: {
      name: actijobsProject.name,
      slug: actijobsProject.slug,
      description: actijobsProject.description,
      default_branch: actijobsProject.default_branch,
      repository_url: actijobsProject.repository_url,
    },
  });
  console.log(`created project ${project.id} (${project.slug})`);
} else {
  console.log(`reusing project ${project.id} (${project.slug})`);
}

// Keep the scaffolding project safe: no supervisor work should start.
const loop = await request("GET", `/api/v1/projects/${project.id}/loop`);
if (loop?.state && !["paused", "stopped"].includes(loop.state)) {
  await request("POST", `/api/v1/projects/${project.id}/loop/pause`, {
    csrfToken,
    body: { expected_revision: loop.revision },
  });
  console.log("paused project loop");
} else if (loop?.state) {
  console.log(`project loop state: ${loop.state}`);
}

const title = "ActiJobs – zadání a scaffolding (read-only)";
const briefs = await request("GET", `/api/v1/projects/${project.id}/briefs?limit=200`);
let brief = null;
for (const item of briefs?.items ?? []) {
  if (item.title === title) {
    brief = item;
    break;
  }
}
const description = actijobsProject.description;
if (!brief) {
  brief = await request("POST", `/api/v1/projects/${project.id}/briefs`, {
    csrfToken,
    body: { title, description, workspace: actijobsWorkspace },
  });
  console.log(`created brief ${brief.id} revision ${brief.revision}`);
} else if (brief.status === "in_review") {
  console.log(`brief ${brief.id} is in_review and read-only; skipping workspace update`);
} else {
  brief = await request("PATCH", `/api/v1/projects/${project.id}/briefs/${brief.id}`, {
    csrfToken,
    body: {
      title,
      description,
      workspace: actijobsWorkspace,
      expected_revision: brief.revision,
    },
  });
  console.log(`updated brief ${brief.id} to revision ${brief.revision}`);
}

console.log(JSON.stringify({ project_id: project.id, brief_id: brief.id, revision: brief.revision }, null, 2));

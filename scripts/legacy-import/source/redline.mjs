import fs from "node:fs";
import path from "node:path";
import { checkedPath, readRegular } from "../lib/files.mjs";
import { parseJson } from "../lib/json.mjs";

function entries(dir, limit, directories) {
  const names = [];
  const handle = fs.opendirSync(checkedPath(dir));
  try {
    let entry;
    while ((entry = handle.readSync())) {
      if (names.length >= limit || !(directories ? entry.isDirectory() : entry.isFile())
          || !/^[A-Za-z0-9][A-Za-z0-9._-]{0,95}$/.test(entry.name) || entry.name.includes("..")) throw new Error();
      names.push(entry.name);
    }
  } finally { handle.closeSync(); }
  return names.sort();
}

function fields(record, allowed) {
  if (!record || typeof record !== "object" || Array.isArray(record)
      || Object.keys(record).some(key => !allowed.includes(key))) throw new Error();
}

export function readSessions(root) {
  let remaining = 8 * 1024 ** 2;
  function text(file) {
    const bytes = readRegular(file, Math.min(remaining, 512 * 1024));
    remaining -= bytes.length;
    return new TextDecoder("utf8", { fatal: true }).decode(bytes);
  }
  const header = parseJson(text(path.join(root, "project.json")));
  fields(header, ["project", "exported_at"]);
  fields(header.project, ["id", "name", "slug", "description", "default_branch"]);
  if (!header.exported_at) throw new Error();
  const base = path.join(root, "sessions");
  const sessions = entries(base, 100, true).map(id => {
    const dir = path.join(base, id);
    const names = entries(dir, 5, false);
    const allowed = ["meta.json", "annotations.json", "screenshot.png", "review.md", "AI-PROMPT.md"];
    if (names.some(name => !allowed.includes(name))) throw new Error();
    const meta = parseJson(text(path.join(dir, "meta.json")));
    fields(meta, ["id", "project_id", "title", "url", "note", "status", "created_at", "submitted_at",
      "updated_at", "resolved_at", "created_by", "image", "image_width", "image_height", "sha256", "size_bytes"]);
    const { project_id, sha256, size_bytes, ...info } = meta;
    if (project_id !== header.project.id || meta.id !== id || meta.image !== "screenshot.png"
        || ![meta.image_width, meta.image_height].every(n => Number.isInteger(n) && n > 0 && n <= 100000)) throw new Error();
    const session = {
      id, project_id, meta: info,
      files: [{ role: "screenshot", path: `sessions/${id}/screenshot.png`, mime: "image/png", sha256, size_bytes }],
    };
    if (names.includes("annotations.json")) {
      const annotations = parseJson(text(path.join(dir, "annotations.json")));
      fields(annotations, ["session", "annotations", "submitted_at"]);
      if (annotations.session !== id || !Array.isArray(annotations.annotations) || annotations.annotations.length > 500) throw new Error();
      session.annotations = annotations;
    }
    if (names.includes("review.md")) session.review_md = text(path.join(dir, "review.md"));
    if (names.includes("AI-PROMPT.md")) session.ai_prompt_md = text(path.join(dir, "AI-PROMPT.md"));
    return session;
  });
  if (!sessions.length) throw new Error();
  return { schema: "atrium.legacy.redline.export.v1", exported_at: header.exported_at, projects: [header.project], sessions };
}

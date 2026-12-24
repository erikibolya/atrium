import type { ApiResponse } from "../../lib/runtime/types";
import { safePreviewSuffix } from "./preview";

type ReadPreview = (path: string) => Promise<ApiResponse>;

// A local Blob does not carry the server's CSP headers. Permit sanitized inline
// styles only inside the opaque, scriptless sandbox. No remote subresources.
export const LOCAL_PREVIEW_CSP =
  "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'";

const variantPath = /^\/api\/v1\/design\/variants\/[a-f0-9-]{36}\/preview$/i;
const screenshotPath = /^\/api\/v1\/artifacts\/[a-f0-9-]{36}\/preview$/i;

function raster(mime: string | undefined) {
  return mime === "image/png" || mime === "image/jpeg" || mime === "image/webp";
}

// Server-sanitized links use double-quoted attributes. Only resolve relative files
// present in this variant's manifest. Never use document URLs as proxy paths.
async function inlineAssets(read: ReadPreview, html: string, artifacts: unknown) {
  if (!Array.isArray(artifacts)) return html;
  const manifest = artifacts;
  const entry = manifest.find((item) => item?.role === "preview")?.path;
  if (typeof entry !== "string") return html;
  const loaded = new Map<string, string>();
  let size = html.length;
  async function resolve(base: string, ref: string, stylesheet = false) {
    if (!safePreviewSuffix(ref) || !/^[a-z0-9._-][a-z0-9._/-]*$/i.test(ref.split(/[?#]/)[0]!)) {
      throw new Error("Invalid preview reference");
    }
    const segments = base.split("/").slice(0, -1);
    for (const part of ref.split(/[?#]/)[0]!.split("/")) {
      if (part === ".") continue;
      if (part === "..") {
        if (!segments.length) throw new Error("Invalid preview path");
        segments.pop();
      } else segments.push(part);
    }
    const path = segments.join("/");
    const asset = manifest.find((item) => item?.role === "asset" && item.path === path);
    if (!asset || !(stylesheet ? asset.mime === "text/css" : raster(asset.mime))) return;
    const endpoint = `/api/v1/artifacts/${asset.artifact_id}/preview`;
    if (!screenshotPath.test(endpoint)) throw new Error("Invalid preview asset");
    const key = `${endpoint}:${asset.mime}`;
    let body = loaded.get(key);
    if (body === undefined) {
      if (loaded.size >= 64) throw new Error("Too many preview assets");
      const response = await read(endpoint);
      if (response.status !== 200 || response.preview_state !== "available" ||
          response.content_type?.split(";")[0]?.trim() !== asset.mime) {
        throw new Error("Preview asset unavailable");
      }
      body = response.body;
      loaded.set(key, body);
    }
    size += body.length;
    if (size > 16 * 1024 * 1024) throw new Error("Preview too large");
    if (stylesheet) return css(body, path);
    if (!/^[A-Za-z0-9+/]+={0,2}$/.test(body)) throw new Error("Invalid raster");
    return `data:${asset.mime};base64,${body}`;
  }

  async function css(text: string, base: string): Promise<string> {
    let output = "";
    let index = 0;
    for (const match of text.matchAll(/var\(--atrium-raster-((?:[0-9a-f]{2}){1,1024})\)|url\(\s*(["']?)([^"')\s]+)\2\s*\)/gi)) {
      const ref = match[1]
        ? match[1].replace(/../g, (pair) => String.fromCharCode(parseInt(pair, 16)))
        : match[3]!;
      const data = await resolve(base, ref);
      output += text.slice(index, match.index) + (data ? `url(${data})` : "none");
      index = match.index + match[0].length;
    }
    return output + text.slice(index);
  }

  const parts: string[] = [];
  let offset = 0;
  for (const match of html.matchAll(/<link rel="stylesheet" href="([^"]+)"( media="[^"]*")?>|<style>([\s\S]*?)<\/style>|<[a-z][^>]*>/gi)) {
    parts.push(html.slice(offset, match.index));
    let tag = match[0];
    if (match[1]) {
      const body = await resolve(entry, match[1], true);
      tag = body ? `<style${match[2] ?? ""}>${body.replaceAll("<", "\\3c ")}</style>` : "";
    } else if (match[3] !== undefined) {
      tag = `<style>${await css(match[3], entry)}</style>`;
    } else {
      const style = tag.match(/ style="([^"]*)"/i);
      if (style) {
        const rules = await css(style[1]!, entry);
        tag = tag.replace(style[0], () => ` style="${rules}"`);
      }
      const src = /^<img\b/i.test(tag) && tag.match(/ src="([^"]+)"/i);
      if (src) {
        const data = await resolve(entry, src[1]!);
        tag = tag.replace(src[0], data ? ` src="${data}"` : "");
      }
    }
    parts.push(tag);
    offset = match.index + match[0].length;
  }
  return parts.join("") + html.slice(offset);
}

/** Fetch only the authenticated, re-sanitized P4-07 representation. */
export async function protectedPreview(
  read: ReadPreview,
  path: string,
  mode: "preview" | "screenshot",
  artifacts?: unknown,
): Promise<Blob> {
  const allowed = mode === "preview" ? variantPath : screenshotPath;
  if (!allowed.test(path)) throw new Error("Invalid preview path");
  const response = await read(path);
  const mime = response.content_type?.split(";")[0]?.trim().toLowerCase();
  if (response.status !== 200 || response.preview_state !== "available" || !response.body.trim()) {
    throw new Error("Preview unavailable");
  }
  if (mode === "preview" && mime === "text/html") {
    return new Blob([
      `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${LOCAL_PREVIEW_CSP}">`,
      await inlineAssets(read, response.body, artifacts),
    ], { type: mime });
  }
  if (mode === "screenshot" && raster(mime)) {
    const bytes = Uint8Array.from(atob(response.body), (char) => char.charCodeAt(0));
    return new Blob([bytes], { type: mime });
  }
  throw new Error("Unexpected preview MIME");
}

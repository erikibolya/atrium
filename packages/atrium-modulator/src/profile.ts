import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";

export const digest =
  "98c42960f701c73e9c1f2d96593f5bec1627f28b696daad105bb8548c7c46c6a";
export const ids = [
  "build",
  "facts",
  "shell",
  "overlap",
  "ambiguous",
  "anchor",
  "partial",
  "missing",
  "batch",
  "broad",
] as const;
export type Guard = (typeof ids)[number];
export type Profile = {
  version: 1;
  model: "deepseek/deepseek-flash";
  max_doses: number;
  cooldown_ms: number;
  templates: Guard[];
};
export function validate(value: unknown): value is Profile {
  if (
    !value ||
    typeof value !== "object" ||
    Object.keys(value).sort().join(",") !==
      "cooldown_ms,max_doses,model,templates,version"
  )
    return false;
  const p = value as Profile;
  return (
    p.version === 1 &&
    p.model === "deepseek/deepseek-flash" &&
    Number.isInteger(p.max_doses) &&
    p.max_doses > 0 &&
    p.max_doses <= 3 &&
    Number.isInteger(p.cooldown_ms) &&
    p.cooldown_ms >= 1000 &&
    p.cooldown_ms <= 60000 &&
    Array.isArray(p.templates) &&
    p.templates.length === ids.length &&
    ids.every((key, i) => p.templates[i] === key)
  );
}
export function profile(bytes?: Uint8Array): Profile | undefined {
  try {
    if (!bytes) {
      const file = new URL("./profile.json", import.meta.url);
      if (statSync(file).size > 2048) return;
      bytes = readFileSync(file);
    }
    if (
      bytes.length > 2048 ||
      createHash("sha256").update(bytes).digest("hex") !== digest
    )
      return;
    const p: unknown = JSON.parse(new TextDecoder().decode(bytes));
    if (validate(p)) return p;
  } catch {
    /* An invalid local installation disables all hooks. */
  }
}

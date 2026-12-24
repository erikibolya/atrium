import type { Guard } from "./profile.ts";
export type Mode = "shadow" | "enforce";
export type Row = {
  guard: Guard;
  mode: Mode;
  version: 1;
  seq: number;
  decision: "wouldHaveFired" | "acted";
};
export const cap = 30;
export function record(rows: Row[], guard: Guard, mode: Mode) {
  if (rows.length < cap)
    rows.push({
      guard,
      mode,
      version: 1,
      seq: rows.length + 1,
      decision: mode === "shadow" ? "wouldHaveFired" : "acted",
    });
}
const input = {
  type: "object",
  properties: { sessionID: { type: "string", minLength: 1, maxLength: 128 } },
  required: ["sessionID"],
  additionalProperties: false,
};
export const contract = {
  id: "atrium-modulator",
  methods: { decisions: { input, output: { type: "object" } } },
  events: {},
};

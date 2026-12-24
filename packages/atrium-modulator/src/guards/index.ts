import type { Guard, Profile } from "../profile.ts";
import { record, type Mode, type Row } from "../telemetry.ts";
import { span } from "./edit.ts";

export type Options = { mode: Mode; run: string; role: string; model: string };
type Base = { sessionID: string; agent: string };
type Tool = Base & {
  tool: string;
  input?: Record<string, unknown>;
  status?: string;
  error?: { message?: string };
};
type Context = Base & {
  model: { providerID: string; id: string; variant?: string };
  messages: unknown[];
};
const hints: Record<Guard, string> = {
  build:
    "Check the task criteria, inspect the target, make a focused change and report the checks you ran.",
  facts:
    "Atrium worker: isolated task checkout. Verification and review are separate worker stages.",
  shell:
    "Inspect the diff before any further changes. Prefer the edit tool with an exact anchor over shell patches.",
  overlap:
    "Keep the shared context as a unique anchor. Check the changed span in the diff.",
  ambiguous:
    "Repeated context makes this span ambiguous. Inspect the file and choose distinct surrounding lines before editing again.",
  anchor:
    "Read the current target lines and choose a unique literal anchor before another edit.",
  partial:
    "A write may be incomplete. Compare the current file and diff, then repair only missing changes. Do not replay the write.",
  missing:
    "Inventory the nearest known parent with a narrow glob before trying another path.",
  batch: "Group independent lookups in one turn and reuse the results.",
  broad:
    "Limit traversal to the relevant source subtree and a specific file pattern.",
};
function state(agent: string) {
  return {
    agent: agent as string | undefined,
    first: true,
    lookups: 0,
    lookupTurn: 0,
    pending: new Map<Guard, string>(),
    rows: [] as Row[],
    budget: new Map<Guard, { count: number; last: number }>(),
  };
}
type State = ReturnType<typeof state>;
function before(s: State, e: Tool) {
  const input = e.input;
  if (!input || typeof input !== "object") return;
  const { command, pattern, path, oldString, newString } = input;
  const lookup =
    (e.tool === "read" && typeof path === "string") ||
    (["grep", "glob"].includes(e.tool) && typeof pattern === "string");
  s.lookupTurn = lookup ? Math.min(2, s.lookupTurn + 1) : 2;
  if (
    e.tool === "shell" &&
    typeof command === "string" &&
    command.length <= 8192
  ) {
    if (/(?:^|[;&|\n])\s*(?:apply_patch|git\s+apply|patch)\b/.test(command))
      s.pending.set("shell", hints.shell);
    if (
      /(?:^|[;&|\n])\s*(?:find\s+[./](?:\s|$)|ls\s+-R\b|grep\s+-[rR]\b)/.test(
        command,
      )
    )
      s.pending.set("broad", hints.broad);
  }
  if (
    (e.tool === "glob" &&
      typeof pattern === "string" &&
      ["**/*", "**", "**/**"].includes(pattern) &&
      (!path || path === "." || path === "/")) ||
    (e.tool === "grep" &&
      typeof pattern === "string" &&
      [".*", ".+"].includes(pattern) &&
      !path)
  )
    s.pending.set("broad", hints.broad);
  if (
    e.tool === "edit" &&
    typeof path === "string" &&
    typeof oldString === "string" &&
    typeof newString === "string"
  ) {
    const delta = span(oldString, newString);
    if (delta === "ambiguous" || (delta && input.replaceAll === true))
      s.pending.set("ambiguous", hints.ambiguous);
    else if (delta)
      s.pending.set(
        "overlap",
        `${hints.overlap} Lines removed: ${delta.removed}; added: ${delta.added}.`,
      );
  }
}
function after(s: State, e: Tool) {
  if (e.status !== "error" || typeof e.error?.message !== "string") return;
  const text = e.error.message.slice(0, 2048);
  if (
    e.tool === "edit" &&
    /oldstring|anchor mismatch|could not find|multiple matches|no match|not unique|failed to find/i.test(
      text,
    )
  )
    s.pending.set("anchor", hints.anchor);
  if (
    ["edit", "write", "shell"].includes(e.tool) &&
    /partial(?:ly)? (?:write|writ|applied)|short write|enospc|incomplete write/i.test(
      text,
    )
  )
    s.pending.set("partial", hints.partial);
  if (
    ["read", "edit", "grep", "glob"].includes(e.tool) &&
    /enoent|no such file|(?:file|path|directory).*not found|does not exist/i.test(
      text,
    )
  )
    s.pending.set("missing", hints.missing);
}
export function engine(options: Options, p: Profile, clock = Date.now) {
  const sessions = new Map<string, State>();
  const safe =
    <T>(fn: (e: T) => void) =>
    (e: T) => {
      try {
        fn(e);
      } catch {
        /* No tool or model retry on extension failure. */
      }
    };
  function tool(fn: typeof before) {
    return safe((e: Tool) => {
      const s = sessions.get(e.sessionID);
      if (s?.agent && s.agent === e.agent) fn(s, e);
    });
  }
  return {
    before: tool(before),
    after: tool(after),
    rows: (id: string) => sessions.get(id)?.rows.slice() ?? [],
    reset: (id: string) => sessions.delete(id),
    clear: () => sessions.clear(),
    context: safe((e: Context) => {
      const { sessionID: id, agent, model } = e;
      if (typeof id !== "string" || !id || id.length > 128) return;
      if (
        !["build", "ambient"].includes(agent) ||
        model?.providerID !== "deepseek" ||
        model.id !== "deepseek-flash" ||
        (model.variant !== undefined && model.variant !== "default") ||
        !Array.isArray(e.messages)
      ) {
        // A temporary change of agent/model ends the current tool turn only.
        // Decisions, first-turn state and dose limits live until session deletion.
        const previous = sessions.get(id);
        if (previous) {
          previous.agent = undefined;
          previous.pending.clear();
          previous.lookups = previous.lookupTurn = 0;
        }
        return;
      }
      if (!sessions.has(id) && sessions.size >= 32) return;
      const s = sessions.get(id) ?? state(agent);
      sessions.set(id, s);
      s.agent = agent;
      if (s.first) {
        s.pending.set("build", hints.build);
        s.pending.set(
          "facts",
          hints.facts +
            ` Platform: ${process.platform === "win32" ? "Windows" : process.platform === "linux" ? "Linux" : "other"}. Agent: ${agent}.`,
        );
        s.first = false;
      }
      s.lookups = s.lookupTurn === 1 ? s.lookups + 1 : 0;
      s.lookupTurn = 0;
      if (s.lookups >= 3) {
        s.pending.set("batch", hints.batch);
        s.lookups = 0;
      }
      const now = clock();
      const ready = [...s.pending].filter(([key]) => {
        const b = s.budget.get(key);
        return !b || (b.count < p.max_doses && now - b.last >= p.cooldown_ms);
      });
      s.pending.clear();
      if (!ready.length) return;
      if (options.mode === "enforce")
        e.messages.push({
          role: "user",
          content: [
            {
              type: "text",
              text:
                "Atrium guidance:\n" + ready.map(([, text]) => text).join("\n"),
            },
          ],
        });
      for (const [guard] of ready) {
        s.budget.set(guard, {
          count: (s.budget.get(guard)?.count ?? 0) + 1,
          last: now,
        });
        record(s.rows, guard, options.mode);
      }
    }),
  };
}

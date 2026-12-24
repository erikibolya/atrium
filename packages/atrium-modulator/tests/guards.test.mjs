import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import plugin from "../src/index.ts";
import { profile, validate } from "../src/profile.ts";
import { engine } from "../src/guards/index.ts";
import { span } from "../src/guards/edit.ts";
const options = {
    mode: "enforce",
    role: "programmer",
    model: "deepseek/deepseek-flash",
    run: "run1",
};
const base = {
    sessionID: "a",
    agent: "build",
    model: { providerID: "deepseek", id: "deepseek-flash", variant: "default" },
};
function context(extra = {}) {
    return { ...base, messages: [], system: ["static"], ...extra };
}
const file = readFileSync(new URL("../src/profile.json", import.meta.url));
test("closed profile, bounded templates, pinned bytes", () => {
    assert.ok(profile());
    assert.ok(validate(JSON.parse(file)));
    for (const changes of [
        { extra: 1 },
        { max_doses: 0 },
        { cooldown_ms: 1.2 },
        { version: 2 },
        { model: "flash" },
        { templates: ["x".repeat(500)] },
        { templates: ["${env:TOKEN}"] },
        { templates: ["() => exec()"] },
        { templates: ["/x/i"] },
        { templates: ["$(ls)"] },
        { templates: ["secret"] },
        { templates: [...profile().templates, "build"] },
        { templates: null },
    ])
        assert.equal(validate({ ...profile(), ...changes }), false);
    for (const bytes of [
        Buffer.concat([file, Buffer.from(" ")]),
        Buffer.alloc(5000),
        Buffer.from("{}"),
    ])
        assert.equal(profile(bytes), undefined);
});
test("setup gates and failure containment", async () => {
    for (const changes of [
        { mode: "off" },
        { mode: undefined },
        { mode: "other" },
        { role: "qa" },
        { role: "reviewer" },
        { model: "deepseek/deepseek-flash#default" },
        { model: "flash" },
        { model: undefined },
        { run: "" },
    ]) {
        let entered = false;
        await plugin.setup({
            options: { ...options, ...changes },
            app: { version: "2.5.1" },
            get rpc() {
                entered = true;
                throw Error();
            },
        });
        assert.equal(entered, false);
    }
    for (const version of ["2.5.1", "2.5.0", undefined])
        await plugin.setup({
            app: { version },
            options,
            rpc: {
                register() {
                    throw Error();
                },
            },
        });
});
const before = (tool, input) => ({ hook: "before", tool, input });
const after = (tool, message) => ({
    hook: "after",
    tool,
    status: "error",
    error: { message },
});
const edits = (oldString, newString) =>
    before("edit", { path: "secret", oldString, newString });
test("normalization preserves anchors, rejects ambiguous, unchanged and oversized edits", () => {
    assert.deepEqual(span("a\nb\nc", "a\nd\ne\nc"), { removed: 1, added: 2 });
    assert.equal(span("a\na", "a"), "ambiguous");
    assert.equal(span("x", "x"), undefined);
    assert.equal(span("x".repeat(8193), "x"), undefined);
    const g = engine(options, profile());
    g.context(context());
    const e = { ...base, ...edits("a\nb\nc", "a\nd\nc") };
    e.input.replaceAll = true;
    g.before(e);
    g.context(context());
    assert.equal(g.rows("a").at(-1).guard, "ambiguous");
    assert.equal(e.input.oldString, "a\nb\nc");
});
test("parallel lookups are already batched, stop retaining new sessions at the cap", () => {
    const g = engine(options, profile());
    g.context(context());
    for (let i = 0; i < 3; i++) {
        for (let j = 0; j < 2; j++)
            g.before({ ...base, tool: "read", input: { path: "secret" } });
        g.context(context());
    }
    assert.equal(g.rows("a").length, 2);
    for (let i = 0; i < 32; i++) g.context(context({ sessionID: String(i) }));
    assert.deepEqual(g.rows("31"), []);
    g.reset("a");
    g.context(context({ sessionID: "31" }));
    assert.equal(g.rows("31").length, 2);
});
const scenarios = {
    build: [],
    facts: [],
    shell: [before("shell", { command: "apply_patch <<EOF" })],
    overlap: [edits("fn foo() {\n  a();\n}", "fn foo() {\n  b();\n}")],
    ambiguous: [edits("line\nline", "line")],
    anchor: [after("edit", "oldString not found: secret")],
    partial: [after("write", "partial write: secret")],
    missing: [after("read", "ENOENT secret")],
    batch: Array(3).fill(before("read", { path: "secret" })),
    broad: [before("glob", { pattern: "**/*" })],
};
for (const mode of ["shadow", "enforce"])
    test(`${mode} keeps decisions and doses across agent and model switches`, () => {
        let now = 0;
        const p = profile(),
            g = engine({ ...options, mode }, p, () => now);
        const turn = (extra = {}) => {
            const c = context(extra);
            g.context(c);
            if (mode === "shadow") assert.deepEqual(c.messages, []);
            return c.messages.length;
        };
        const missing = () => g.after({ ...base, ...scenarios.missing[0] });
        turn();
        missing();
        turn();
        const previous = g.rows("a");
        assert.deepEqual(
            previous.map((r) => r.guard),
            ["build", "facts", "missing"],
        );
        for (const extra of [
            { agent: "plan" },
            { model: { ...base.model, id: "other" } },
        ]) {
            g.after({ ...base, ...scenarios.partial[0] });
            assert.equal(turn(extra), 0);
            assert.deepEqual(g.rows("a"), previous);
            g.after({ ...base, ...scenarios.anchor[0] });
            assert.equal(turn(), 0);
            missing();
            assert.equal(turn(), 0);
            assert.deepEqual(g.rows("a"), previous);
        }
        now = p.cooldown_ms;
        missing();
        turn();
        now *= 2;
        turn({ agent: "plan" });
        turn();
        missing();
        assert.equal(turn(), 0);
        assert.deepEqual(
            g.rows("a").map((r) => [r.seq, r.guard]),
            [
                [1, "build"],
                [2, "facts"],
                [3, "missing"],
                [4, "missing"],
            ],
        );
    });
for (const [guard, actions] of Object.entries(scenarios))
    test(guard + " fired, silent, shadow, cooldown and max doses", () => {
        for (const mode of ["shadow", "enforce"]) {
            let now = 0;
            const g = engine({ ...options, mode }, profile(), () => now);
            function turn(events, extra = {}) {
                for (const a of events) {
                    if (guard === "batch") g.context(context());
                    const input = structuredClone({ ...base, ...a });
                    g[a.hook](input);
                    assert.deepEqual(input, { ...base, ...a });
                }
                const c = context(extra);
                g.context(c);
                assert.deepEqual(c.system, ["static"]);
                assert.ok(!JSON.stringify(c).includes("secret"));
                if (mode === "shadow") assert.deepEqual(c.messages, []);
                return c.messages;
            }
            turn([], { agent: "plan" });
            assert.deepEqual(g.rows("a"), []);
            if (actions.length) {
                turn([]);
                turn([before("shell", { command: "git status" })]);
                assert.ok(!g.rows("a").some((x) => x.guard === guard));
            }
            const messages = turn(actions);
            assert.equal(messages.length, mode === "shadow" ? 0 : 1);
            const count = () =>
                g.rows("a").filter((r) => r.guard === guard).length;
            assert.equal(count(), 1);
            turn(actions);
            assert.equal(count(), 1);
            for (let i = 0; i < 5; i++) {
                now += profile().cooldown_ms;
                turn(actions);
            }
            assert.equal(count(), actions.length ? profile().max_doses : 1);
            for (const row of g.rows("a")) {
                assert.equal(
                    row.decision,
                    mode === "shadow" ? "wouldHaveFired" : "acted",
                );
                assert.deepEqual(Object.keys(row).sort(), [
                    "decision",
                    "guard",
                    "mode",
                    "seq",
                    "version",
                ]);
            }
        }
    });
test("session and model isolation, reset, invalid arguments and thrown hooks", () => {
    const g = engine(options, profile());
    for (const model of [
        null,
        { ...base.model, variant: "high" },
        { ...base.model, id: "other" },
        { ...base.model, providerID: "other" },
    ])
        g.context(context({ model }));
    assert.deepEqual(g.rows("a"), []);
    g.context(context());
    g.context(context({ sessionID: "b", agent: "ambient" }));
    g.before({
        ...base,
        tool: "shell",
        get input() {
            throw Error();
        },
    });
    g.before({ ...base, tool: "edit", input: {} });
    g.after(null);
    g.after({ ...base, ...scenarios.partial[0] });
    const b = context({ sessionID: "b", agent: "ambient" });
    g.context(b);
    assert.deepEqual(b.messages, []);
    const a = context();
    g.context(a);
    assert.equal(a.messages.length, 1);
    const next = context();
    g.context(next);
    assert.equal(next.messages.length, 0);
    g.reset("a");
    assert.deepEqual(g.rows("a"), []);
    assert.equal(g.rows("b").length, 2);
    const frozen = context({ messages: Object.freeze([]) });
    g.context(frozen);
    assert.deepEqual(g.rows("a"), []);
});

import { snapshot, scenarios, execute } from "./scenarios/index.mjs";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { engine } from "../src/guards/index.ts";
import { profile, digest } from "../src/profile.ts";
const p = profile();
assert.ok(p);
const hash = (v) =>
    createHash("sha256").update(JSON.stringify(v)).digest("hex").slice(0, 16);
console.log(process.version, digest, hash(snapshot));
const base = {
    sessionID: "trial",
    agent: "build",
    model: { id: "deepseek-flash", providerID: "deepseek", variant: "default" },
};
function trial(s, mode) {
    const files = { ...snapshot },
        history = [],
        calls = [],
        trace = [];
    let now = 0;
    const start = performance.now();
    const g =
        mode === "vanilla"
            ? null
            : engine(
                  { mode, model: p.model, run: "run", role: "programmer" },
                  p,
                  () => now,
              );
    function send() {
        const ctx = {
            ...base,
            messages: structuredClone(history),
            system: ["static-prefix"],
        };
        g?.context(ctx);
        calls.push(ctx);
    }
    send();
    for (const [tool, args] of s.steps) {
        const e = { ...base, tool, input: structuredClone(args) };
        g?.before(e);
        try {
            e.result = execute(files, tool, e.input);
            e.status = "completed";
        } catch (error) {
            e.status = "error";
            e.error = { message: error.message };
        }
        g?.after(e);
        trace.push(e.input);
        history.push(e);
        now += 1000;
        send();
    }
    const elapsed = (performance.now() - start) * 1000;
    const rows = g?.rows(base.sessionID) ?? [];
    const expected = [["build", "facts"], ...s.steps.map(([, , ids]) => ids)];
    assert.deepEqual(files, s.final);
    assert.deepEqual(
        trace,
        s.steps.map(([, args]) => args),
    );
    assert.deepEqual(
        rows.map((r) => r.guard),
        mode === "vanilla" ? [] : expected.flat(),
    );
    assert.ok(
        rows.every(
            (r) =>
                r.decision === (mode === "shadow" ? "wouldHaveFired" : "acted"),
        ),
    );
    let applied = 0,
        turns = 0,
        falseHints = 0;
    calls.forEach(({ messages, system }, i) => {
        assert.deepEqual(system, ["static-prefix"]);
        assert.deepEqual(messages.slice(0, i), history.slice(0, i));
        const extra = messages.slice(i);
        const count = extra[0]?.content[0].text.split("\n").length - 1 || 0;
        if (count) turns++;
        if (count !== 0 && count !== expected[i].length) falseHints++;
        assert.equal(count, mode === "enforce" ? expected[i].length : 0);
        applied += count;
    });
    assert.ok(!JSON.stringify(history).includes("Atrium guidance:"));
    return {
        elapsed,
        applied,
        turns,
        falseHints,
        decisions: rows.length,
        calls,
        state: hash(files),
    };
}
const modes = ["vanilla", "shadow", "enforce"];
for (const s of scenarios) {
    const data = { vanilla: [], shadow: [], enforce: [] };
    for (let i = 0; i < 100; i++) {
        for (let j = 0; j < 3; j++) {
            const m = modes[(i + j) % 3];
            data[m].push(trial(s, m));
        }
        assert.deepEqual(data.vanilla[i].calls, data.shadow[i].calls);
    }
    for (const m of modes) {
        const list = data[m];
        const times = list.map((x) => x.elapsed).sort((a, b) => a - b);
        const sum = (key) => list.reduce((v, r) => v + r[key], 0);
        console.log(
            s.name,
            m,
            list.length,
            sum("decisions"),
            sum("applied"),
            sum("turns"),
            sum("falseHints"),
            times[49].toFixed(1),
            times[94].toFixed(1),
            list[0].state,
        );
    }
}

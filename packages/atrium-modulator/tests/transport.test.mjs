import { test } from "node:test";
import assert from "node:assert/strict";
import plugin from "../src/index.ts";
const options = {
    mode: "enforce",
    role: "programmer",
    model: "deepseek/deepseek-flash",
    run: "run1",
};
async function setup(mode, fail = false) {
    const hooks = {};
    let rpc;
    const register = async (n, f) => {
        hooks[n] = f;
    };
    const stop = await plugin.setup({
        options: { ...options, mode },
        app: { version: "2.5.1" },
        rpc: {
            register: async (_, f) => {
                if (fail) throw Error();
                rpc = f;
            },
        },
        session: { hook: register },
        tool: { hook: register },
        event: { async *subscribe() {} },
    });
    return { hooks, rpc, stop };
}
for (const mode of ["shadow", "enforce"])
    test(mode + " private RPC scope, replay, failed intervention", async () => {
        const { hooks, rpc, stop } = await setup(mode);
        const event = {
            agent: "build",
            sessionID: "a",
            model: { id: "deepseek-flash", providerID: "deepseek" },
            messages: [],
            system: ["static"],
        };
        hooks.context(event);
        const snapshot = await rpc.decisions({ sessionID: "a" });
        assert.equal(snapshot.run, "run1");
        assert.equal(snapshot.sessionID, "a");
        assert.equal(snapshot.rows.length, 2);
        assert.deepEqual(await rpc.decisions({ sessionID: "a" }), snapshot);
        assert.deepEqual((await rpc.decisions({ sessionID: "b" })).rows, []);
        hooks["execute.after"]({
            ...event,
            tool: "read",
            status: "error",
            error: { message: "ENOENT secret" },
        });
        assert.equal((await rpc.decisions({ sessionID: "a" })).rows.length, 2);
        hooks.context({ ...event, messages: [] });
        const next = await rpc.decisions({ sessionID: "a" });
        assert.equal(next.rows[2].guard, "missing");
        assert.ok(!JSON.stringify(next).includes("secret"));
        stop();
        assert.deepEqual((await rpc.decisions({ sessionID: "a" })).rows, []);
    });
test("lost transport leaves context intervention available", async () => {
    const { hooks } = await setup("enforce", true);
    const c = {
        agent: "build",
        sessionID: "a",
        model: { id: "deepseek-flash", providerID: "deepseek" },
        messages: [],
    };
    hooks.context(c);
    assert.equal(c.messages.length, 1);
});
test("cleanup on session deletion, config load failure and exact pin", async () => {
    const hooks = {};
    let rpc;
    let release;
    const wait = new Promise((resolve) => {
        release = resolve;
    });
    const register = async (n, f) => {
        hooks[n] = f;
    };
    const ctx = {
        options,
        app: { version: "2.5.0" },
        rpc: {
            register: async (_, f) => {
                rpc = f;
            },
        },
        session: { hook: register },
        tool: { hook: register },
        event: {
            async *subscribe() {
                await wait;
                yield { data: { sessionID: "a" } };
            },
        },
    };
    await plugin.setup(ctx);
    assert.deepEqual(hooks, {});
    ctx.app.version = "2.5.1";
    await plugin.setup({
        ...ctx,
        tool: {
            hook() {
                throw Error();
            },
        },
    });
    assert.deepEqual(hooks, {});
    const stop = await plugin.setup(ctx);
    for (const sessionID of ["a", "b"])
        hooks.context({
            sessionID,
            agent: "build",
            model: { id: "deepseek-flash", providerID: "deepseek" },
            messages: [],
        });
    release();
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual((await rpc.decisions({ sessionID: "a" })).rows, []);
    assert.equal((await rpc.decisions({ sessionID: "b" })).rows.length, 2);
    stop();
});

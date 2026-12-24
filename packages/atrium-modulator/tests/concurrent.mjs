// Neither provider may answer its first request until both sessions are live.
import { fork } from "node:child_process";
import assert from "node:assert/strict";
import { once } from "node:events";

const runs = ["shadow", "enforce"].map((mode) => {
    const id =
        mode === "shadow"
            ? "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05"
            : "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e06";
    const child = fork(
        new URL("./probe.mjs", import.meta.url),
        [process.argv[2], mode, "--worker", id],
        {
            env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot },
            timeout: 100000,
        },
    );
    return {
        child,
        id,
        ready: once(child, "message"),
        done: once(child, "exit"),
    };
});
assert.notEqual(runs[0].id, runs[1].id);
try {
    await Promise.all(
        runs.map(async ({ ready, done }) => {
            const [message] = await Promise.race([ready, done]);
            assert.equal(message, "first-call");
        }),
    );
    for (const { child } of runs) child.send("continue");
} finally {
    for (const { child } of runs) if (child.connected) child.disconnect();
}
for (const [code] of await Promise.all(runs.map((r) => r.done)))
    assert.equal(code, 0);
console.log("PASS: concurrent shadow and enforce with separate runs");

// The login profile alone may resolve the rotating OAuth credential. Jobs get access only.
import test from "node:test";
import assert from "node:assert/strict";
import plugin from "../src/opencode/client/openai/login.mjs";

test("the login profile resolves the active ChatGPT account each time and never exports refresh data", async () => {
  let handler;
  let current;
  const connection = {
    active: async id => id === "openai" && current ? { type: "credential", id: "worker" } : undefined,
    resolve: async selected => {
      assert.equal(selected.id, "worker");
      return current;
    },
  };
  await plugin.setup({
    integration: { connection },
    rpc: { register: async (_, handlers) => { handler = handlers.access; } },
  });
  assert.deepEqual(await handler(), { state: "required" });
  current = { type: "key", key: "fixture" };
  assert.deepEqual(await handler(), { state: "required" });
  current = {
    type: "oauth", methodID: "chatgpt-headless", access: "first", refresh: "private",
    expires: 9876543210000, metadata: { accountID: "account", other: "private" },
  };
  assert.deepEqual(await handler(), {
    state: "ready", access: "first", expires: 9876543210000, account: "account", connection: "worker",
  });
  current.access = "rotated";
  assert.equal((await handler()).access, "rotated");
  connection.resolve = async () => { throw Error("Request failed: 401 private"); };
  assert.deepEqual(await handler(), { state: "required" });
  connection.resolve = async () => { throw Error("network timeout private"); };
  assert.deepEqual(await handler(), { state: "offline" });
});

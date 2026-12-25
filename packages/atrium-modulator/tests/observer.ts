import { appendFileSync } from "node:fs";
const mark = (what: string, fields = {}) =>
  appendFileSync(
    process.env.TRACE!,
    JSON.stringify({ what, ...fields }) + "\n",
  );
export default {
  id: "atrium-observer",
  async setup(c: any) {
    mark("setup", { version: c.app.version });
    const ac = new AbortController();
    void (async () => {
      for await (const e of c.event.subscribe({ signal: ac.signal }))
        mark("event", { type: e.type });
    })().catch(() => {});
    await c.agent.transform((ed: any) => {
      if (ed.get("build")) mark("build");
    });
    await c.session.hook("prompt", (e: any) =>
      mark("prompt", { id: e.sessionID }),
    );
    let i = 0;
    await c.session.hook("context", (e: any) => {
      mark("context", {
        id: e.sessionID,
        agent: e.agent,
        model: e.model,
        keys: Object.keys(e.messages[0]),
        tools: Object.keys(e.tools),
      });
      if (!i++)
        e.messages.push({
          role: "user",
          content: [{ type: "text", text: "probe-only" }],
        });
    });
    for (const name of ["execute.before", "execute.after"])
      await c.tool.hook(name, (e: any) => {
        mark(name, {
          keys: Object.keys(e),
          tool: e.tool,
          status: e.status,
          id: e.sessionID,
        });
      });
    const schema = { type: "object" };
    await c.rpc.register(
      {
        id: "atrium-modulator",
        methods: { decisions: { input: schema, output: schema } },
        events: {},
      },
      { decisions: async () => ({ version: 1, count: i }) },
    );
    return () => ac.abort();
  },
};

import { profile } from "./profile.ts";
import { engine, type Options } from "./guards/index.ts";
import { contract } from "./telemetry.ts";

type Context = {
  options: Options;
  app: { version: string };
  session: { hook: Function };
  tool: { hook: Function };
  rpc: { register: Function };
  event: {
    subscribe: (o: object) => AsyncIterable<{ data: { sessionID: string } }>;
  };
};
export default {
  id: "atrium-modulator",
  async setup(c: Context) {
    try {
      const o = c.options;
      if (
        c.app.version !== "2.5.1" ||
        o.role !== "programmer" ||
        o.model !== "deepseek/deepseek-flash" ||
        !["shadow", "enforce"].includes(o.mode) ||
        typeof o.run !== "string" ||
        !/^[a-zA-Z0-9_-]{1,64}$/.test(o.run)
      )
        return;
      const p = profile();
      if (!p) return;
      const g = engine(o, p);
      const abort = new AbortController();
      await c.tool.hook("execute.before", g.before);
      await c.tool.hook("execute.after", g.after);
      await c.session.hook("context", g.context);
      try {
        await c.rpc.register(contract, {
          decisions: async ({ sessionID }: { sessionID: string }) => ({
            sessionID,
            run: o.run,
            rows: g.rows(sessionID),
          }),
        });
      } catch {
        /* Optional telemetry. */
      }
      void (async () => {
        for await (const event of c.event.subscribe({
          signal: abort.signal,
          types: ["session.deleted"],
        }))
          g.reset(event.data.sessionID);
      })().catch(() => {});
      return () => {
        abort.abort();
        g.clear();
      };
    } catch {
      /* Stay inert on setup failure. */
    }
  },
};

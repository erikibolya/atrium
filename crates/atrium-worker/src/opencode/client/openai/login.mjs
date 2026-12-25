// Installed only in the worker's private, session-free OpenCode process.
// OpenCode owns the refresh lock, token rotation and the durable credential.
const object = { type: "object" };
export default {
  id: "atrium-login",
  async setup({ integration, rpc }) {
    await rpc.register({
      id: "atrium-login",
      methods: { access: { input: object, output: object } },
      events: {},
    }, {
      async access() {
        try {
          const connection = await integration.connection.active("openai");
          if (connection?.type !== "credential" || !connection.id) return { state: "required" };
          const value = await integration.connection.resolve(connection);
          if (value?.type !== "oauth" || value.methodID !== "chatgpt-headless" ||
              !value.refresh || !value.access) return { state: "required" };
          return {
            state: "ready", access: value.access, expires: value.expires,
            account: value.metadata?.accountID ?? null, connection: connection.id,
          };
        } catch (error) {
          // Never send provider diagnostics or refresh material over RPC.
          for (let i = 0; i < 4 && error; i++, error = error.cause) {
            if (/Request failed: (400|401|403)\b|invalid_grant/.test(error.message)) {
              return { state: "required" };
            }
          }
          return { state: "offline" };
        }
      },
    });
  },
};

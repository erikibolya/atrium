// Offline device issuer for the real OpenCode binary. Never contacts OpenAI.
export default {
  id: "fixture-issuer",
  async setup({ integration }) {
    let rotations = 0;
    await integration.transform(editor => editor.method.update({
      integrationID: "openai",
      method: { type: "oauth", id: "chatgpt-headless", label: "Offline fixture" },
      authorize: async () => ({
        mode: "auto", url: "https://auth.openai.com/codex/device", instructions: "Enter code: ABCD-1234",
        callback: Promise.resolve({
          type: "oauth", methodID: "chatgpt-headless", access: "expired", refresh: "initial", expires: 1,
        }),
      }),
      refresh: async value => {
        if (value.refresh === "revoked") throw Error("Request failed: 401");
        if (value.refresh === "retry") throw Error("Request failed: 503");
        if (value.refresh !== "initial" || ++rotations !== 1) throw Error("duplicate refresh");
        return { ...value, access: "renewed", refresh: "private", expires: Date.now() + 3600000 };
      },
    }));
  },
};

import { definePlugin } from "../../../plugins/sdk/phi-plugin.mjs";

function masked(value) {
  const text = String(value ?? "");
  return text.length <= 4 ? "••••" : `••••${text.slice(-4)}`;
}

definePlugin({
  tools: {
    async demo_whoami({ connection }) {
      const token = connection?.fields?.token;
      return {
        content: JSON.stringify(
          {
            account: connection?.account ?? "unknown",
            connectionId: connection?.id ?? null,
            token: masked(token),
          },
          null,
          2,
        ),
      };
    },
  },
  connectors: {
    async test({ connection }) {
      const token = connection?.fields?.token;
      return token
        ? { ok: true, message: `Token ${masked(token)} is present` }
        : { ok: false, message: "No token was supplied" };
    },
    async revoke() {
      return { ok: true };
    },
  },
});

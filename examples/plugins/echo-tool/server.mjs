import { definePlugin } from "../../../plugins/sdk/phi-plugin.mjs";

definePlugin({
  tools: {
    async echo({ input, progress, context }) {
      progress("reading", 0.2);
      const text = String(input.text ?? "");
      progress("echoing", 0.8);
      return {
        content: JSON.stringify(
          {
            text,
            length: text.length,
            sessionId: context.sessionId,
            runId: context.runId,
          },
          null,
          2,
        ),
      };
    },
  },
});

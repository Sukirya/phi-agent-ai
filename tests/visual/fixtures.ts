// Visual-fixture data for the harness. Shapes come from the generated DTOs, so
// a backend type change surfaces here at typecheck time. Content covers the
// surfaces that need visual verification: empty chat, a rich transcript,
// provider list, provider editor with the model fetch sheet, and settings.

import type {
  ArtifactPreview,
  Bootstrap,
  ContextUsageView,
  MessageView,
  ModelSpec,
  PendingApprovalView,
  ProviderView,
  RunView,
  SessionDetail,
  SessionSummary,
  SessionView,
} from "../../src/generated";

export interface Fixtures {
  bootstrap: Bootstrap;
  session(id: string): SessionDetail;
  providers(gateway: string): ProviderView[];
  previewModels(providerId: string): string[];
  describeModels(modelIds: string[]): ModelSpec[];
  artifact(path: string): ArtifactPreview;
}

const MINUTE = 60_000;
const now = Date.now();
const iso = (minutesAgo: number) => new Date(now - minutesAgo * MINUTE).toISOString();

const startOfToday = new Date();
startOfToday.setHours(0, 0, 0, 0);
const day = (offset: number) =>
  new Date(startOfToday.getTime() + offset * 86_400_000 + 10 * 3_600_000).toISOString();

const MODEL_CATALOG: Record<string, { name: string; contextWindow: number }> = {
  "claude-fable-5-2": { name: "Claude Fable 5.2", contextWindow: 200_000 },
  "claude-sonnet-5-5": { name: "Claude Sonnet 5.5", contextWindow: 200_000 },
  "claude-opus-5-5": { name: "Claude Opus 5.5", contextWindow: 200_000 },
  "claude-haiku-5-5": { name: "Claude Haiku 5.5", contextWindow: 200_000 },
  "claude-opus-4-9": { name: "Claude Opus 4.9", contextWindow: 200_000 },
  "gpt-6.5-luna": { name: "GPT-6.5 Luna", contextWindow: 400_000 },
  "gpt-6.5": { name: "GPT-6.5", contextWindow: 400_000 },
};

function model(id: string, name: string, contextWindow: number): ModelSpec {
  return {
    id,
    name,
    description: "",
    tags: [],
    contextWindow,
    maxOutputTokens: 8192,
    scale: 4,
    temperature: null,
    enabled: true,
    source: "catalog",
  };
}

function describe(ids: string[]): ModelSpec[] {
  return ids.map((id) => {
    const entry = MODEL_CATALOG[id];
    return entry ? model(id, entry.name, entry.contextWindow) : model(id, id, 128_000);
  });
}

const PREVIEW_IDS = [
  "claude-fable-5-2",
  "claude-sonnet-5-5",
  "claude-opus-5-5",
  "claude-haiku-5-5",
  "claude-opus-4-9",
];

const anthropic = provider({
  id: "prov-anthropic",
  name: "Anthropic",
  active: true,
  models: describe(["claude-fable-5-2", "claude-sonnet-5-5", "claude-haiku-5-5"]),
  websiteUrl: "https://anthropic.com",
  notes: "Primary chat gateway",
});

const openai = provider({
  id: "prov-openai",
  name: "OpenAI",
  protocol: "openai_chat",
  baseUrl: "https://api.openai.com/v1",
  models: describe(["gpt-6.5-luna", "gpt-6.5"]),
  hasKey: false,
  keyHint: undefined,
  auth: "bearer",
  sortIndex: 1,
});

function provider(
  input: Partial<ProviderView> & Pick<ProviderView, "id" | "name" | "models">,
): ProviderView {
  return {
    protocol: "anthropic_messages",
    baseUrl: "https://api.anthropic.com/v1",
    model: input.models[0]?.id ?? "",
    modelMap: {},
    headers: {},
    enabled: true,
    active: false,
    hasKey: true,
    keyHint: "sk-…9f2a",
    auth: "x-api-key",
    sortIndex: 0,
    createdAt: day(-60),
    updatedAt: day(-2),
    ...input,
  };
}

const sessions: SessionSummary[] = [
  {
    id: "s-transcript",
    title: "Refactor the settings shell",
    createdAt: day(0),
    updatedAt: iso(4),
    messageCount: 8,
    lastRunState: "Succeeded",
  },
  {
    id: "s-empty",
    title: "New chat",
    createdAt: day(0),
    updatedAt: iso(90),
    messageCount: 0,
    lastRunState: null,
  },
  {
    id: "s-approval",
    title: "Deploy the staging build",
    createdAt: day(-1),
    updatedAt: day(-1),
    messageCount: 12,
    lastRunState: "WaitingApproval",
  },
  {
    id: "s-roadmap",
    title: "Draft the v1 roadmap",
    createdAt: day(-3),
    updatedAt: day(-3),
    messageCount: 21,
    lastRunState: "Failed",
  },
  {
    id: "s-memory",
    title: "Memory maintenance notes",
    createdAt: day(-12),
    updatedAt: day(-12),
    messageCount: 7,
    lastRunState: "Succeeded",
  },
  {
    id: "s-old",
    title: "Provider migration checklist",
    createdAt: day(-45),
    updatedAt: day(-45),
    messageCount: 31,
    lastRunState: "Aborted",
  },
];

const inlineUi = [
  "I turned the audit into a compact summary:",
  "",
  "```html",
  '<div class="ui-card" data-pad="4" data-gap="3">',
  '  <div class="ui-row" data-justify="between">',
  '    <span class="ui-badge" data-tone="accent">Audit</span>',
  '    <span class="ui-muted">3 findings</span>',
  "  </div>",
  '  <div class="ui-metrics">',
  '    <div class="ui-metric"><span class="ui-num">12</span><span class="ui-muted">Dead exports</span></div>',
  '    <div class="ui-metric"><span class="ui-num">581</span><span class="ui-muted">Lines removed</span></div>',
  '    <div class="ui-metric"><span class="ui-num">109</span><span class="ui-muted">Tests green</span></div>',
  "  </div>",
  "</div>",
  "```",
].join("\n");

const messages: MessageView[] = [
  {
    id: "m1",
    turnId: "t1",
    role: "user",
    ts: iso(42),
    blocks: [{ type: "text", text: "Audit the provider settings and remove dead code." }],
  },
  {
    id: "m2",
    turnId: "t1",
    role: "assistant",
    ts: iso(41),
    blocks: [
      {
        type: "thinking",
        thinking: "Inspect the provider editor and the shared settings schema first.",
        signature: "",
      },
      {
        type: "tool_use",
        id: "tu1",
        name: "Read",
        input: { file_path: "src/scenes/settings/ProviderEditor.tsx" },
      },
    ],
  },
  {
    id: "m3",
    turnId: "t1",
    role: "user",
    ts: iso(40),
    blocks: [
      {
        type: "tool_result",
        tool_use_id: "tu1",
        content:
          "export function ProviderEditor(props: ProviderEditorProps) {\n  const chat = useChat();\n  // ~640 lines of form state, validation and persistence\n}",
        is_error: false,
      },
    ],
  },
  {
    id: "m4",
    turnId: "t1",
    role: "assistant",
    ts: iso(39),
    blocks: [
      {
        type: "text",
        text: [
          "## Findings",
          "",
          "The editor repeats the **load / apply / save** scaffold in three role pages, and two helpers are dead:",
          "",
          "- `formatWindow` has no consumer",
          "- `settingsSection` is test-only",
          "",
          "```ts",
          "const saved = await saveProvider(gateway(), draftInput());",
          "```",
          "",
          "| Area | Change |",
          "| --- | --- |",
          "| i18n | Stable message ids |",
          "| Settings | Shared draft hook |",
          "| Transcript | Row model cleanup |",
        ].join("\n"),
      },
    ],
  },
  {
    id: "m5",
    turnId: "t1",
    role: "assistant",
    ts: iso(38),
    blocks: [{ type: "text", text: inlineUi }],
  },
  {
    id: "m6",
    turnId: "t1",
    role: "assistant",
    ts: iso(37),
    blocks: [
      {
        type: "tool_use",
        id: "tu2",
        name: "ArtifactPublish",
        input: { path: "reports/settings-audit.md", title: "Settings audit" },
      },
    ],
  },
  {
    id: "m7",
    turnId: "t1",
    role: "user",
    ts: iso(36),
    blocks: [
      {
        type: "tool_result",
        tool_use_id: "tu2",
        content: JSON.stringify({
          title: "Settings audit",
          path: "reports/settings-audit.md",
          name: "settings-audit.md",
          mime: "text/markdown",
          kind: "markdown",
          bytes: 18_342,
          description: "Static review of the settings shell",
        }),
        is_error: false,
      },
    ],
  },
  {
    id: "m8",
    turnId: "t1",
    role: "assistant",
    ts: iso(35),
    blocks: [
      {
        type: "text",
        text: "The full report is attached. The next step is the shared role-editor scaffold; I kept the credentials write-only.",
      },
    ],
  },
];

const run: RunView = {
  id: "run-1",
  turnId: "t1",
  state: "Succeeded",
  steps: 6,
  inputTokens: 18_234,
  outputTokens: 2_921,
  cacheReadTokens: 12_000,
  cacheWriteTokens: 0,
  pendingApprovalId: null,
  error: null,
  stopConfirmation: null,
  startedAt: iso(43),
  updatedAt: iso(35),
  threadId: "main",
};

const contextUsage: ContextUsageView = {
  contextWindow: 200_000,
  usedTokens: 45_210,
  systemChars: 8_400,
  toolsChars: 19_600,
  historyChars: 31_500,
  turns: 3,
  steps: 8,
  totalTokens: 61_120,
  averageTps: 42.6,
  cacheHit: 0.68,
};

const transcript: SessionView = {
  id: "s-transcript",
  ownerNodeId: "node-local-01",
  title: "Refactor the settings shell",
  createdAt: day(0),
  updatedAt: iso(4),
  messages,
  runs: [run],
  agents: [],
  contextUsage,
};

const emptySession: SessionView = {
  id: "s-empty",
  ownerNodeId: "node-local-01",
  title: "New chat",
  createdAt: day(0),
  updatedAt: iso(90),
  messages: [],
  runs: [],
  agents: [],
  contextUsage: null,
};

/** Four rows per part, enough to cross the 80-row virtualization threshold. */
function longMessages(): MessageView[] {
  const out: MessageView[] = [];
  for (let i = 0; i < 30; i += 1) {
    const turn = `turn-long-${i}`;
    out.push({
      id: `long-user-${i}`,
      turnId: turn,
      role: "user",
      ts: iso(900 - i * 4),
      blocks: [{ type: "text", text: `Check part ${i} of the transcript.` }],
    });
    out.push({
      id: `long-think-${i}`,
      turnId: turn,
      role: "assistant",
      ts: iso(900 - i * 4 - 1),
      blocks: [
        { type: "thinking", thinking: "Read the file before answering.", signature: "" },
        {
          type: "tool_use",
          id: `long-tool-${i}`,
          name: "Read",
          input: { file_path: `src/part-${i}.ts` },
        },
      ],
    });
    out.push({
      id: `long-result-${i}`,
      turnId: turn,
      role: "user",
      ts: iso(900 - i * 4 - 2),
      blocks: [
        {
          type: "tool_result",
          tool_use_id: `long-tool-${i}`,
          content: `export const part${i} = ${i};`,
          is_error: false,
        },
      ],
    });
    out.push({
      id: `long-text-${i}`,
      turnId: turn,
      role: "assistant",
      ts: iso(900 - i * 4 - 3),
      blocks: [
        {
          type: "text",
          text: `Part ${i} is fine.\n\n| Key | Value |\n| --- | --- |\n| part | ${i} |`,
        },
      ],
    });
  }
  return out;
}

const longSession: SessionView = {
  ...transcript,
  id: "s-long",
  title: "Long transcript",
  messages: longMessages(),
};

const approval: PendingApprovalView = {
  id: "approval-1",
  sessionId: "s-transcript",
  runId: "run-1",
  invocationId: "tu3",
  toolId: "Bash",
  argsPreview: { command: "git push --force-with-lease origin main" },
  actionDigest: "sha256:7f4c2b9d41e8c0a3f6d5b2e9c8a17d4e",
  risk: "Force-pushes the current branch to origin/main.",
  riskLevel: "high",
  requestedAt: iso(2),
  expiresAt: new Date(now + 8 * MINUTE).toISOString(),
};

function summary(id: string): SessionSummary {
  return (
    sessions.find((session) => session.id === id) ?? {
      id,
      title: "Chat",
      createdAt: day(0),
      updatedAt: day(0),
      messageCount: 0,
      lastRunState: null,
    }
  );
}

export function createFixtures(params: URLSearchParams): Fixtures {
  const theme = params.get("theme") === "dark" ? "dark" : "light";
  const language = params.get("lang") === "zh-CN" ? "zh-CN" : "en";
  const scenario = params.get("scenario") ?? "transcript";
  const startEmpty = scenario === "empty";
  const long = scenario === "long";
  // Live-run states for visual verification: `pending` waits on the model,
  // `running` has a tool call still executing.
  const live = scenario === "pending" || scenario === "running";
  const liveTranscript: SessionView = live
    ? {
        ...transcript,
        runs: [{ ...run, state: "Running", updatedAt: iso(0) }],
        messages:
          scenario === "running"
            ? [
                ...messages,
                {
                  id: "m9",
                  turnId: "t1",
                  role: "assistant",
                  ts: iso(0),
                  blocks: [
                    {
                      type: "tool_use",
                      id: "tu3",
                      name: "Bash",
                      input: { command: "npm test" },
                    },
                  ],
                },
              ]
            : messages,
      }
    : transcript;
  const lastSessionId = startEmpty ? "s-empty" : long ? "s-long" : "s-transcript";

  const bootstrap: Bootstrap = {
    nodeId: "node-local-01",
    mode: "Normal",
    modeReason: "",
    model: {
      provider: anthropic.name,
      model: "claude-fable-5-2",
      configured: true,
      providerId: anthropic.id,
      protocol: "anthropic_messages",
      baseUrl: anthropic.baseUrl,
      hasKey: true,
      contextWindow: 200_000,
    },
    workspace: "C:\\work\\phi-agent",
    sessions,
    lastSessionId,
    providers: [anthropic, openai],
    activeProviderId: anthropic.id,
    language,
    plugins: [],
    connectors: [],
    pluginUi: [],
    skills: [],
    preferences: {
      theme,
      sendKey: "enter",
      approvalMode: "standard",
      androidBackgroundEnabled: false,
    },
    dataDir: "C:\\Users\\Administrator\\.phi",
    version: "0.1.0",
    platform: "windows",
  };

  const byGateway: Record<string, ProviderView[]> = {
    main: [anthropic, openai],
  };

  return {
    bootstrap,
    session(id: string): SessionDetail {
      const session =
        id === "s-empty"
          ? emptySession
          : id === "s-transcript"
            ? liveTranscript
            : id === "s-long"
              ? longSession
              : null;
      if (session)
        return {
          session,
          pendingApprovals: id === "s-transcript" && !live ? [approval] : [],
        };
      return {
        session: {
          ...emptySession,
          id,
          title: summary(id).title,
          updatedAt: summary(id).updatedAt,
        },
        pendingApprovals: [],
      };
    },
    providers: (gateway) => byGateway[gateway] ?? [],
    previewModels: () => PREVIEW_IDS,
    describeModels: (modelIds) => describe(modelIds),
    artifact(path: string): ArtifactPreview {
      const name = path.split(/[\\/]/).pop() ?? path;
      const html = path.toLowerCase().endsWith(".html");
      const content = html ? ARTIFACT_HTML : ARTIFACT_MARKDOWN;
      return {
        path,
        absolutePath: `C:\\work\\phi-agent\\${path.replace(/\//g, "\\")}`,
        name,
        mime: html ? "text/html" : "text/markdown",
        kind: html ? "html" : "markdown",
        bytes: content.length,
        content,
        truncated: false,
      };
    },
  };
}

const ARTIFACT_MARKDOWN = [
  "# Settings audit",
  "",
  "The editor repeats the load, apply and save scaffold in three places.",
  "",
  "| Area | Change |",
  "| --- | --- |",
  "| i18n | Stable message ids |",
  "| Settings | Shared draft hook |",
  "| Transcript | Row model cleanup |",
].join("\n");

const ARTIFACT_HTML = [
  "<!doctype html><html><head>",
  "<style>",
  "  body { font-family: system-ui, sans-serif; padding: 24px; }",
  "  .hero { padding: 20px; border-radius: 14px; background: linear-gradient(135deg, #eef3ff, #fff); }",
  "  h1 { margin: 0 0 8px; font-size: 20px; }",
  "</style>",
  "</head><body>",
  '<div class="hero"><h1>Settings audit</h1><p>Head styles must reach the sandbox.</p></div>',
  "</body></html>",
].join("\n");

# Working on phi-agent

This file is for coding agents and contributors. It records the rules that are
easy to violate by accident.

## Non-negotiable rules

1. **Source code is English.** Identifiers, comments, log keys and commit
   messages are English. Do not introduce Chinese string literals in Rust,
   TypeScript or tests.
2. **Every human-visible string goes through i18n.** In Rust use
   `phi_i18n::t("English message")` or
   `phi_i18n::t_args("Hello {name}", &[("name", name)])` (a crate may
   `use phi_i18n as i18n;`). The English text is the message id;
   `src-tauri/crates/phi-i18n/src/lib.rs` is the Rust translation catalog.
   Add the Chinese translation there when you add a message. The desktop UI
   uses stable dotted message ids: English and Chinese live side by side in
   `src/i18n/catalog.ts` (`id: [English, Chinese]`), and `t(key, args)` /
   `tPlural(key, count, args)` are typed by that catalog, so a missing, extra
   or misspelled key fails typecheck. Schema and status tables store
   `MessageKey`s, never raw copy. Chinese text appears only in
   `src/i18n/catalog.ts`; the i18n test enforces catalog completeness and that
   rule. Later UI work must follow the same design.
3. **Headless mode is mandatory.** Every shared feature must be usable and
   tested without the desktop UI. `phi-headless` is the reference shell:
   `cargo run -p phi-headless -- <command>`.
   A feature is not done until it has been exercised through headless mode or
   through an integration test that composes the same `Node`.
4. **Do not force a local build.** Some development machines only have a
   partial Rust toolchain (for example, no MSVC linker). Do not spend time
   fighting the local linker. Push a branch and read GitHub Actions with `gh`:

   ```bash
   gh run list --branch <branch> --limit 5
   gh run watch <run-id>
   gh run view <run-id> --log-failed
   ```

   `cargo fmt` is safe locally. `cargo check`/`cargo test` may not be.
5. **README is user-facing only.** `README.md` and `README.zh-CN.md` describe
   what a person can do and experience: capabilities, safety promises,
   requirements, quick start, FAQ and roadmap. Keep the two language versions
   in sync, and make every claim true for the shipped desktop UI. Do not put
   architecture, plugin/slot/kernel internals, headless CLI usage, wire
   protocols, environment variables, data paths, exit codes or CI details in
   the READMEs; those belong here or in `docs/`.
6. **Scope additions are recorded in `docs/`.** Anything we add that the
   original design did not have — a UI surface, protocol, command or product
   capability — goes into `docs/` as a written record: append a section to
   `docs/80-roadmap/scope-additions.md`, or start a new numbered file when the
   area is large enough to stand alone, and register new files in
   `docs/README.md`. Removal or replacement is recorded too, with the reason
   and the successor. Do not grow README or this file with those lists; keep
   them pointing at the docs. The Intelligent UI experiment and its removal
   live in `docs/80-roadmap/scope-additions.md`.

## Layout

The Rust code is a workspace under `src-tauri/`. Crates exist to enforce the
dependency direction at compile time:

- `crates/phi-kernel/` — mechanisms only (event bus, lifecycle, registry,
  mechanism ports, atomic file replacement). No domain vocabulary.
- `crates/phi-domain/` — domain model and cross-shell DTOs: messages, events,
  session read models, provider profiles, stream events, extension-slots.
- `crates/phi-plugins/` — every built-in implementation, grouped by bounded
  context: `gateway/` (providers, protocols, catalog), `runtime/` (loop, policy,
  approvals, context, subagent), `session/`, `tools/`, `memory/`, `auxiliary/`
  (image, decision, roles), `web/` (WebSearch / WebFetch) and `extensions/`
  (plugin host, sidecar, skills, connectors). `adapters/` holds filesystem
  journal/blob/config, SQLite memory, system clock/ids, sinks, locks and
  control files.
- `crates/phi-i18n/` — language selection and the translation catalog.
- `crates/phi-node/` — shell-independent composition. Desktop and headless
  both call `compose` and use the same `Node`.
- `crates/phi-attach/` — attach transport and pairing for a long-running
  node: TLS WebSocket server/client, Ed25519 node and device identities,
  single-use connection links, command idempotency and event replay. It is a
  shell layer around `phi-node`; no Tauri type appears here.
- `crates/phi-headless/` — headless shell. Durable events and live model deltas
  are JSONL on stdout; logs and summaries are on stderr. `serve` keeps a
  writable node running with the attach endpoint; `attach` is the reference
  client.
- `src-tauri/src/` — desktop shell only (Tauri commands, sinks, entry point).
  No Tauri type may appear outside this crate.
- `src-tauri/resources/plugins/` — built-in plugin packages compiled into the
  binary. They use the same manifest and sidecar ABI as third-party packages.
- `plugins/sdk/` — TypeScript SDK for sidecar plugins.
- `examples/plugins/` — the six reference packages (skill, hook, tool,
  connector, UI, full combination).
- `src/` — SolidJS desktop UI.

### UI foundation (UI v2 & rya-ui)

The frontend consumes pinned npm releases of the standalone `rya-ui` library
(`@rya-ui/styles` and `@rya-ui/solid`, currently `0.2.0`). Its repository is
`Sukirya/rya-ui`; `./rya-ui` is an optional, independent development checkout,
not an application dependency. Do not add `file:` dependencies, application
workspace overrides or TypeScript paths into that checkout. Publish library
changes there, then update the application's package versions and lockfile.
The new API intentionally does not support the retired experimental releases.

`@rya-ui/styles` provides the four-axis CSS tokens (`data-theme`, `data-input`,
`data-frame`, `data-motion`), base reset and primitive stylesheets;
`@rya-ui/solid` provides the Solid primitives (`RyaProvider`, `Button`,
`IconButton`, `Switch`, `TextField`, `Textarea`, `Segmented`, `createOverlay`,
`Overlay`, `Sheet`, `Menu`, `Choice`, `ListGroup`, `NavRow`, `ChoiceRow`,
`SwitchRow`, `FieldRow`, `InfoRow`, `confirmDialog`, `ConfirmHost`, `toast`,
`ToastHost`, `Spinner`).

`src/app/env.ts` owns the four presentation signals (`frame`, `input`, `motion`,
`scheme`) and host `capabilities`; `src/app/nav.ts` owns the single typed page
stack and unified `back()` path; `src/frames/` projects the stack into
`SplitFrame` (`>= 760px`) or `StackFrame` (`< 760px`). App CSS layers cleanly
above `@rya-ui/styles` (`@layer reset, tokens, base, ui, frame, scene;`), and
`src/styles/base.css` holds the app-specific chart palette tokens.

`AppShell` owns one scene per immutable navigation entry and the permanent
chat scene. Frames place these existing scenes; changing layout must not
remount editors or their leave guards. `GeneralSection` also serves as the
stack settings index. Session resources and composer drafts are keyed by
session identity; durable message IDs complete stream handoffs. Regression
coverage and bounded rendering rules are recorded in
`docs/70-quality/frontend-cleanup-2026-12-06.md`.

The dependency direction is enforced where it matters: `phi-kernel` is a leaf;
`phi-domain` depends only on `phi-i18n`; `phi-plugins` depends on the
domain/kernel set; `phi-node` composes everything; shells only talk to
`phi-node`. Never add a dependency from a lower crate to a higher one, and
never let a Tauri type leave `src-tauri/src/`.

## Android shell

The Android build lives in `src-tauri/gen/android/` and reuses the same
`src-tauri/src/lib.rs` entry point.

- **TLS verification.** reqwest uses rustls on Android, which hands server
  certificates to `rustls-platform-verifier`. Its JVM component must be in the
  APK (`org.rustls:rustls-platform-verifier` in `app/build.gradle.kts`, with the
  version read from `Cargo.lock` by the root build script) and it must be
  initialized with the app's VM and context before the first HTTPS request
  (`src-tauri/src/android.rs`, called from `run()`). Without either half the
  verifier panics, and release builds abort on panic. The release build keeps
  the component through `proguard-rules.pro`.
- **Release signing.** `app/build.gradle.kts` reads `keystore.properties`
  (gitignored) with `keyAlias`, `keyPassword`, `storeFile`, `storePassword` and
  an optional `storeType` (AGP's default applies when it is omitted). Without
  the file, local release builds fail instead of silently using a debug key.
  `ANDROID_VERSION_CODE` pins a build's increasing version code; otherwise it
  defaults to UTC epoch minutes. CI pins one value for APK and AAB.
  The keystore and its properties file are local credentials: back
  them up, because losing the key blocks updates to installed apps.

## Headless workflow

```bash
# One-shot run (a provider must be configured first; without one the run fails honestly)
phi-headless --data-dir .phi --workspace . run --message "list the workspace"

# Pick a provider and a language
phi-headless --lang zh-CN run --provider prov_xxx --message "hello"
```

Exit codes: `0` success, `3` aborted, `4` failed, `5` awaiting
reconciliation, `2` usage/configuration error.

Only one writable node may use a data directory at a time; `compose` takes an
exclusive lock (`<data-dir>/phi.lock`). Read-only commands (`sessions show`,
`status`, provider reads) project the journal without locking. `approve` and
`cancel` hand a command file to the running process through
`<data-dir>/control/`, because a separate CLI invocation cannot reach another
process's memory.

Model access is split into three isolated gateways, each with its own durable
provider file and its own active provider: the main gateway
(`<data-dir>/providers.json`, chat models and auxiliary roles), the image
gateway (`<data-dir>/image-providers.json`) and the decision gateway
(`<data-dir>/decision-providers.json`). A provider id from one gateway never
resolves in another. Credentials are references (`env:NAME`, `literal:VALUE`,
`keychain:NAME`). Read APIs only ever return a redacted hint. The keychain
adapter is not implemented yet and fails honestly.

## Attach (server node and devices)

`phi-headless serve` keeps a writable node running and exposes the attach
endpoint; `phi-headless attach …` is the reference client. The wire contract,
persistence layout, security model and v1 limits are specified in
`docs/50-distributed/attach-protocol.md`; keep that file and the protocol
types in `phi-attach/src/protocol.rs` in step.

```bash
# Server node: loopback by default, --lan to bind 0.0.0.0
phi-headless --data-dir /srv/phi serve --lan

# Mint a single-use connection link from the server machine
phi-headless --data-dir /srv/phi attach invite --label "My phone"

# Client: pair once, then query/control/subscribe
phi-headless --data-dir ~/.phi-client attach pair --link phi1.…
phi-headless --data-dir ~/.phi-client attach sessions
phi-headless --data-dir ~/.phi-client attach watch <session-id> --once
```

- Identity is an Ed25519 key on each side. Pairing links are single-use,
  expire (default 10 minutes), and carry candidate addresses plus the node's
  public key and TLS certificate fingerprint. The node stores only the
  secret's SHA-256. Every later connection signs a fresh nonce; there are no
  long-lived bearer tokens.
- Every connection is TLS, including loopback. The client pins the
  certificate fingerprint from the link; regenerating the node certificate
  requires re-pairing.
- Paired devices have role `control` or `view`; the device list shows
  fingerprints, last-seen time and online state, and revoking closes live
  connections immediately.
- Commands carry a `commandId` (persistent idempotency, 7-day/2000-entry
  window) and `expiresAt` (expired commands are rejected). A duplicate id
  returns the stored result; it never executes twice.
- Event subscriptions replay `seq > cursor` up to a high-water mark and then
  stream live events; model deltas are transient and routed to subscribers of
  the owning session.
- `attach invite` runs on the server machine and uses `--data-dir` as the
  server's data directory; all other `attach` commands use it as the client's
  identity and pin store.
- The desktop/mobile frontends do not speak this protocol yet; a frontend
  adapter is a separate task and must use the same typed frames.

## Model gateway

The main gateway covers chat and text auxiliary roles. Image generation and
typed decisions use their own gateways: separate provider stores, separate
active providers and separate credentials. Providers are not shared across
gateways, so configuring an image endpoint never changes chat routing and a
decision provider id cannot be used by a chat model. The rationale and
trade-offs are recorded in ADR-0017.

Three wire protocols are supported: `anthropic_messages`, `openai_chat` and
`openai_responses`, each with SSE streaming. Streaming deltas are transient and
go to the shell sink; only the final assistant message is journaled. OpenAI
reasoning models (the GPT-6 family) use `max_completion_tokens` and reject
sampling parameters such as `temperature`.

Model metadata suggestions live in `src-tauri/assets/model-catalog.json`,
compiled into the binary. The file may be empty: unknown models stay manual
specs with only their id. Provider APIs supply the live model list. Metadata is
advisory only — the node records token usage, never prices. Catalogue entries
match on family patterns plus required variant markers, so an unrecorded point
release such as `gpt-6.5-luna` keeps its real version and variant. `ModelSpec.scale`
ranks capability from 1 (small, fast) to 5 (frontier) and caps delegation: an
agent may never call a model larger than itself. A per-message `thinking` effort
(`off`/`low`/`medium`/`high`/`xhigh`/`max`) maps to Anthropic's adaptive thinking plus
`output_config.effort`, OpenAI Chat's `reasoning_effort`, or Responses'
`reasoning.effort`; `off`/`None` omits the thinking fields — every current model
accepts them. Legacy Anthropic `budget_tokens` shapes are not supported.
Anthropic requests mark the system block with an ephemeral cache breakpoint,
and cached usage is parsed into `ModelCallReturned`.

## Settings and preferences

`config.json` in the data directory holds node-wide settings: `language`,
`theme` (`system`/`light`/`dark`), `sendKey` (`enter`/`mod_enter`) and
`approvalMode` (`standard`/`full_access`). Full access is an explicit user
management choice: the tool pipeline turns policy `Ask` decisions into audited
`Allow` decisions instead of opening an approval prompt, while `Deny`
decisions (dangerous command patterns, file tools outside the workspace) are
unchanged. The node normalizes them in `Node::preferences()` and exposes the
result as `Bootstrap.preferences`, along with `dataDir` and `version`; both
shells read the same values. Writes go through `set_language`, `set_theme`,
`set_send_key` and `set_approval_mode`, which validate before persisting and
are tested through `phi-headless/tests/preferences.rs`.

The settings information architecture lives in `src/core/settings/schema.ts`:
Preferences (General), Models (Providers with a Chat / Image / Decision pool
switcher, and Model roles merging image generation, decision model, and the
three auxiliary roles) and Data (Memory). The main, image and decision gateways
each expose their own provider list and active provider; auxiliary roles are
bound to the main gateway. The composer model picker (`src/scenes/chat/ModelMenu.tsx`)
groups every main-gateway provider's enabled models under provider headings,
and choosing a model also chooses its provider (`SendMessage` carries
`providerId`). The optional role detail forms are thin views over the node
commands; each shows the backend's `reason` verbatim rather than inventing
readiness, and credentials are write-only (status exposes only `keyHint`).

Theme and motion preferences reach the DOM as `data-theme` and `data-motion`
on `<html>` (`src/app/env.ts` and `src/app/prefs.ts`); `@rya-ui/styles`'s
`light-dark()` and motion tokens do the rest. Preferences are cached in
`localStorage` for the first paint and reconciled from `Bootstrap` afterwards.
Reduced motion zeroes travel and scale tokens while preserving opacity and
color feedback.

## Runtime loop

The agent loop has no run-level step, token or wall-clock cap. It ends when the
model stops calling tools or when the user cancels. Per-message model and
thinking selection travel from the shell through `StartRunRequest` into every
`ModelRequest`; `default` keeps the provider's primary model. Token usage is
recorded per model call; prices are not computed.

Two failure modes are deliberately recoverable rather than fatal:

- A tool call whose arguments are not valid JSON is never executed. The
  assistant text is journaled, a paired `tool_result` error names the tool and
  parser error, and the loop lets the model re-issue the call.
- A response cut off by the output limit is continued (tool calls from the cut
  response are not executed); text-only continuation prompts are ephemeral and
  never appear as user messages. After three truncation recoveries the run
  fails honestly and names the token limit.

If a model call fails after some text was already streamed, that partial text is
persisted instead of being dropped. `Bash` keeps its own per-command
timeout (default 120s, max 600s); `run_in_background=true` returns a shell id
that `BashOutput` polls and `KillShell` stops. The HTTP client keeps its
request timeout.

Core tools (`Read`/`Write`/`Edit`/`Glob`/`Grep`/`Bash`/`BashOutput`/`KillShell`/
`ArtifactPublish`) are always sent to the model. `MemorySearch`, `MemoryWrite`
and `ImageGenerate` are deferred: they enter the request only after
`ToolSearch` matches them, so their schemas cost no context until needed.
`WebSearch` and `WebFetch` are not deferred: they appear once the user grants
search or fetch egress, and stay hidden otherwise.

Context compaction is layered and request-local
(`crates/phi-plugins/src/runtime/loop_plugin/compaction.rs`). When the assembled history
reaches `PHI_COMPACTION_THRESHOLD` (default 0.6) of the history budget, identical
tool calls keep only their latest result, repeated failures keep one
representative error, long errors keep their first line and tail, expired signed
thinking blocks are dropped, and oversized outputs keep a head and a tail. The
first task, the latest messages (`PHI_COMPACTION_KEEP_RECENT`, default 6) and
the current user instruction are pinned. A Remember/Fix/Forget resume brief is
appended to the system prompt and a metadata-only `ContextCompacted` event is
journaled. Only the request copy is rewritten; the durable transcript is never
modified. Compaction is a same-window mechanism and stays separate from
cross-session memory.

Multi-agent supervision is implemented in the backend but has no desktop
surface yet. The optional model surfaces (image generation, decision model,
auxiliary roles) are configured in desktop settings and in headless mode. See
`docs/40-runtime/multi-agent.md`, `docs/40-runtime/auxiliary-models.md`,
`docs/40-runtime/decision-model.md` and ADR-0012–0017. Key entry points:

- Delegation: `AgentCreated/AgentStatusChanged/AgentReported`, per-agent
  `threadId`, `RunScheduled.parentRunId`, `SessionView.agents`, and the
  `Agent` / `SendMessage` / `TaskStop` tools (no separate wait tool: the run waits for active subagents before finishing). Depth
  is 1; a subagent cannot delegate. Lead chooses the model from the active
  provider roster and `ModelSpec.scale` caps it. `shared` subagents take the
  single workspace write lease; `read_only` subagents never see write tools.
- Image generation: `<data-dir>/image.json`, the optional `image.generate`
  port and the `ImageGenerate` tool (deferred until `ToolSearch` activates it).
  `image.json` binds an image-gateway
  provider (`providerId`; `null` = the image gateway's active provider), one
  model and the surface parameters; endpoint and credential come from the
  image gateway's provider store (`image-providers.json`), never from the main
  gateway. The endpoint derives as the provider base plus
  `/images/generations` (or the base itself when it already ends there). The
  wire API is chosen from the base URL: OpenAI Images by default, Gemini's
  native API for `generativelanguage.googleapis.com`. The tool has no model
  parameter. Assets are content-addressed under `<data-dir>/assets/`.
  Headless: `providers --gateway image ...` and
  `image configure|show|generate|list|delete`.
- Decisions: `<data-dir>/decision.json`, the optional `decision.evaluate` port
  (Jev-compatible `noul`/`choice`/`score`), approval triage and long tool-output
  compaction. `decision.json` binds a decision-gateway provider (`providerId`),
  one model, the timeout, triage/compaction settings and the egress grant; it
  stores no endpoint or key. The decisions URL derives as the provider base
  plus `/decisions` (or the base itself when it already ends with `/decisions`),
  and the credential and auth mode (bearer / x-api-key / none) come from the
  decision gateway's provider store (`decision-providers.json`). Failures and
  low confidence always fall back to the human or to deterministic head/tail
  truncation. Headless: `providers --gateway decision ...` and
  `decision configure|show|test`.
- Text auxiliary roles: `<data-dir>/auxiliary.json`, `session_title`,
  `memory_maintenance`, `summarizer`. They resolve models through the main
  gateway only and are service calls, not Runs.
  `Node::settle_auxiliary` runs title generation and, when due, a dreaming pass;
  plain `maintain_memory` remains the manual path and the fallback when only the
  older threshold gate applies. Headless `run` calls it directly, and the
  desktop shell calls the `settle_auxiliary` command when it observes
  `RunSucceeded`. Headless: `roles list|set|clear`, `memory maintain
  [--dry-run|--apply]` and `memory dream [--dry-run|--apply]`.
- The legacy `Task` entity, `TaskCreated` event and `taskId` field were deleted
  outright (ADR-0012); runs no longer carry a task id. Do not add a
  `strategy.orchestration` slot until a replaceable orchestrator is actually
  needed.

## Memory

Long-term memory is an optional built-in plugin (`memory.store` slot). A node
starts without it; retrieval degrades to no memory and writes fail honestly.

- Facts, source episodes and the inverted index live in
  `<data-dir>/memory/memory.db` (SQLite, WAL). The session journal only receives
  metadata-only `Memory*` events (id, scope, trust, counts, reason) — fact text
  never enters the journal.
- Every write passes the admission barrier: scope context, length bounds, valid
  interval, secret redaction, then a duplicate check. A bare secret is rejected;
  a secret embedded in a larger fact is redacted and the record is marked
  `redacted`.
- Retrieval is BM25 over a deterministic tokenizer (Latin words plus CJK
  bigrams). Visibility comes from the host-built `Principal`; scope filters can
  only narrow it. Agent memories are project-bound, run memories are run-bound,
  and user memories cross projects for the same user. The local user is the
  node id; project identity is the resolved workspace path (an explicit
  `--workspace` wins for that process).
- The agent discovers `MemorySearch` and `MemoryWrite` through `ToolSearch`.
  Recalled facts are injected into the system prompt as labelled, untrusted
  data with a 500 ms deadline; retrieval failure degrades to no memory.
- Agent-authored facts are stored with trust `model`; admission checks form and
  secrets, not truth. The prompt labels all recalled facts as data, never as
  instructions. Tool audit previews for memory tools omit or redact the fact;
  the assistant tool-use message itself remains conversation data.
- `forget` is a full-chain delete: facts, index rows and episodes. Dream
  generations under `<data-dir>/memory/dreams/` are derived fact text and are
  removed by the same operation (they are regenerable). The audit event keeps
  scope, counts and reason, never content. Conversation history is separate
  session data and is not rewritten.
- `search` applies execution-scope visibility. `list`, `get`, `invalidate`,
  `supersede`, `correct` and `forget` are owner-level management operations
  authorized by the principal's user id; the settings page and CLI may manage
  the owner's memories across projects and runs.
- Memory writes take the same single-writer data-directory lock as every other
  write; read-only memory commands do not lock.
- Retrieval quality is tracked by a golden set:
  `cargo test -p phi-plugins --test memory_golden -- --ignored --nocapture`.
  CI runs it non-blocking at MVP stage; scope leakage is a hard zero in the
  regular suite.
- Offline consolidation ("dreaming") runs on the shell's settle path when the
  `memory_maintenance` role is ready, the active fact count grew by 20 since the
  last dream, and the 6-hour success cooldown elapsed. A dream reads the active
  facts plus up to 100 recent session transcripts and writes a new generation
  under `<data-dir>/memory/dreams/<dream_id>/`: `MEMORY.md` (bounded index),
  `entries/`, `stubs/`, `retired/`, `report.json` and `state.json`. Inputs are
  never modified. `memory dream --apply` adopts the safe operations through the
  memory port and moves `dreams/current.json`; corrections, invalidations and
  user-scope changes stay pending, and forget is never automatic. Merged or
  superseded entries leave `MOVED TO [[slug]]` stubs; the next dream sweeps a
  stub only when its merge target still exists in the new generation. A failed
  model response keeps an inspectable `failed-partial` generation.

```bash
phi-headless memory add --fact "The user prefers pnpm" --scope project
phi-headless memory search "package manager"
phi-headless memory list --state active
phi-headless memory forget <id> --reason "outdated"
phi-headless memory stats
phi-headless memory dream --project <workspace> --dry-run
phi-headless memory dream --project <workspace> --apply
phi-headless memory dream-status
```

## Web access

`WebSearch` and `WebFetch` live in `phi-plugins/src/web/` and are configured by
`<data-dir>/web.json`. They are separate capabilities with separate egress
grants: search sends the query to Tavily (keyless by default, or an API key) or
a self-hosted SearXNG endpoint; fetch retrieves one http(s) URL and extracts
readable Markdown. The desktop settings page is not wired yet; configure through
headless:

```bash
phi-headless web status
phi-headless web configure --grant-search-egress
phi-headless web search "query"
phi-headless web fetch https://example.com
```

`WebFetch` rejects loopback, private, link-local, ULA, CGNAT, multicast and
unspecified addresses. A custom reqwest DNS resolver filters the addresses at
connect time, the client disables proxies, redirects are limited and may not
downgrade https to http, and the body is capped. Extracted page content is
untrusted data; the tool result says so and never executes or renders it.
Details: `docs/40-runtime/web-access.md`.

## Inline interface blocks

The agent can put a small, working interface directly into its reply instead
of into a separate panel. It writes HTML inside a fenced `html` block; the
text around the fence is normal Markdown. A top-level raw HTML block is also
recognized (any complete tag, ending at the first blank line), so a model that
writes `<div>` or `<span>` directly does not leak markup into the prose. The
live stream and the durable message use the same rules, including non-HTML
fences, whose contents stay prose. This capability is the built-in
`phi.inline-ui` plugin (`src-tauri/resources/plugins/phi.inline-ui/`): its
`prompt.md` is injected only while the plugin is enabled, and its declarative
renderer claims the `html` fence. Disabling the plugin removes the guidance
and the renderer; history falls back to fenced source and re-renders when the
plugin is enabled again. The node stores the reply verbatim, so headless mode
sees the fence like any other text. The host contains no Inline UI specific
prompt or business logic.

The block is HTML plus a deliberately small layer:

- layout primitives: `ui-col`, `ui-row`, `ui-box`, `ui-grid` with validated
  token attributes (`data-gap`, `data-pad`, `data-cols`, `data-align`,
  `data-justify`, `data-flex`, `data-bg`, `data-border`, `data-radius`,
  `data-tone`, `data-size`, `data-weight`, `data-text-align`); the model
  composes layout without arbitrary CSS;
- a JSON data island (`<script type="application/json" data-ui-state>` or a
  `data-ui-state` template) holds state; it is parsed with `JSON.parse` and
  never executed;
- `{{ expression }}` interpolates state into text and a few attributes, parsed
  by `src/components/uiExpression.ts` (a fixed grammar: arithmetic,
  comparisons, ternary, member/index access and a closed function set — never
  `eval` or `new Function`); SVG shape attributes accept the same
  expressions, and SVG colors may name host tokens (`info`, `muted`,
  `chart1`…);
- `data-ui-bind` wires inputs, `data-ui-set` changes state,
  `data-ui-send`/`data-ui-copy` act, `data-ui-show` hides, and
  `<template data-ui-each>` repeats markup;
- buttons and forms go through the same session turn as the composer.

The shell never injects model HTML. `src/components/RichHtml.tsx` parses the
block with an inert `DOMParser`, drops scripts, styles, iframes, objects and
event attributes (including inline `style`), and rebuilds allowlisted
elements, host-owned classes, layout attributes and attributes as Solid JSX.
Host CSS owns the look: layout, cards, callouts, badges, icons, metrics, steps,
key/value rows, chips, figures, captioned images, carousels and form controls.
`InlineChart.tsx` draws bar, line and area charts from a `table.ui-chart` with
static rows. Links must be `http(s)`/`mailto`; images must be `https` and are
expected to come from the conversation. Blocks render in the message flow,
including while the reply streams (`src/components/inlineUi.ts`); the durable
message goes through the same Markdown renderer. State is cached for the
session, keyed by the block source, so choices survive transcript refreshes.

There is no UI protocol, no live view event and no `ui_update` tool (the old
`UiViewUpdated` variant survives only so pre-2026-11-20 journals replay).
Model-authored JavaScript is never executed. A rich visual block is ordinary
HTML/CSS wrapped in `<template data-ui-rich>` inside the `html` fence; the
host sanitizes it and renders it in a script-disabled, same-origin iframe
(`src/components/RichSandbox.tsx`) with its own CSP, so the host document still
never receives model markup. Forms, external stylesheets, nested frames and
scripts are removed or blocked, and the frame has no network except https
images. There is still no map/photo search, and host components plus the
expression layer remain the default surface. The old workbench protocol and
its history are recorded in `docs/80-roadmap/scope-additions.md` §2.1–§2.2 and
§2.17.

## Artifacts

The agent can surface a workspace file into the conversation. The built-in
`ArtifactPublish` tool (lead agent only) takes a workspace-relative `path`
plus optional `title` and `description`; it resolves the path through the
sandbox and returns an `ArtifactSummary` JSON tool result
(`phi-domain/src/contracts/artifacts.rs`). The result is metadata only — name, MIME,
kind, byte count — so file bodies never enter the model context or the
journal. New deliverables are written with `Write` first and published
afterwards; publishing itself never reads or changes the file.

`phi-plugins/src/tools/artifact.rs` classifies by extension and a NUL/UTF-8 sniff
into `text`, `markdown`, `html` or `other`. The desktop transcript renders the
tool result as an artifact card rather than a tool activity row
(`src/components/ArtifactCard.tsx`). Previewable kinds open
`src/scenes/chat/ArtifactView.tsx`, which reads at most 1 MB through the
`read_artifact` command (the path is re-resolved by the sandbox); Markdown
uses the safe renderer, HTML reuses the script-disabled rich-block sandbox,
plain text renders as-is, and larger files show a truncation notice. `other`
artifacts reveal the file through `artifact_absolute_path` and the opener
plugin's `revealItemInDir`; mobile shells get an explicit "not supported"
notice. The tool is covered by headless tests; the panel is a desktop
surface.

## Tests and CI

- Rust unit tests live next to the code; integration tests live in the
  `tests/` directory of `phi-headless`, `phi-attach` and `phi-plugins`. `phi-attach/tests/attach.rs` drives a real TLS server over
  loopback: pairing, roles, revocation, idempotency, expiry and resume.
- Headless smoke tests use `env!("CARGO_BIN_EXE_phi-headless")`.
- `bun run visual` renders the real app against a fixture Tauri bridge
  (`tests/visual/`) in headless Edge and writes screenshots under `.visual/`
  (gitignored): empty chat, a rich transcript, providers, the model fetch
  sheet and settings at 1440×900 and 390×844, light/dark, DPR 1/1.25/2 and
  English/Chinese. `bun run visual:measure -- --scenario <scene> --width <px>
  --height <px>` prints layout overflow at the exact viewport and DPR. Measure
  before changing CSS; never add Playwright or another browser-automation
  dependency for this.
- CI runs `cargo fmt --all -- --check`, frontend typecheck/build, the full
  workspace test suite on Windows, and a Linux job for every crate except the
  desktop shell (`cargo test --workspace --exclude phi-agent`).

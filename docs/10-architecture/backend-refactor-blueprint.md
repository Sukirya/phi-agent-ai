# Backend Refactor Blueprint (Clean-Slate v2)

> **Scope**: Clean-slate backend architecture redesign for `phi-agent` (`src-tauri/`).
> **Policy**: No backwards compatibility with v1 storage formats, v1 event variants, v1 stringly-typed DTOs, or v1 `Node` method shapes.
> **Goals**: Crisp bounded contexts, compile-time dependency hygiene, typed domain model & errors, single-source persistence, small focused files (≤ 400 lines target).

---

## 1. Bounded Contexts (6)

1. **Conversation & Runtime** (`phi-runtime`): Session, Turn, Run, Agent, Policy, Approval, Sandbox, Context, Compaction, Subagent orchestration.
2. **Model & Auxiliary** (`phi-model`): Unified multi-gateway `ProviderStore` (Chat / Image / Decision), wire protocols (`anthropic_messages`, `openai_chat`, `openai_responses`), model catalog, image generation, decision evaluation, auxiliary roles.
3. **Tools & Workspace** (`phi-tools`): Built-in file/shell/search/artifact tools.
4. **Long-Term Memory** (`phi-memory`): Admission, redaction, BM25 retrieval, offline dreaming.
5. **Extensions** (`phi-ext`): Third-party plugin packages, sidecar ABI, skills, connectors.
6. **Node Composition & Shells** (`phi-node`, `phi-attach`, `phi-headless`, `phi-agent`): Composition root, domain sub-facades, remote attach, CLI, Tauri desktop/mobile shell.

---

## 2. Target Crate Topology (4-Layer DAG)

```
L0  phi-kernel      (event_bus, fs_atomic, mechanism ports — zero domain vocabulary)
    phi-i18n        (translation catalog — used ONLY by L3 shells)

L1  phi-domain      (typed IDs, rich domain entities, DomainError, typed enums, structured events — zero i18n)
    phi-contracts   (pure ports & cross-shell DTOs — depends on phi-domain + phi-kernel)

L2  phi-runtime     (session, loop, subagent, policy, approver, sandbox, context)
    phi-model       (gateway, protocol, catalog, unified provider_store, image, decision, auxiliary)
    phi-tools       (builtin tools, artifact)
    phi-memory      (memory service, admission, redaction, tokenizer, dream)
    phi-ext         (plugin host, sidecar, skills, connectors)
    phi-adapters    (fs_journal, fs_blob, json_store, memory_sqlite, settings, lock, control, system)
    [L2 crates NEVER depend on each other]

L3  phi-node        (compose + domain sub-facades: sessions(), models(), memory(), ext(), prefs())
    phi-attach      (TLS WS attach server/client)
    phi-headless    (CLI shell)
    phi-agent       (Tauri shell — only place Tauri types exist)
```

`phi-plugins` (26k lines) is deleted outright and split into the 5 orthogonal L2 crates above.

---

## 3. Domain & Error Model (`phi-domain`)

- **Typed IDs**: `SessionId`, `RunId`, `TurnId`, `AgentId`, `ThreadId`, `ProviderId`, `MemoryId`, `PluginId`, `ApprovalId`, `EventId` (`#[serde(transparent)]` newtypes with `Display`, `FromStr`, `AsRef<str>`, `TS`).
- **Typed Enums (zero stringly-typed contracts)**:
  - `RunMode` (`Normal`, `Degraded`, `Maintenance`)
  - `RunState` (`Queued`, `Running`, `AwaitingApproval`, `Succeeded`, `Failed`, `Aborted`)
  - `Theme` (`System`, `Light`, `Dark`)
  - `SendKey` (`Enter`, `ModEnter`)
  - `ApprovalPolicy` (`Standard`, `FullAccess`)
  - `PolicyEffect` (`Allow`, `Deny`, `Ask`)
  - `RiskLevel` (`Low`, `Medium`, `High`)
  - `ApprovalStatus` (`Approved`, `Rejected`, `Expired`)
- **Unified `DomainError`**: Replaces `Result<T, String>` across all ports and domain logic. Carries structured `ErrorCode` + machine-readable context; shells render localized messages via `phi-i18n`.
- **Clean Event Model**: Deleted legacy variants (e.g. `UiViewUpdated`). Journal stores structured events and error codes only — never localized UI copy.

---

## 4. Storage Convergence

- **Single `ProviderStore`** (`providers.json`): Partitioned by `Gateway` (`main`, `image`, `decision`). Preserves strict gateway isolation while eliminating 3× duplicated store code.
- **Unified `NodeSettings`** (`settings.json`): Single structured config file with typed sections (`ui`, `image`, `decision`, `auxiliary`), replacing `config.json`, `image.json`, `decision.json`, `auxiliary.json`.

---

## 5. `phi-node` Domain Sub-Facades

`Node` exposes focused domain handles instead of 60+ flat methods:
- `node.sessions()` — sessions, runs, approvals, artifacts
- `node.models()` — multi-gateway providers, image, decision, auxiliary roles
- `node.memory()` — memory CRUD, search, maintenance, dreaming
- `node.ext()` — plugins, skills, connectors
- `node.prefs()` — settings, bootstrap, status

---

## 6. Execution Steps

- **Step 0**: Checkpoint commit on current branch.
- **Step 1**: Rewrite `phi-domain` + `phi-contracts` (typed IDs, typed enums, `DomainError`, clean events).
- **Step 2**: Delete `phi-plugins` → `phi-runtime`, `phi-model`, `phi-tools`, `phi-memory`, `phi-ext`; move `json_store` into `phi-adapters`; split god files (≤ 400 lines target).
- **Step 3**: Rewrite `phi-node` (unified `ProviderStore` / `NodeSettings` + sub-facades) and update `phi-attach`, `phi-headless`, `phi-agent`, and frontend TS types.
- **Step 4**: Update `AGENT.md` / `docs/10-architecture/module-map.md`, `cargo fmt --all`, push branch and verify via GitHub Actions.


---

## 7. Revision (2026-12-13): implementation-layer consolidation

Steps 1–2 above produced seven L2 implementation crates and a separate
`phi-contracts` crate. That topology added manifest/dependency duplication and
a single-implementation port trait per service while removing no runtime code.
The applied revision:

- merged `phi-adapters`, `phi-gateway`, `phi-session`, `phi-tools`,
  `phi-memory`, `phi-runtime`, `phi-auxiliary` and `phi-extensions` into one
  `phi-plugins` crate with bounded-context folders;
- folded `phi-contracts` into `phi-domain/src/contracts/`;
- deleted the single-implementation port traits and injected concrete types;
- kept `phi-kernel`, `phi-i18n`, `phi-node`, `phi-attach` and
  `phi-headless` as separate crates.

The workspace is now seven crates (`phi-kernel`, `phi-i18n`, `phi-domain`,
`phi-plugins`, `phi-node`, `phi-attach`, `phi-headless`) plus the desktop
shell.

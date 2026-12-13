<div align="center">

# φ phi-agent

A local-first AI agent app for desktop and Android — read code, edit files, and run commands on your own machine.

[![License](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](LICENSE)
[![Status](https://img.shields.io/badge/status-v0.1%20early%20access-f59e0b?style=flat-square)](#-roadmap)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2d333b?style=flat-square)](#-quick-start)

**English** · [简体中文](README.zh-CN.md)

[Features](#-features) · [Settings](#-models--settings) · [Safety](#-safety--current-limits) · [Quick Start](#-quick-start) · [FAQ](#-faq) · [Roadmap](#-roadmap)

</div>

---

phi-agent is a desktop and mobile AI agent that works directly on a folder you choose. Instead of copying files into a web chat, you point it at a workspace, plug in your own API key (or a local model server), and let it read repositories, edit files, and run commands while you follow along.

Everything — sessions, settings, memory, and API keys — stays on your device. There is no account and no hosted backend; network requests only go to the model endpoints you configure.

## ✨ Features

- 📁 **Workspace-bound editing** — File reads and writes stay inside the folder you select. Every file write backs up the previous content first.
- 🛡️ **Practical approvals** — Read-only commands and common project checks (tests, builds, linters, typecheckers) run without interrupting you. Anything else pauses and asks first, bound to that exact command and its arguments.
- 🔌 **Bring your own models** — Works with Anthropic and OpenAI-compatible APIs, plus local servers like Ollama, LM Studio, or vLLM if you want to run completely offline. Switch providers, models, and thinking effort right from the input bar.
- 🖼️ **Image attachments** — Drop or pick images directly in the composer when you want to show the agent a screenshot, mockup, or error.
- 🧩 **Interactive replies** — Alongside normal Markdown, code blocks, and tables, replies can include small interactive blocks (checklists, filters, charts, or short forms) right in the message flow. Everything is sanitized and rebuilt by the app — model-written JavaScript is never executed. This ships as the built-in **Inline UI** plugin, so you can disable it like any other extension.
- 🧱 **Installable plugins** — Add skills, tools, lifecycle hooks, connectors, and interface pieces from local plugin packages. Tools are discovered on demand, third-party code runs in an isolated sidecar process, and every tool call still goes through the same approvals and audit trail. Installing a plugin never authorizes an external account by itself.
- 📄 **File artifacts** — When the agent produces a report, document, HTML page, or data file, it can surface the file as a card in the conversation. Preview text, Markdown, and HTML in a side panel, or reveal other file types in your file manager.
- 🧠 **Inspectable local memory** — The agent can remember preferences, project conventions, and past decisions across sessions. Browse, search, add, or permanently delete facts anytime in Settings, with optional background consolidation.
- 📊 **Visible usage & context** — Check token usage, estimated context composition, speed, and cache hits from the context meter next to the composer. Long runs automatically compact older tool output when context gets tight.
- 📱 **Desktop & Android** — Runs on Windows, macOS, Linux, and Android with light/dark themes and a touch-friendly mobile drawer layout.

## 🛠️ How it works day to day

1. **Pick a workspace and a model.** Open Settings to add a model provider (or point at a local server) and pick the folder you want the agent to work in.
2. **Ask for real work.** Describe the task, attach screenshots if needed, and pick the model and thinking effort for the message.
3. **Follow the run without noise.** Routine read/search steps fold into compact activity rows; file edits, failures, and approvals stay visible. When a command needs approval, you see the exact command before deciding.
4. **Review deliverables or stop anytime.** Generated files appear as cards you can preview side by side. Cancel mid-run whenever you want — if the app closes unexpectedly, interrupted runs are flagged for review on the next launch instead of being silently retried.

## ⚙️ Models & Settings

Everything optional stays off until you configure it:

- 🎨 **General** — Choose workspace folder, UI language (English / 简体中文), theme (System / Light / Dark), send shortcut (`Enter` or `Ctrl/⌘+Enter`), and approval behavior (ask first or full access).
- 🔌 **Model providers** — Add one or more Anthropic or OpenAI-compatible providers, fetch their model lists, and switch models straight from the composer (grouped by provider).
- 🖌️ **Image generation** *(optional)* — Connect a dedicated image provider and pick the model, default size, and format. The agent decides when to generate and writes the prompt; you control the model and whether prompts can leave your machine.
- ⚖️ **Decision model** *(optional)* — Connect a typed-judgment endpoint for approval triage and handling oversized tool output. It never writes chat prose, and anything uncertain falls back to you.
- 🧰 **Auxiliary models** *(optional)* — Bind a model to automatic session titles, summaries, or background memory consolidation. Unbound roles simply stay off.
- 🧱 **Extensions** — Browse installed plugins, see the skills, tools, hooks, connectors, and interface pieces each one adds, install from a folder, and enable, trust, disable, or remove them. The **Connectors** page holds external accounts (API keys or OAuth) separately, with scopes, status, testing, and disconnect.
- 🧠 **Memory** — Search what the agent has saved, check where each fact came from and its trust level, add facts manually, or delete them permanently. Deleting a fact wipes both its stored excerpt and search index (past chat transcripts stay untouched). Strings that look like credentials are redacted or refused.

## 🔒 Safety & Current Limits

Giving an agent access to files and a terminal is serious, so here is what phi-agent actually enforces today — and where the boundaries still are:

- **Workspace jail for file tools.** File reads and writes are confined to the folder you selected. Unknown tools are refused by default.
- **Narrow auto-allow list.** Workspace edits, read-only commands, and common verification commands run automatically. Everything else asks by default, and an approval only applies to that exact tool, workspace, and arguments. Settings offers an opt-in **Full access** mode that skips those prompts; actions the policy always denies, such as destructive commands and file tools outside the workspace, stay blocked.
- **Not a VM or container sandbox yet.** Shell commands run under your own OS user permissions. Treat the approval prompt as the real boundary for commands outside the safe list, and avoid choosing a folder full of secrets as your workspace.
- **Plugins are code you choose to trust.** A plugin's helper process runs with your permissions; installing it does not authorize anything. Prompts, hooks, connectors, and shared-layout UI stay off until you explicitly trust the plugin, and untrusted plugin tools ask before every call.
- **Honest cancellation and crash handling.** Stopping a command that may already have changed something marks its outcome as unknown rather than guessing. Crashed runs are never auto-retried.
- **Local key storage.** API keys stay on your machine and are only sent to the endpoints you configure. OS keychain integration is not implemented yet, so keys entered in Settings are saved in the app's local config folder.

## 🚀 Quick Start

phi-agent is in early access (`v0.1`). There are no prebuilt installers published yet, so you currently build from source.

### Prerequisites

- **Rust 1.89+** (MSVC toolchain on Windows, with Visual Studio Build Tools *"Desktop development with C++"*)
- **[Bun](https://bun.sh)**
- **[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)** (plus Android SDK/NDK if building for Android)

### Run locally

```bash
bun install
bun run tauri dev
```

For Android:

```bash
bun run tauri android dev
```

On first launch, phi-agent creates a default `phi-workspace` folder in your Documents directory. You can change it anytime in Settings.

## 🗺️ Roadmap

- [x] **Desktop & Android shell** — Windows, macOS, Linux, and Android UI with light/dark themes
- [x] **Core workspace agent** — file edits with backup, safe-command allowlist, action-bound approvals, cancellation, crash recovery
- [x] **Multi-provider & optional models** — multi-provider picker, thinking effort, image attachments, image generation, decision model, auxiliary roles
- [x] **Interactive replies & artifacts** — sanitized inline HTML/charts/forms, file artifact cards and side-panel preview
- [x] **Local memory & consolidation** — inspectable SQLite memory, credential redaction, background consolidation, automatic context compaction
- [ ] **Multi-device sessions** — attach to and continue a task from another device
- [x] **Installable extensions** — plugin packages with skills, tools, hooks, connectors, and UI
- [ ] **Stronger sandboxing** — OS-level command isolation and keychain credential storage
- [ ] **Packaged releases** — prebuilt installers for desktop and Android

## ❓ FAQ

<details>
<summary><b>Does phi-agent upload my data anywhere?</b></summary>

No. Sessions, memory, settings, and API keys live locally on your device. Network traffic goes only to the model endpoints you configure.
</details>

<details>
<summary><b>Can I use it completely offline?</b></summary>

Yes. The app itself runs offline; point a provider at a local OpenAI-compatible runtime like Ollama, LM Studio, or vLLM and nothing leaves your machine.
</details>

<details>
<summary><b>Is it sandboxed like a virtual machine?</b></summary>

Not yet. File tools are restricted to your workspace folder, while shell commands run with your normal user permissions. Read approval prompts carefully before allowing commands outside the read-only/verification allowlist.
</details>

<details>
<summary><b>Which models are supported?</b></summary>

Anthropic and OpenAI-compatible endpoints (including local runtimes that expose an OpenAI-compatible API). Without a configured provider, runs fail with a clear error instead of faking output.
</details>

<details>
<summary><b>Where are my API keys stored?</b></summary>

Locally on your machine. You can reference an environment variable or save a key directly in Settings (stored in the app's local config directory until OS keychain support lands). Keys are only sent to the endpoint you configured them for.
</details>

<details>
<summary><b>What happens if I close the app mid-task?</b></summary>

The run stops and is marked for review the next time you open the app. It is never retried automatically, since an interrupted command may have already changed files.
</details>

## 🤝 Contributing

Issues, design discussions, and pull requests are welcome! Start with [CONTRIBUTING.md](CONTRIBUTING.md) for dev setup and conventions, or browse [docs/README.md](docs/README.md) for the design documents.

Please do not open public issues for security vulnerabilities — report them privately following [SECURITY.md](SECURITY.md).

## 📄 License

Licensed under [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).

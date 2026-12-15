<div align="center">

<img src="open-onyx/web/logo.jpg" width="88" height="88" alt="openOnyx logo" />

# openOnyx

### The deterministic coding agent where time is a first-class citizen.

**CLI · TUI · Embedded Web PWA — built on the OnYX microkernel**

[![CI](https://img.shields.io/github/actions/workflow/status/4brewebs/OnYX/ci.yml?style=for-the-badge&label=CI&labelColor=1c1814)](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml)
[![Manual ES/EN](https://img.shields.io/badge/Docs-Manual%20ES%2FEN-e5c284?style=for-the-badge&labelColor=1c1814)](https://4brewebs.github.io/OnYX/)
[![Rust](https://img.shields.io/badge/Rust-1.85%20%E2%80%A2%202024-c96c2a?style=for-the-badge&labelColor=1c1814)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/License-MIT%20%7C%20Apache--2.0-1f6feb?style=for-the-badge&labelColor=1c1814)](LICENSE-MIT)

<p>
  <strong>🌐 Language:</strong>
  <code>English</code> ·
  <a href="README_es.md">🇪🇸 Español</a>
</p>

<p>
  <a href="#quick-start">Quick Start</a> ·
  <a href="#why-openonyx">Why openOnyx</a> ·
  <a href="#see-it-web-pwa--glass-box-graph">Screenshots</a> ·
  <a href="#feature-map">Feature Map</a> ·
  <a href="#security-honestly-stated">Security</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="https://4brewebs.github.io/OnYX/">User Manual</a>
</p>

</div>

---

Most coding assistants remember you in a **mutable chat** — a message array that grows, drifts, and cannot be undone.

**openOnyx** (binary `openonyx`) does something different. Every read, edit, command, approval, and token is recorded in a **deterministic graph** over a tick clock. Your session is not a conversation: it is a **timeline**. You can scrub it, branch it, freeze it and inspect it, and replay it offline — bit-for-bit, zero network, zero disk.

The timeline is the product:

- ⏱ **Time travel** — milestone snapshots (`snapshots.onyxpack`), `/rewind`, `/fork`, `chat --resume --tick`, and transactional `/undo` that never moves `HEAD` or your staging index.
- ⏸ **TimeFreeze debugger** — pause the agent at any tick (`Alt+←/→`, `Ctrl+T` in the TUI; the `#tick-pill` in the Web UI), step through ticks with zero tokens, run sandboxed `!cmd` while time is frozen, and perform memory surgery on the frozen graph — 100 % ephemeral until you confirm the branch.
- 🔁 **Deterministic replay** — `ONYXTR2` transcripts replay with **0 network calls and 0 disk writes**; `openonyx bench` compares live and replayed models from the *identical* tick.

<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/pwa-chat-light.webp" />
  <img src="docs/media/pwa-chat-dark.webp" alt="openOnyx Web PWA: a finished agent turn with plan_update, fs_edit and shell_exec calls, each tagged with its tick, the test output expanded and the agent's answer" width="880" />
</picture>

<sub>Real capture of <code>openonyx serve</code> (release/0.2.1) · scripted test model, see note below. Every call and observation carries its tick (<code>t9</code>, <code>t10</code>…).</sub>

</div>

<details>
<summary><strong>📑 Table of Contents</strong></summary>

- [Why openOnyx](#why-openonyx)
- [Quick start](#quick-start)
- [See it: Web PWA & Glass-Box Graph](#see-it-web-pwa--glass-box-graph)
- [Feature map](#feature-map)
- [Security, honestly stated](#security-honestly-stated)
- [Architecture](#architecture)
- [Documentation](#documentation)
- [Development](#development)
- [Roadmap](#roadmap-what-does-not-exist-yet)
- [License](#license)

</details>

## Why openOnyx

| | |
| --- | --- |
| **Everything is auditable** | A graph ledger records every effect (files, commands, external calls) with tick-tagged provenance. *Scent-Heated Approvals* show the AST impact heat of an edit **before** you press `y`. |
| **Security that tells the truth** | `PLAN` / `BUILD` / `EXPLORE` modes, `deny > ask > allow` permissions, `blake3` **Workspace Trust**, `env_clear()` + OS sandbox with **honest badges** (`[SANDBOX:env+job (no-FS)]` on Windows) and a **hard gate** that refuses `--auto-approve` when the sandbox cannot actually confine the filesystem. |
| **Multi-agent that respects your repo** | Async subagents run in isolated Git worktrees and merge back with a Scent-Heated 3-way merge; the root `HEAD` and index never move until *you* merge. External CLI harnesses can serve as subagent drivers. |
| **A web surface with zero runtime** | `openonyx serve`: a pure-`std` HTTP/1.1 + SSE server (**0 `tokio`**) behind a hardened auth/CSRF/rate-limiting stack, a mobile-first PWA, and the **Glass-Box Graph** — a live, read-only visualization of the agent's own state. |
| **Semantic code navigation** | Scent 2.0: a 7-language AST index (`.onyx/scent.idx`, sub-20 ms reloads) powering `scent_outline`, `scent_impact`, and `scent_references`. |
| **Local infrastructure under your hand** | `sprout.toml` orchestrates local processes and containers (Docker/Podman) with real health probes, all sandboxed and gated by the same permission model. |

## Quick start

> Requires **Rust ≥ 1.85** (`edition 2024`) and `git` on `PATH`.

<details open>
<summary><strong>Linux / macOS (bash / zsh)</strong></summary>

```bash
cargo install open-onyx
# 0.2.1 is a pre-release: crates.io still ships 0.2.0. To try 0.2.1, build from source:
#   git clone https://github.com/4brewebs/OnYX && cd OnYX && git switch release/0.2.1
#   cargo run --release -p open-onyx -- serve        # build and start the Web PWA
#   cargo build --release -p open-onyx               # or build, then: ./target/release/openonyx serve
#   cargo install --path open-onyx --locked          # or install the binary from this checkout
#   openonyx --version                               # -> openOnyx 0.2.1

export GEMINI_API_KEY="..."     # Google AI Studio
# --provider openai             → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic          → native Messages API (prompt caching + extended thinking)

openonyx chat --auto-save
```

</details>

<details>
<summary><strong>Windows (PowerShell)</strong></summary>

```powershell
cargo install open-onyx
# 0.2.1 is a pre-release: crates.io still ships 0.2.0. To try 0.2.1, build from source:
#   git clone https://github.com/4brewebs/OnYX; cd OnYX; git switch release/0.2.1
#   cargo run --release -p open-onyx -- serve        # build and start the Web PWA
#   cargo build --release -p open-onyx               # or build, then: .\target\release\openonyx.exe serve
#   cargo install --path open-onyx --locked          # or install the binary from this checkout
#   openonyx --version                               # -> openOnyx 0.2.1

$env:GEMINI_API_KEY = "..."     # Google AI Studio
# --provider openai             → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic          → native Messages API (prompt caching + extended thinking)

openonyx chat --auto-save
```

</details>

> [!TIP]
> **Thirty-second tour:** Interactive `openonyx chat` and `openonyx serve` also start with zero config (configure provider, endpoint, and a RAM-only API key in `/llm` or the Web modal — never written to disk or ticks) · `Tab` toggles **PLAN**/**BUILD** (Plan is unconditionally read-only) · approve or deny diff previews (`y`/`n`) · `/undo` reverts the last effect transactionally · `Alt+←`/`Alt+→` scrubs time · `F1..F5` switches views (Chat, Agents, Sprout, Plan & Diff, Timeline) · `Ctrl+K` opens the command palette · `!cmd` runs a sandboxed command even mid-freeze.

Full walkthrough: [01 · First Steps](docs/manual/01-first-steps.md) (EN) · [01 · Primeros pasos](docs/manual/01-primeros-pasos.md) (ES)

## See it: Web PWA & Glass-Box Graph

```bash
openonyx serve      # http://127.0.0.1:8787/ ; prints a session API key for the login dialog
```

`serve` binds to loopback by default and generates a random session API key when you don't pass `--api-key`. The chat lives at `/` and the Glass-Box Graph at `/graph`.

<div align="center">

| Scent-Heated Approval | TimeFreeze debugger in the browser |
| :---: | :---: |
| <img src="docs/media/pwa-approval-dark.webp" alt="Approval dock for an fs_edit: impact line with callers, hops and heat, the raw arguments and a unified diff, with Approve and Deny buttons" width="420" /> | <img src="docs/media/pwa-time-debugger-dark.webp" alt="Amber Time Debugger bar: frozen at tick 24 of 30, with Present, Step, Step 1 LLM and Resume, and a warning listing what branching from the cursor would revert" width="420" /> |
| The impact and the diff show up **before** you approve. | Freeze, step and scrub ticks without spending tokens. |

| Glass-Box Graph · Lanes + Inspector | Glass-Box Graph · time-travel scrubber |
| :---: | :---: |
| <img src="docs/media/graph-lanes-inspector-dark.webp" alt="Glass-Box Graph Lanes view: LLM and tool-call lanes over ticks, with the Inspector showing the fs_edit call's attributes and neighbors" width="420" /> | <img src="docs/media/graph-time-travel-dark.webp" alt="Glass-Box Graph viewing milestone t10 in historical mode, with the milestone strip, Rewind to tick 10 and Fork from tick 10 buttons" width="420" /> |
| Read-only view of the agent's own state: Lanes, List or Classic. | Viewing a milestone doesn't move the session cursor. Rewind and Fork are explicit. |

| Session menu | Side panels: plan, On disk, telemetry |
| :---: | :---: |
| <img src="docs/media/pwa-session-menu-dark.webp" alt="Session popover listing LLM target, agent, time debugger tick, sandbox, vault, context usage, Glass-Box Graph link, theme and sign out" width="420" /> | <img src="docs/media/pwa-panels-dark.webp" alt="Expanded side column with Live Plan checklist, On disk tracked and untracked files, Services and Telemetry token counters" width="420" /> |

<img src="docs/media/pwa-mobile-dark.webp" alt="Three phone screens: chat with a finished turn, the Panels drawer, and the Glass-Box Graph List view with the time-travel strip" width="720" />

<sub>Mobile (390 px): chat, the Panels drawer and the graph's List view.</sub>

</div>

<details>
<summary><strong>Light theme · LLM setup</strong></summary>

<div align="center">

| Light theme | LLM Setup & Profiles (keys stay in RAM) |
| :---: | :---: |
| <img src="docs/media/graph-lanes-inspector-light.webp" alt="Glass-Box Graph Lanes view with the Inspector in the light theme" width="420" /> | <img src="docs/media/pwa-llm-setup-dark.webp" alt="LLM Setup and Profiles dialog with provider, effort, model, endpoint and a session-only API key field" width="420" /> |

</div>

</details>

> [!NOTE]
> These screenshots are real captures of `openonyx serve` from `release/0.2.1` (commit `11d542c`) in headless Chrome. The agent runs against a scripted OpenAI-compatible test model in a scratch Python repo, so you're seeing the real UI with deterministic content, not a live LLM.

## Feature map

Core pillars: **Time travel & TimeFreeze** · **Multi-agent worktrees** · **TUI 2.0 (`F1..F5`)** · **Pure-`std` Web PWA & Glass-Box Graph** · **Scent 2.0 (7-language AST)** · **Sprout orchestration** · **MCP & Verify-on-Edit**.

<details>
<summary><strong>Explore the full 10-area Feature Map</strong></summary>

| Area | What you get | Read |
| --- | --- | --- |
| Time travel & TimeFreeze | `snapshots.onyxpack`, `/rewind`, `/fork`, `/undo`, `--resume --tick`, read-only `timeline_info` tool, the interactive time debugger (TUI & Web parity), offline `ONYXTR2` replay, `inspect` | [04](docs/manual/04-time-travel-snapshots-and-forking.md) |
| Multi-agent & subagents | `spawn_agent` multi-agent TUI, async `spawn_subagent` in isolated worktrees, `subagent_status` / `subagent_merge` / `subagent_discard`, `fs_batch_edit` transactional multi-file edits, `fs_delete` checkpointed file deletion, external CLI harness drivers, `openonyx bench` multi-model comparison | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| TUI 2.0 | Modular `F1..F5` views, `Ctrl+K` palette, live `provider/model` header & telemetry, tiered context with `/compact [focus]`, zero-config startup + centralized `/llm` setup & hot-swappable targets (`/profile`, `/provider`, `/model`, `/effort`) | [02](docs/manual/02-tui-and-daily-workflow.md) |
| Web PWA, Workspace On disk & Glass-Box Graph | `openonyx serve` (mobile-first PWA, `blake3` auth, SSE, collapsible side panels, centralized RAM-only LLM setup via `POST /api/v1/llm/config`), **Workspace · On disk** (`GET /api/v1/workspace/{status,diff}` + `event: workspace`, `/workspace-panel.js`, inline blocks, ADE `Tracked`/`Untracked` folder tree, modal diff inspector, `██ redacted` scrubbing), and isolated `/graph` viewer (**Lanes** / **List** / **Classic**, semantic zoom, `GET /api/v1/graph/{events,concept,milestones,tick}`, `/graph-{layout,classic}.js`, RAII cap 4) | [07](docs/manual/07-workspace-on-disk.md) |
| Security & sandbox | Modes, `deny > ask > allow`, Workspace Trust (`openonyx trust`), OS sandbox profiles, honest Windows badge + `--auto-approve` hard gate, Control Plane RO, `env_clear()`, hardened `serve` | [03](docs/manual/03-modes-permissions-and-sandbox.md) |
| Scent 2.0 | 7-language AST index, `scent_outline` / `scent_impact` / `scent_references`, `scent` CLI, Scent-Heated Approvals & merge | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| Sprout | `sprout.toml` process/container services with probes, `service_*` tools, `F3` live panel | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| MCP | `[mcp.servers.<name>]` (stdio + HTTP) as approval-gated `mcp__*` tools, per-server failure isolation, `doctor` audit | [03](docs/manual/03-modes-permissions-and-sandbox.md) |
| Verify-on-Edit | `[[verify.rules]]` run after each `fs_edit`/`fs_write`/`fs_batch_edit` in the sandbox; `[verify: PASS/FAIL/BLOCKED]` injected into the observation | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| Providers & skills | Gemini / OpenAI-compatible (incl. Ollama, vLLM, LM Studio) / native Anthropic; `ONYX.md` / `AGENTS.md` instructions; custom skills | [01](docs/manual/01-first-steps.md) |

</details>

## Security, honestly stated

> [!IMPORTANT]
> **`PLAN` mode is unconditionally read-only** (even `allow` rules and `--auto-approve` cannot mutate state). On Windows, `workspace-write` runs as `env+job (no-FS)` (no kernel FS isolation), so `--auto-approve` is **refused at startup** unless you explicitly pass `--allow-unconfined-auto-approve`.

- **Modes.** `PLAN` blocks every mutation unconditionally (even `allow` rules, even `--auto-approve`); `BUILD` is the working mode; `EXPLORE` is read-only analysis.
- **Permissions.** Declarative `.onyx/config.toml` with precedence `deny > ask > allow`. `deny` rules survive `--auto-approve` (only `--ignore-deny` bypasses them).
- **Workspace Trust.** Project config relaxations and `sprout.toml` are gated by `blake3` hashes you approve with `openonyx trust` — a tampered config is ignored, not honored.
- **OS sandbox.** `workspace-write` (default; `bwrap`/`sandbox-exec` where available), `strict-container` (docker/podman), `off`. The TUI badge is **honest about what the host can do**: on Windows `workspace-write` runs as `env+job (no-FS)` (no kernel FS isolation) and `--auto-approve` is **refused at startup** on that combination unless you explicitly pass `--allow-unconfined-auto-approve`.
- **Control plane.** `.onyx/config.toml`, `.onyx/vault/**`, `.git/hooks/**`, `.git/config`, and `.env*` are read-only for agent effects.
- **`serve` hardening.** Strict bounded HTTP parser, login rate limiting (per-IP + global), `Sec-Fetch-Site` CSRF guard, strict CSP, explicit `--cors-origin`, opt-in `--allowed-hosts`, and `--behind-tls` exposed/secure mode.

Full model and tuning: [03 · Modes, Permissions & OS Sandbox](docs/manual/03-modes-permissions-and-sandbox.md)

## Architecture

```mermaid
flowchart TB
    App["<b>open-onyx · openonyx</b><br/>CLI · Ratatui TUI 2.0 · TimeFreeze · Pure-std Web PWA &amp; Glass-Box Graph"]
    Ws["<b>onyx-workspace</b><br/>Policy · Permissions · OS Sandbox · Tools · Subagents · Sprout · MCP · Trust"]
    Agents["<b>onyx-soul-agents</b><br/>AgentHost runtime · Bridges · Replay · Multi-model bench"]
    Soul["<b>onyx-soul · onyx-core</b><br/>Deterministic microkernel · EAV world graph · Tick clock · Sealed ONYXTR2 transcripts"]
    Scent["<b>onyx-scent</b><br/>Scent 2.0 AST engine (7 languages)"]

    App --> Ws
    Ws --> Agents
    Agents --> Soul
    App -.-> Scent
    Ws -.-> Scent

    style App fill:#1c1814,stroke:#e5c284,color:#f5ead8
    style Ws fill:#26211c,stroke:#c96c2a,color:#f5ead8
    style Agents fill:#1f2937,stroke:#60a5fa,color:#f3f4f6
    style Soul fill:#111827,stroke:#34d399,color:#f3f4f6
    style Scent fill:#1f2937,stroke:#a78bfa,color:#f3f4f6
```

Per-crate technical READMEs: [`open-onyx`](open-onyx/README.md) · [`onyx-workspace`](onyx-workspace/README.md)

## Documentation

- 📘 **[User Manual (EN)](https://4brewebs.github.io/OnYX/)** · **[Manual de Usuario (ES)](https://4brewebs.github.io/OnYX/)** — seven chapters, from first steps to the Web PWA, Glass-Box Graph, and full CLI reference.
- [Changelog](CHANGELOG.md) — every release, feature, and fix.
- [Agent Operational Skill](.onyx/skills/openonyx/SKILL.md) — the skill an agent (or a human) uses to operate `openonyx` itself.
- [Contributing](CONTRIBUTING.md) — CI gates, worktree workflow, commit conventions.

## Development

Rust **1.85** (`edition 2024`, pinned via `rust-toolchain.toml`). CI runs `fmt`, `check`, `clippy --workspace --all-targets -D warnings`, the full test suite in debug **and** release, `cargo audit`, `cargo deny`, and builds the mdBook manual to GitHub Pages.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Roadmap (what does not exist yet)

- WASM drivers
- Stage change at runtime
- Blueprint loaders from TOML / external formats (the core loader is code-only)
- Unified recovery bundle (snapshot + tick + RNG seed + transcript in one validated artifact)
- Multi-soul interoperability tests

## License

Licensed under either of [MIT license](LICENSE-MIT) or [Apache License, Version 2.0](LICENSE-APACHE) at your option.

---

<div align="center">

<img src="open-onyx/web/icon.svg" width="36" height="36" alt="openOnyx" />

**Rewind is a feature.** ⏱

<p>
  <a href="https://4brewebs.github.io/OnYX/">User Manual</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="LICENSE-MIT">MIT License</a> ·
  <a href="LICENSE-APACHE">Apache 2.0</a>
</p>

</div>

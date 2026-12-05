<div align="center">

# openOnyx

### The deterministic coding agent where time is a first-class citizen.

**CLI · TUI · embedded Web PWA — built on the OnYX microkernel**

[![CI](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml/badge.svg)](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml)
[![Manual ES/EN](https://img.shields.io/badge/docs-Manual%20ES%2FEN-1f6feb?style=for-the-badge)](https://4brewebs.github.io/OnYX/)
[![Rust](https://img.shields.io/badge/rust-1.85%20%E2%80%A2%20edition%202024-orange)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](LICENSE-MIT)

</div>

> 🇪🇸 **[Leer este README en español](README_es.md)**

---

Most coding assistants remember you in a **mutable chat** — a message array that grows, drifts, and cannot be undone.

**openOnyx** (binary `openonyx`) does something different. Every read, edit, command, approval, and token is recorded in a **deterministic graph** over a tick clock. Your session is not a conversation: it is a **timeline**. You can scrub it, branch it, freeze it and inspect it, and replay it offline — bit-for-bit, zero network, zero disk.

The timeline is the product:

- ⏱ **Time travel** — milestone snapshots (`snapshots.onyxpack`), `/rewind`, `/fork`, `chat --resume --tick`, and transactional `/undo` that never moves `HEAD` or your staging index.
- ⏸ **TimeFreeze debugger** — pause the agent at any tick (`Alt+←/→`, `Ctrl+T` in the TUI; the `#tick-pill` in the Web UI), step through ticks with zero tokens, run sandboxed `!cmd` while time is frozen, and perform memory surgery on the frozen graph — 100 % ephemeral until you confirm the branch.
- 🔁 **Deterministic replay** — `ONYXTR2` transcripts replay with **0 network calls and 0 disk writes**; `openonyx bench` compares live and replayed models from the *identical* tick.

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

```bash
# Install (requires Rust ≥ 1.85 and git on PATH)
cargo install open-onyx
# From source (repo root): cargo install --path open-onyx

# Pick any provider
$env:GEMINI_API_KEY  = "..."    # Google AI Studio        (PowerShell)
# export GEMINI_API_KEY="..."   # Linux / macOS
# --provider openai  → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic → native Messages API (prompt caching + extended thinking)

openonyx chat --auto-save
```

Thirty-second tour: `Tab` toggles **PLAN**/**BUILD** (Plan is unconditionally read-only) · approve or deny the diff previews (`y`/`n`) · `/undo` reverts the last effect transactionally · `Alt+←`/`Alt+→` scrubs time · `F1..F5` switches views (Chat, Agents, Sprout, Plan & Diff, Timeline) · `Ctrl+K` opens the command palette · `!cmd` runs a sandboxed command even mid-freeze.

Full walkthrough: [01 · First Steps](docs/manual/01-first-steps.md) (EN) · [01 · Primeros pasos](docs/manual/01-primeros-pasos.md) (ES)

## Feature map

| Area | What you get | Read |
| --- | --- | --- |
| Time travel & TimeFreeze | `snapshots.onyxpack`, `/rewind`, `/fork`, `/undo`, `--resume --tick`, the interactive time debugger (TUI & Web parity), offline `ONYXTR2` replay, `inspect` | [04](docs/manual/04-time-travel-snapshots-and-forking.md) |
| Multi-agent & subagents | `spawn_agent` multi-agent TUI, async `spawn_subagent` in isolated worktrees, `subagent_status` / `subagent_merge` / `subagent_discard`, external CLI harness drivers, `openonyx bench` multi-model comparison | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| TUI 2.0 | Modular `F1..F5` views, `Ctrl+K` palette, live `provider/model` header & telemetry, tiered context with `/compact [focus]`, hot-swappable LLM targets (`/profile`, `/provider`, `/model`, `/effort`) | [02](docs/manual/02-tui-and-daily-workflow.md) |
| Web PWA & Glass-Box Graph | `openonyx serve` (mobile-first PWA, `blake3` auth, SSE), the isolated `/graph` viewer with lazy SSE (RAII cap 4), read-only API, Time-Travel scrubber | [02](docs/manual/02-tui-and-daily-workflow.md) |
| Security & sandbox | Modes, `deny > ask > allow`, Workspace Trust (`openonyx trust`), OS sandbox profiles, honest Windows badge + `--auto-approve` hard gate, Control Plane RO, `env_clear()`, hardened `serve` | [03](docs/manual/03-modes-permissions-and-sandbox.md) |
| Scent 2.0 | 7-language AST index, `scent_outline` / `scent_impact` / `scent_references`, `scent` CLI, Scent-Heated Approvals & merge | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| Sprout | `sprout.toml` process/container services with probes, `service_*` tools, `F3` live panel | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| MCP | `[mcp.servers.<name>]` (stdio + HTTP) as approval-gated `mcp__*` tools, per-server failure isolation, `doctor` audit | [03](docs/manual/03-modes-permissions-and-sandbox.md) |
| Verify-on-Edit | `[[verify.rules]]` run after each `fs_edit`/`fs_write` in the sandbox; `[verify: PASS/FAIL/BLOCKED]` injected into the observation | [05](docs/manual/05-tools-scent-sprout-and-skills.md) |
| Providers & skills | Gemini / OpenAI-compatible (incl. Ollama, vLLM, LM Studio) / native Anthropic; `ONYX.md` / `AGENTS.md` instructions; custom skills | [01](docs/manual/01-first-steps.md) |

## Security, honestly stated

- **Modes.** `PLAN` blocks every mutation unconditionally (even `allow` rules, even `--auto-approve`); `BUILD` is the working mode; `EXPLORE` is read-only analysis.
- **Permissions.** Declarative `.onyx/config.toml` with precedence `deny > ask > allow`. `deny` rules survive `--auto-approve` (only `--ignore-deny` bypasses them).
- **Workspace Trust.** Project config relaxations and `sprout.toml` are gated by `blake3` hashes you approve with `openonyx trust` — a tampered config is ignored, not honored.
- **OS sandbox.** `workspace-write` (default; `bwrap`/`sandbox-exec` where available), `strict-container` (docker/podman), `off`. The TUI badge is **honest about what the host can do**: on Windows `workspace-write` runs as `env+job (no-FS)` (no kernel FS isolation) and `--auto-approve` is **refused at startup** on that combination unless you explicitly pass `--allow-unconfined-auto-approve`.
- **Control plane.** `.onyx/config.toml`, `.onyx/vault/**`, `.git/hooks/**`, `.git/config`, and `.env*` are read-only for agent effects.
- **`serve` hardening.** Strict bounded HTTP parser, login rate limiting (per-IP + global), `Sec-Fetch-Site` CSRF guard, strict CSP, explicit `--cors-origin`, opt-in `--allowed-hosts`, and `--behind-tls` exposed/secure mode.

Full model and tuning: [03 · Modes, Permissions & OS Sandbox](docs/manual/03-modes-permissions-and-sandbox.md)

## Architecture

```
┌──────────────────────────────────────────────────────────────┐
│  open-onyx · `openonyx`                                       │
│  CLI · TUI (ratatui) · Web PWA (pure-std HTTP/1.1 + SSE)     │
├──────────────────────────────────────────────────────────────┤
│  onyx-workspace                                               │
│  policy · permissions · OS sandbox · tools · subagents       │
│  sprout · MCP client · Git checkpoints · Workspace Trust     │
├──────────────────────────────────────────────────────────────┤
│  onyx-soul-agents · AgentHost runtime · bridges · replay     │
├──────────────────────────────────────────────────────────────┤
│  onyx-soul · onyx-core · deterministic microkernel           │
│  EAV world graph + tick clock + sealed ONYXTR2 transcripts   │
└──────────────────────────────────────────────────────────────┘
  + onyx-scent · Scent 2.0 multilanguage AST engine (7 languages)
```

Per-crate technical READMEs: [`open-onyx`](open-onyx/README.md) · [`onyx-workspace`](onyx-workspace/README.md)

## Documentation

- 📘 **[User Manual (EN)](https://4brewebs.github.io/OnYX/)** · **[Manual de Usuario (ES)](https://4brewebs.github.io/OnYX/)** — six chapters, from first steps to the full CLI reference.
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

**Rewind is a feature.** ⏱

</div>

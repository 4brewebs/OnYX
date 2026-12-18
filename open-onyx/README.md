# open-onyx (`openonyx`)

**The deterministic coding agent where time is a first-class citizen.**

`openonyx` is the CLI, TUI, and embedded Web PWA harness of the [OnYX](https://github.com/4brewebs/OnYX) workspace. Every read, edit, command, approval, and token is recorded in a deterministic EAV graph over a tick clock — so your session is a **timeline** you can scrub, branch, freeze, and replay offline, bit-for-bit, with zero network and zero disk.

[![crates.io](https://img.shields.io/crates/v/open-onyx.svg)](https://crates.io/crates/open-onyx)
[![docs](https://img.shields.io/badge/docs-Manual%20ES%2FEN-1f6feb?style=for-the-badge)](https://4brewebs.github.io/OnYX/)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/4brewebs/OnYX/blob/main/LICENSE-MIT)

**Full documentation:** [User Manual (EN/ES)](https://4brewebs.github.io/OnYX/) · [Changelog](https://github.com/4brewebs/OnYX/blob/main/CHANGELOG.md) · [Agent Operational Skill](https://github.com/4brewebs/OnYX/blob/main/.onyx/skills/openonyx/SKILL.md)

## Install

```sh
# Requires Rust >= 1.85 and git on PATH
cargo install open-onyx
```

Thirty-second start:

```sh
# Zero-config: starts unconfigured (0 network calls); set provider, model and a
# RAM-only API key in the /llm overlay or the Web modal.
openonyx chat --auto-save

# Or pin a provider/key from the environment
export GEMINI_API_KEY="..."            # or: --provider openai / anthropic, or a local model
openonyx chat --auto-save
```

Inside the TUI: `Tab` toggles PLAN/BUILD · approve diffs with `y`/`n` · `/undo` reverts the last effect transactionally · `Alt+←/→` scrubs time · `Ctrl+T` freezes it (TimeFreeze) · `F1..F5` switches views · `Ctrl+K` opens the command palette · `/llm` opens the LLM setup overlay · `/harness` switches `classic`/`guided`/`free`.

## Highlights

- **Time travel & TimeFreeze** — milestone snapshots (`snapshots.onyxpack`), `/rewind`, `/fork`, `chat --resume --tick`, and an interactive time debugger that pauses the agent at any tick and steps it with **0 tokens** (TUI and Web parity).
- **Deterministic replay & benchmarking** — `ONYXTR2` transcripts replay offline with 0 network calls and 0 disk writes; `openonyx bench` compares live (`--runs <n>`, harness variants `@classic`/`@guided`/`@free`) and replayed models from the *identical* tick in throwaway worktrees.
- **Multi-agent that respects your repo** — async subagents in isolated Git worktrees with Scent-Heated 3-way merge approval; the root `HEAD` and staging index never move until you merge. External CLI harnesses can serve as subagent drivers.
- **Zero-config LLM setup & provider presets** — interactive `chat`/`serve` start in an `unconfigured` state (0 sockets, no implicit provider) and open the `/llm` overlay (TUI) or `#llm-modal` (Web) with built-in presets (Gemini, OpenAI, Anthropic, OpenRouter, OpenCode Go/Console, Ollama, custom), live model discovery, non-secret remembered selection (`~/.onyx/llm_state.json`), RAM-only session keys, profile metadata in `~/.onyx/config.toml`, and `POST /api/v1/llm/config`.
- **Security that tells the truth** — PLAN/BUILD/EXPLORE modes, `deny > ask > allow` permissions, `blake3` Workspace Trust, `env_clear()` + OS sandbox with honest badges and a hard gate that refuses `--auto-approve` when the sandbox cannot actually confine the filesystem (Windows).
- **Web PWA with zero runtime** — `openonyx serve`: a pure-`std` HTTP/1.1 + SSE server (0 `tokio`) with a hardened auth/CSRF/rate-limiting stack, a live **Workspace On disk** panel (`/api/v1/workspace/{status,diff}`, ADE-style Git tree, redacted modal diff inspector) and the **Glass-Box Graph** viewer (Lanes / List / Classic, semantic zoom, time-travel scrubber).
- **28 agent tools** — reading/coordination, mutations with Git checkpoints (including transactional multi-file `fs_batch_edit` and `fs_delete`), replayable `context_edit`, read-only `timeline_info` lineage, Scent AST navigation, Sprout services, MCP dynamic tools and async subagents.
- **Harnesses & context control** — `classic` (default), `guided` (`localise → repair → validate`), and opt-in `free` (`shell_exec`-only, sandbox-gated) harnesses switchable at turn boundaries via `/harness`, paired with token-based auto-compaction, per-turn `[meter]` telemetry, and orphan tool-call repair on restore.
- **Semantic navigation** — Scent 2.0: a 7-language AST index (`.onyx/scent.idx`) powering `scent_outline`, `scent_impact`, and `scent_references`.
- **Local infrastructure under your hand** — `sprout.toml` orchestrates local processes and containers with real health probes, sandboxed and permission-gated.
- **Three provider families** — Gemini (default), any OpenAI-compatible endpoint (OpenAI, OpenRouter, OpenCode Go/Console, Ollama, vLLM, LM Studio), and the native Anthropic Messages API (prompt caching + extended thinking).

## Subcommands

```text
openonyx chat [--workspace <dir>] [--provider <gemini|openai|anthropic>] [--model <name>] [--effort <low|medium|high>] [--thinking-budget <tokens>] [--api-base <url>] [--allow-custom-auth-host] [--trust-workspace] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--auto-approve] [--allow-unconfined-auto-approve] [--ignore-deny] [--max-steps <n>] [--max-subagents <n>] [--shell-timeout <secs>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--auto-save] [--save-transcript <file> | --record <file>] [--snapshot-dir <dir>] [--snapshot-every <n>] [--max-snapshots <n>] [--resume <dir> [--tick <n>] [--fork-dir <dir>] [--truncate-future]]
openonyx run <goal> [same options as chat, without --resume]
openonyx replay <transcript> [--workspace <dir>] [--snapshot-dir <dir>] [--snapshot-every <n>] [--max-snapshots <n>]
openonyx inspect <snapshot_dir> [--tick <n>] [--list] [--json]
openonyx rewind <snapshot_dir> <tick> [--transcript <file>] [--interactive | --tui] [--fork-dir <dir>] [--truncate-future] [--dry-run] [LLM/sandbox options]
openonyx bench --snapshot-dir <dir> --tick <n> --models <list> [--runs <n>] [--goal <text>] [--verify <cmd>] [--out <file.json>] [--max-steps <n>] [sandbox/LLM options]
openonyx doctor [--workspace <dir>] [--snapshot-dir <dir>] [--transcript <file>]
openonyx trust [--workspace <dir>] [add | list | check | revoke]
openonyx serve [--bind <ip:port>] [--api-key <key>] [--cors-origin <origin>] [--behind-tls] [--allowed-hosts <a,b>] [LLM/sandbox options] [--resume <dir> [--tick <n>]]
openonyx [--help | -h | --version | -V]
```

Run `openonyx --help` for the complete reference (flags, TUI controls, slash commands, environment variables) or see [manual chapter 06](https://github.com/4brewebs/OnYX/blob/main/docs/manual/06-cli-reference-and-troubleshooting.md).

## Key flags

| Flag | What it does |
| --- | --- |
| `--provider` / `--model` / `--effort` | LLM target (defaults: `gemini-4-hydrogen`, `gpt-4o`, `claude-sonnet-4-5`). Hot-swappable mid-session with `/profile`, `/provider`, `/model`, `/effort` and `[[llm_profiles]]`; interactive `chat`/`serve` start `unconfigured` when nothing is configured (`/llm` overlay or Web modal). |
| `--api-base` | Custom endpoint (`http://` on loopback only; official preset hosts `openrouter.ai` and `opencode.ai` work over HTTPS, while other remote hosts require `https://` + `--allow-custom-auth-host`). |
| `--sandbox <off\|workspace-write\|strict-container>` | OS sandbox profile for `shell_exec` (`env_clear()`, Control Plane read-only, process-tree RAII cleanup). |
| `--sandbox-net <offline\|localhost\|unrestricted>` | Network policy inside the sandbox (default `offline`). |
| `--auto-approve` | Unattended mode: skips interactive approvals (`deny` rules still apply; sandbox auto-elevates from `off`). Refused at startup on Windows `workspace-write` unless `--allow-unconfined-auto-approve`. |
| `--auto-save` / `--snapshot-dir` | Centralized session vault: `snapshots.onyxpack` + `ONYXTR2` transcript together under `.onyx/vault/<session>/` (git-ignored). |
| `--resume <dir> [--tick <n>]` | Resume the latest milestone or fork from a historical tick (non-destructive by default; `--truncate-future` opts in to in-place truncation). |
| `--llm-timeout-connect` / `--llm-timeout-read` | Bounded provider timeouts (defaults `30s` / `120s`) — a silent provider fails the turn instead of hanging the session. |

## Windows, honestly stated

On Windows, `workspace-write` runs as `env+job (no-FS)`: environment sanitization and Win32 Job Objects, but **no kernel filesystem/network isolation**. The TUI badge, `doctor`, and approval prompts say so plainly, and `openonyx` **refuses to start with `--auto-approve`** on that combination — unless you explicitly pass `--allow-unconfined-auto-approve` or use `--sandbox strict-container` (Docker/Podman in `PATH`).

## Session vault & snapshots

`--auto-save` (or `ONYX_AUTO_SAVE=1`) stores each session under `<workspace>/.onyx/vault/<YYYYMMDD-HHMMSS>_<model>[_<branch|goal>]/` with `snapshots.onyxpack` (zlib-compressed milestones with FNV-1a checksums and truncated-tail crash tolerance) and the deterministic transcript side by side. Short names passed to `--snapshot-dir` / `--record` / `--resume` / `inspect` / `rewind` / `replay` / `doctor` resolve transparently inside the vault.

## Architecture

`open-onyx` keeps all external concurrency, HTTP, terminal I/O, and disk mutation inside platform adapters; deterministic graph transitions live in OnYX systems:

```
open-onyx · CLI · TUI (ratatui) · Web PWA (pure-std HTTP/1.1 + SSE, 0 tokio)
└── onyx-workspace · policy · permissions · OS sandbox · tools · subagents
    · sprout · MCP client · Git checkpoints · Workspace Trust
└── onyx-soul-agents · AgentHost runtime · bridges · replay
└── onyx-soul · onyx-core · deterministic EAV microkernel + tick clock
    + onyx-scent · 7-language AST engine (Scent 2.0)
```

Per-crate details: [`onyx-workspace`](https://github.com/4brewebs/OnYX/tree/main/onyx-workspace) · [`onyx-soul-agents`](https://github.com/4brewebs/OnYX/tree/main/onyx-soul-agents) · [`onyx-scent`](https://github.com/4brewebs/OnYX/tree/main/onyx-scent) · [`onyx-soul`](https://github.com/4brewebs/OnYX/tree/main/onyx-soul) · [`onyx-core`](https://github.com/4brewebs/OnYX/tree/main/onyx-core)

## License

Licensed under either of [MIT license](https://github.com/4brewebs/OnYX/blob/main/LICENSE-MIT) or [Apache License, Version 2.0](https://github.com/4brewebs/OnYX/blob/main/LICENSE-APACHE) at your option.

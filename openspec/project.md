# Project Context

> OpenSpec 2.x reads project context from `openspec/config.yaml` (`context:` and `rules:`),
> which is injected into every artifact. This file is the human-readable version of the same
> context, kept because the 0.2.1 brief asked for it. If the two disagree, `config.yaml` wins.
> (OpenSpec migration guide: "`openspec/project.md` — migrate to `config.yaml`".)

## Purpose

OnYX is a deterministic agent runtime in Rust. Its binary `openonyx` runs a coding agent over a
workspace (TUI, `serve` web PWA, `replay`, `inspect`, `rewind`, `doctor`, `bench`). Release 0.2.1
adds the "Workspace · On disk" view in the web chat, collapsed side panels, a readable 2D-lanes
graph (with the v0.2.0 SVG view kept as "Classic"), and three fixes that block the tag
(FIX-100, FIX-101, FIX-102), plus the small trust-store escape fix (FIX-103, does not block the tag).

## Tech Stack

- Rust 1.85.1 (`rust-toolchain.toml`), edition 2024, `resolver = "3"` (`Cargo.toml:20-24`).
- Workspace members: `onyx-core`, `onyx-soul`, `onyx-soul-agents`, `onyx-scent`,
  `onyx-workspace`, `open-onyx`, `onyx-example-app`, `onyx-example-agents`.
- Web server: pure `std` (`TcpListener`, threads, `Mutex`/`Condvar`) plus the existing
  workspace crates `serde`, `serde_json`, `blake3` (`open-onyx/src/web.rs:1-12`).
- PWA: vanilla HTML/CSS/JS in `open-onyx/web/`, embedded with `include_str!`
  (`open-onyx/src/web.rs:78-86`), strict CSP with Trusted Types (`web.rs:88`).
- git is a runtime dependency (checkpoints, worktrees, doctor).
- Docs: mdBook in `docs/` (`.github/workflows/docs.yml`, `mdbook build docs`).

## Project Conventions

### Architecture

- The brain is synchronous and deterministic: `Tick { n }` is the clock, systems see only
  `Ctx`, every change returns as an `OnyxEvent`. Concurrency, git, HTTP and model calls live in
  adapters (`open-onyx`, `onyx-workspace`). Each soul is independent of other souls.
- Zero external dependencies in `onyx-core` and the souls. **No new crates anywhere** in 0.2.1
  (not even dev-dependencies). **No new `unsafe`** in production code.
- Web features are web-layer only: no new `OnyxEvent`, system or graph attribute for 0.2.1.

### Code style

- `cargo fmt`, `cargo clippy -- -D warnings`. Existing code comments are often in Spanish;
  new comments may be in English or Spanish, consistently within a file.
- DOM only through `createElement` + `textContent` + `setAttribute`; never `innerHTML`,
  `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval`, `new Function`, or `style=""`.
- Never colour alone: each state has a word and a shape or sign.

### Testing

- Every change lands its tests in the same commit group. Tests fail for one reason and are
  named after the behaviour. No fixed sleeps: wait for a condition with a deadline.
- Integration tests use the real binary (`ServeGuard`, `TempWorkspace`, `FakeOpenAi` in
  `open-onyx/tests/common*/`). Git-based tests create a real `git init` repo.
- Front tests: Chrome headless only (D-12), see change `add-front-browser-tests-chrome`.
- Verify commands, identical to CI (`.github/workflows/ci.yml`):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Git workflow

- Work branch: `develop` (created from `add4345`). One OpenSpec change per branch or PR when
  practical; one commit per task group.
- Commit author email: `lmserrano@minsait.com`.
- **No push, merge, force-push, tag, crate publish or deploy without Lucas's explicit OK.**
  Never rewrite published history.
- Adolfo reviews every commit before it is proposed to Lucas.

## Domain Context

- **Tick**: the session's logical clock. **Rewind / undo**: restore the workspace to a git tree
  checkpoint recorded with a tool effect. **Time debugger**: freeze, scrub and branch from a past
  tick (`open-onyx/src/time_debug.rs`).
- **Root agent**: an agent without an `agent.parent` link. Several can exist.
- **Glass-Box Graph**: projection of the agent graph to `onyx.graph.topology.v1` JSON, streamed
  over SSE to `/graph`.
- **Sandbox modes**: `off`, `workspace-write` (bwrap on Linux), `strict-container`; limits
  `max_pids`, `max_memory_mb` (`onyx-workspace/src/sandbox.rs`).

## Team and roles (release 0.2.1)

| Who | Role |
| :--- | :--- |
| Lucas | Product owner. Decides product questions; only he approves push, merge, tag, publish. |
| Lince | Architect, server/sandbox/workspace changes; voice of `develop`. |
| Vitral | Architect, front/PWA changes (collapsed panels, graph lanes, list, classic, chat block). |
| External coding agents | Implement the changes from these specs. |
| Adolfo | Reviews every commit. |
| Forja | Writes behaviour tests (red first) and end-to-end acceptance. |
| Esclavo | CI, toolchain, branches, release workflow. |
| Colorado | Agent/harness advisor; manual acceptance harness. |

## Important Constraints

- Threat model: `openonyx serve` may be exposed on a VPS. Server changes keep auth, CSRF and
  Fetch Metadata guards, and never return secrets (scrub on the server).
- Honest documentation: only implemented behaviour is documented as current.

## External Dependencies

- `git` (>= 2.38 for worktree merges), `bwrap` on Linux for `workspace-write`, Chrome/Chromium
  for front tests in CI (preinstalled on GitHub-hosted runners).

## Sources

- Panel/graph/server: `SDD-workspace-panel.md` v3 (Lince). Fixes: `SDD-fixes.md` (FIX-100..103).
- Front: Vitral's `SDD-pwa-paneles-plegados.md` rev 4 (SDD-P) and `SDD-grafo-carriles.md` rev 4
  (SDD-G).

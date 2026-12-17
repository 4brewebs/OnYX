# Proposal: SDD-nextlevel (OnYX Headless Engine & Onyx Curia Startup Factory Architecture)

**Owner:** Lucas (Product Owner) · Lince (Engine/Workspace/Control Plane) · Vitral (Experience/Accessibility).
**Release:** 0.3.0+ (OnYX Open Core) & Onyx Curia 1.0 (Closed-Source Commercial Product).
**Status:** Macro SDD — architectural master proposal ready for review and phased execution.
**Source:** First-principles strategic review of OnYX v0.2.1 (`onyx-core`, `onyx-soul-agents`, `onyx-workspace`, `onyx-scent`, `open-onyx`) plus pending OpenSpec proposals [`proposal1`](../proposal1/proposal.md) and [`proposal2`](../proposal2/proposal.md).

---

## Why

OnYX (`v0.2.1`) already possesses an exceptional deterministic agent microkernel: a synchronous tick clock (`Tick { n }`), canonical EAV world graph (`AgentGraph`), bit-identical offline `ONYXTR2` replay, `TimeFreeze` debugging, Git-native checkpoints and TOCTOU-checked 3-way `git merge-tree` worktrees, 7-language AST impact heat (`onyx-scent`), OS sandboxing with honest capability badges, `blake3` Workspace Trust, MCP, Sprout, and a hardened pure-`std` Web PWA.

However, OnYX today is an **auditable single-session agent with child worktrees**, not a **multi-tenant software-factory operating system**:
1. `openonyx serve` couples one HTTP/SSE process 1:1 to a single `AgentHost`, one `workspace_root`, a single ephemeral `active_approval` slot, and in-RAM auth sessions (cap 16).
2. `ONYXTR2` transcripts flush only on clean exit; telemetry and cost live only in RAM; there is no durable multi-mission database, fleet scheduler, or external deduplication frontier over `OperationKey` (`onyx-soul-agents/src/operation.rs`).
3. To lead the 2027 industry beyond Devin/Orca/T3, the next leap is **not** making a single chat window smarter — it is **encapsulating `openOnyx` as a deterministic headless worker engine** underneath a professional, multi-tenant, **50+ parallel-agent Startup Factory & Command Center** called **`Onyx Curia`** (short name: **`Curia`**, hexagonal onyx brand mark).

### The Open-Core / Commercial Split

| Layer | Repository & License | Business Model | Responsibility |
| --- | --- | --- | --- |
| **OnYX / `openOnyx`** | `S:\sources\OnYX` (`MIT OR Apache-2.0`, Open Source) | Free forever | Deterministic Data Plane (`onyx-core`, `onyx-soul*`, `onyx-scent`, `onyx-workspace`, `open-onyx`) + open headless worker protocol (`onyx-engine-proto`, `openonyx engine`). Zero contamination of the kernel and zero bundled task-board UI. |
| **`Onyx Curia` (`Curia`)** | Separate private repository (Closed Source) | **One-time purchase** on Desktop, Smartphone & Smartwatch stores. **No subscription.** | "The Father of Everything": Professional Software Development Environment, Operations Center & Startup Factory. Owns the ACID DB (SQLite WAL), Multi-Tenant Startup isolation, **Native Rust Sprint Kanban & DAG Task Board** (personal & sprint views, asymmetric human approval gates, subgraph `YOLO up to here` / `STOP before`), **Parent Orchestrator + 50+ parallel agent fleet**, **The Plaza** (structured inter-agent commons), Speculative Merge Arbiter, silent-by-default **Bounded-YOLO (`L4`)** cockpit, on-demand Glass-Box Graph / TimeFreeze / Rewind, and native multi-platform apps (Desktop, iOS/Android, watchOS/WearOS). Local-First / BYO-Compute / BYO-Keys to keep recurring vendor cost near zero. |

---

## What Changes

### Part A — Open-Source Deliverables in `S:\sources\OnYX` (Open Core Engine)

1. **Harness Foundations (`proposal1` + `proposal2` critical slices)**:
   - Deterministic orphan tool-call repair on crash/restore (`agent-turn-recovery`).
   - Cache-safe per-turn `[meter]` projection with wall-time entering strictly via `Ingress` (`agent-turn-meter`).
   - Honest optional model pricing (`Option<f64>`, `unknown` never `0.0`), context window limits, and token-budget compaction (`llm-model-limits`, `context-token-budget`).
   - Opt-in `guided` (`localise → repair → validate`), `classic`, and `free` harness profiles with runtime `/harness` switch (`agent-guided-profile`, `agent-harness-switch`, `tool-call-validation`) — enabling 45 cheap `guided` workers + 5 frontier orchestrators per startup.
2. **Open Worker Protocol crate (`onyx-engine-proto`, wire `onyx.engine.v1`)**:
   - Versioned, pure-`serde` NDJSON/JSON contract (`EngineStartSpec`, `EngineEvent`, `EngineCommand`) usable by `Onyx Curia` or any third-party orchestrator.
   - **Silent-by-default** (`stream_tokens = false`): emits only compact structured milestones, telemetry, scrubbed approvals anchored to `OperationKey`, Plaza ops, and sealed artifacts — eliminating noisy token streams across 50 parallel workers.
3. **Headless Worker Mode (`openonyx engine`)**:
   - `openonyx engine --stdio` (zero-port OS pipes for high-density local fleets) and `--bind <loopback>` (pure-`std` HTTP/SSE for remote/container runners).
   - Executes a dedicated empty-graph tick-0 `begin_event` (`ExecutionRoot` + `AgentBirth` from `onyx-soul-agents/src/root.rs`), persists `engine.manifest.json` for deterministic offline replay, validates `execution_root(...)` before emitting approvals, and anchors `OperationKey` + `branch_epoch` + `descriptor_hash` across crashes, rewinds, and remote approvals.
   - Supports **multiple concurrent pending approvals** per worker, **incremental checksummed `transcript.tr.wal` + `sync_data()` `snapshots.onyxpack` flushing** (with streaming header scan & bounded zlib decompression), uniform `is_hard_fs_net_isolated` honesty gates (covering both Windows `env+job (no-FS)` and Linux `env+pgid` without `bwrap`), and `< 250 ms` `Kill` teardown via `ProcessJob`.
4. **On-Demand Forensic RPCs**:
   - `QueryGraphTopology`, `QueryWorkspaceDiff`, `TimeFreeze`, `Rewind`, and `Fork` executed strictly when requested by the orchestrator — zero idle overhead while the fleet runs at full speed.
5. **Generic Plaza Tool Bridge (`plaza_*`)**:
   - Opt-in (`--enable-plaza`), orchestrator-agnostic tools (`plaza_post`, `plaza_query`, `plaza_claim_lock`, `plaza_handoff`) + Parent Orchestrator `PlazaInbound` directives, recorded in `ONYXTR2` for 100% deterministic offline replay.
6. **Fleet Worktree & Merge-Arbiter Primitives (`onyx-workspace`)**:
   - Controlled shared build-cache env passthrough (`CARGO_TARGET_DIR`, `RUSTC_WRAPPER`, `PNPM_STORE_DIR`, `UV_CACHE_DIR`) inside sandboxed worktrees so 50 parallel workers do not duplicate gigabytes of build artifacts.
   - Hardened Git (`FIX-102`: `core.hooksPath=<null>`, `commit.gpgsign=false`, `--no-ext-diff`) and symlink-safe atomic `merge-preview` / TOCTOU-checked `merge-apply` JSON entrypoints (preserving normalized Control Plane `Deny`, case-insensitive `.git` guards, Unix `+x` bits, and Governance `Ask` classification).

### Part B — Closed-Source Reference Specification (`Onyx Curia` Private Repository)

7. **Multi-Tenant Startup Factory & Operations Center Control Plane**:
   - Embedded ACID **SQLite WAL + FTS5** database storing isolated tenants (multiple startups running in parallel), projects, **personal & mission sprints**, missions, task DAGs & timeline notes, 50-agent leases, **The Plaza**, advisory AST/file locks, speculative merge queue, approvals, tamper-evident `blake3` hash-chained audit log, paired devices, eval runs, Agent SBOMs, and pointers to OnYX vaults.
   - **Native Rust Sprint Kanban & DAG Task Board ("Curia Board")**: personal + sprint-style Kanban and topological swimlane DAG built natively in `curia-core` (zero Python/flat-JSON locks), enforcing asymmetric Human-in-the-Loop authority (`proposed → todo/blocked → doing → waiting_for_you → review → done`), **subgraph `YOLO up to here` & `STOP before`** visual controls wired to `L4`, transitive edge reduction + auto-folded `done` stubs, continuous `Review` triage flow, global `Waiting for you` escalation bell, and optional read-only HTML / `kanvas.json` import-export interop.
   - **Parent Orchestrator Agent** always at the root of every startup/mission, delegating to squads and moderating The Plaza to prevent $O(N^2)$ token storms.
   - **Default Bounded-YOLO (`L4`)** fast path inside real OS/OCI sandboxes (`is_hard_fs_net_isolated == true`) with hard spend/time/blast-radius caps, honest refusal on unconfined hosts (Windows `env+job (no-FS)` AND Linux `env+pgid` without `bwrap`), and **exception-only human escalation**.
   - **Native Multi-Platform Experience Plane** (`curia-core` Rust + `UniFFI` → **GPUI** 120 FPS Desktop Command Center + ultra-thin native **SwiftUI** iOS/watchOS & **Kotlin Compose** Android/WearOS; Flutter + `flutter_rust_bridge` documented as single-codebase alternative).
   - **Accessibility & Security**: Protanomaly-safe cues everywhere (glyph + shape + word, never colour alone), device-bound cryptographic approvals (`Ed25519` / WebAuthn Passkeys), anti-replay nonces, step-up confirmation for `Critical` actions, and Global/Tenant/Mission Kill Switch.

### Out of Scope / Anti-Goals

- **Never** adding network sockets, schedulers, databases, wall clocks, or `tokio` inside `onyx-core`, `onyx-soul`, or `onyx-soul-agents` (permanently 0 external dependencies).
- **Never** putting proprietary `Onyx Curia` UI, Kanban/sprint board state, StoreKit/Play Billing, or closed-source orchestrator code inside `S:\sources\OnYX`.
- **Never** permitting unbounded global YOLO or silently weakening `Deny > Ask > Allow` / Workspace Trust / honest Windows sandbox refusal.
- **Never** breaking existing `openonyx serve`, `ONYXAG\x01\0`, `ONYXTR1`/`ONYXTR2`, `ONYXPK1`, or `Reply` v1/v2/v3 wire formats.

---

## Capabilities

### New Capabilities (Open-Source `OnYX` Repo)
- `engine-protocol`: Versioned `onyx.engine.v1` NDJSON/JSON wire contract (`onyx-engine-proto`) with silent-by-default events and `OperationKey` idempotency anchoring.
- `headless-worker-engine`: `openonyx engine` headless worker runtime (`--stdio` and loopback HTTP/SSE) with `ExecutionRoot` binding, multi-approval queues, incremental `ONYXTR2` durability, and `< 250 ms` Kill Switch.
- `on-demand-forensics`: Zero-idle-overhead RPCs for Glass-Box Graph topology, workspace diffs, `TimeFreeze`, `Rewind`, and `Fork` on live or paused workers.
- `plaza-tool-bridge`: Orchestrator-agnostic `plaza_*` tools and Parent Orchestrator `PlazaInbound` directives with deterministic `ONYXTR2` replay fidelity.
- `fleet-worktree-and-merge-arbiter`: Shared build-cache passthrough for high-density parallel worktrees plus standalone JSON 3-way merge preview/apply primitives.

### New Reference Contract (`Onyx Curia` Commercial Layer)
- `onyx-curia-orchestrator-contract`: Normative multi-tenant Startup Factory & Operations Center architecture (SQLite WAL schema, Native Rust Sprint Kanban & DAG Board with asymmetric HITL gates and subgraph `YOLO up to here`/`STOP before`, 50-agent Fleet Scheduler, Parent Orchestrator + The Plaza, Speculative Merge Arbiter, Bounded-YOLO `L4` & Risk Scoring, Device-Bound Remote Approvals, Core-First Native Desktop/Mobile/Watch UX, and Local-First One-Time Purchase economics).

### Dependent / Incorporated Capabilities
- Depends on `proposal1`: `agent-turn-recovery`, `agent-turn-meter` (and later `agent-context-edits`, `agent-free-profile`).
- Depends on `proposal2`: `llm-model-limits`, `context-token-budget`, `tool-call-validation`, `agent-guided-profile`, `agent-harness-switch`, `bench-solved-task-metrics`.

---

## Impact

- **Open-Source `S:\sources\OnYX` crates**:
  - `[NEW] onyx-engine-proto` (deps: `serde`, `serde_json`, `blake3` only — **0 new external crates**).
  - `[MODIFY] onyx-workspace`: `plaza_bridge.rs`, `worktree.rs` (shared cache passthrough + JSON merge-arbiter helpers), `llm_profile.rs` (`proposal2` limits/pricing).
  - `[MODIFY] open-onyx`: `engine.rs`, `main.rs` (`openonyx engine` + `merge-preview`/`merge-apply` subcommands), `pack.rs` (incremental transcript/pack flush), `context.rs` (`proposal1`/`proposal2` meter & optional cost), `time_debug.rs` (orphan recovery).
  - `[UNTOUCHED] onyx-core`, `onyx-soul`, `onyx-soul-agents` (zero new dependencies; `onyx-soul-agents/src/bridge.rs` may add a pure-`std` incremental append helper without changing `ONYXTR2` wire format).
- **Closed-Source `Onyx Curia` repository (new private workspace)**:
  - Consumes `onyx-engine-proto` (MIT/Apache-2.0) and spawns/embeds `openonyx engine` as its deterministic worker data plane.
  - Introduces `curia-core` (Rust + SQLite WAL + Sprint/Kanban/DAG board engine + `UniFFI`), `curia-daemon`, `curia-desktop` (GPUI or Flutter), `curia-ios` / `curia-watchos` (SwiftUI), and `curia-android` / `curia-wearos` (Kotlin Compose).
- **CI & Verification**: All `S:\sources\OnYX` changes continue to pass `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo tree -p onyx-core -p onyx-soul -p onyx-soul-agents` (0 crates.io deps), `cargo audit`, and `cargo deny check`.

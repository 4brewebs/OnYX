# Proposal: onyx-curia-v1 (Onyx Curia v1.0 — Software Consultancy & Multi-Harness Operations Center)

**Owner:** Lucas (Product Owner) · Lince (Engine/Control Plane/Security) · Vitral (Desktop/Mobile/Watch UX & Accessibility).
**Release:** Onyx Curia 1.0 (Closed-Source Commercial Product · One-Time Purchase, Zero Subscription) + Open-Core `timeline_search` / `QueryTimelineSearch` extension in `OnYX` (`0.3.0+`).
**Status:** Normative v1.0 SDD — ready for review and phased execution.
**Source:** Product vision for **`Onyx Curia`** (short name: **`Curia`**, hexagonal onyx brand mark) built atop the open-source `OnYX` / `openonyx engine` boundary defined in [`SDD-nextlevel`](../SDD-nextlevel/proposal.md).

---

## Why

Modern AI coding tools fall into two broken extremes:
1. **Chat-stream IDEs & agent swarms** burn massive token budgets watching raw text scroll across dozens of parallel chats, lose human alignment silently mid-run ("divergence without compiler errors"), and leave no auditable trail or clean rollback when an agent drifts from the human's intent.
2. **Real-time desktop-control agents** (e.g., Skydive-style continuous video streaming) prove how transformative live voice steering, visual overlays, and instant physical interruption (`Esc×2`) feel — yet streaming continuous desktop video to frontier models is economically ruinous and blind to Git/AST/sandbox guarantees.

**`Onyx Curia` v1.0** introduces a new category: a **Local-First Software Consultancy & Multi-Harness Operations Center** for Linux, Windows, and macOS (with native iOS/Android & watchOS/WearOS companions) where **one operator can run an entire multi-client software studio**:
- **High-level flight deck ("4 Altitudes"):** zoom seamlessly from **Altitude 3 (Consultancy Portfolio)** → **Altitude 2 (Curia Board: Personal/Sprint Kanban + Swimlane DAG + The Plaza)** → **Altitude 1 (Multi-Harness Fleet Hangar)** → **Altitude 0 (On-Demand Glass-Box Graph, TimeFreeze & Agent SBOM)**.
- **Skydive-grade steering — Keyboard/Text first-class, Voice strictly opt-in (zero video burn):** instant contextual steering (`Ctrl+K` / command bar by default; optional Push-to-Talk voice adapter off by default, never required and never gating any feature) injected against compact structured SQLite + active-view state (hundreds of tokens, zero video stream), visual overlays over DAG/diffs/Scent heat, and `< 250 ms` physical interrupt (`Esc×2` / Kill Switch).
- **One shared infrastructure for humble and frontier budgets ("for poor and rich alike"):** the exact same deterministic factory (4 Altitudes, Curia Board, `openonyx engine`, `TimeFreeze`, `timeline_search`, `Scent`, hardened worktrees, Merge Arbiter, Mobile/Watch approvals, Agent SBOM) runs identically on **$0-API local setups** (`Ollama`/`vLLM`/`LM Studio`, 2–4 workers, text-only), **frugal 85/15 hybrid pyramids**, or **high-capital 50+ frontier fleets**. Output quality scales naturally with the models the operator plugs in, never via artificial software paywalls or expensive mandatory features like voice.
- **Zero-token Divergence Surgery (`timeline_search`):** because `openOnyx`'s EAV graph is append-only even after `/compact`, a read-only host tool (`timeline_search`) + Curia's SQLite FTS5 (`timeline_fts`) pinpoints the exact tick where an agent diverged from human intent in ~200–400 tokens (0 tokens spent scanning) without opening `.onyx/vault/**`, enabling surgical `Fork` or human-confirmed `Rewind` instead of 50,000-token Frankenstein patching.

### Repository & Licensing Boundary

| Layer | Repository & License | Responsibility |
| --- | --- | --- |
| **OnYX / `openOnyx`** | `S:\sources\OnYX` (`MIT OR Apache-2.0`, Open Source) | Remains a clean, board-free deterministic worker engine (`onyx-engine-proto`, `openonyx engine`, `Scent`, `TimeFreeze`, hardened worktrees). Adds only the generic read-only `timeline_search` host tool and `QueryTimelineSearch` RPC in `onyx.engine.v1`. |
| **`Onyx Curia` v1.0** | Separate private repository (Closed Source · Major-LTS Perpetual License) | `curia-core` (Rust + SQLite WAL/FTS5 + Curia Board + Multi-Harness Adapters + Policy Lattice + Crypto) + `curia-daemon` + **Desktop Flagship (`Tauri 2` + Svelte 5 + Canvas2D/WebGPU on Linux/Windows/macOS, with clean IPC seam for a future `GPUI` shell)** + native thin **SwiftUI** (iOS/watchOS) & **Kotlin Compose** (Android/WearOS) companions via `UniFFI`. |

### Commercial Licensing & Major-LTS Pricing Model (Zero Subscription)

Bug fixes and security patches for any purchased Major LTS are **always free**. New major features ship in the next Major LTS (`v1 LTS`, `v2 LTS`, …) as an **optional** purchase — users who do not upgrade keep their purchased LTS forever with zero lockout and zero invasive DRM/telemetry:

| Tier | Eligibility | Price | Included |
| --- | --- | --- | --- |
| **Personal & Freelance** | Natural persons (personal use or solo freelancer / *autónomo* **without** an incorporated legal entity) | **29 €** Early Access · **29 €** per Major LTS *(Mobile + Watch store app: **9,99 €** one-time, Watch included free)* | Perpetual Desktop license (Linux + Windows + macOS) for that Major LTS + free bug & security patches forever. |
| **Startup / Company** | Any incorporated legal entity (SL, SA, LLC, Ltd, GmbH, Inc.) / small founder team | **300 €** per Major LTS **or** curated **0.5 % Equity Grant** (by application, structured via 1-page Warrant / SAFE / Phantom Equity) | Perpetual Major LTS license + commercial company invoice + verifiable client **Agent SBOM** deliverables. |
| **Enterprise / Corporation** | Larger teams and corporations | **Custom negotiated** | Multi-seat licensing, private server/VPS deployment, compliance/audit support, and dedicated SLA. |

---

## What Changes

1. **4-Altitude Desktop Cockpit & Skydive-Inspired Contextual Steering (`curia-four-altitudes-cockpit`)**:
   - Unified cross-platform Desktop Command Center (Linux, Windows, macOS) built on `curia-core` (Rust) + `Tauri 2` + Canvas2D/WebGPU DAG/overlay engine, silent by default (`stream_tokens = false`), strictly WCAG AA and severe-protanomaly accessible (`○`/`◇`/`△`/`⬢`).
   - **Keyboard/Text-first Contextual Steering** targeting the Parent Orchestrator with compact structured view state (`<= 2 KiB`, never continuous video), **strictly opt-in Voice input** (off by default, zero feature gating), **visual workspace overlays** (Scent heat halos, DAG path highlights, review annotations), and `< 250 ms` `Esc×2` / Kill Switch halt.
2. **Curia Board — Native Rust Personal/Sprint Kanban & Swimlane DAG (`curia-board-sprint-dag`)**:
   - SQLite WAL-backed personal & sprint boards (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`), asymmetric Human-in-the-Loop lifecycle (`proposed → todo/blocked → doing → waiting_for_you → review → done`), **subgraph `YOLO up to here` & `STOP before`** wired to `L4`, transitive edge reduction, auto-folded `done` stubs, continuous `Review` triage, global `Waiting for you` bell, optimistic-`rev` Undo/Redo, and optional HTML / `kanvas.json` interop.
3. **Multi-Tenant Consultancy & Multi-Harness Orchestrator (`curia-multi-harness-orchestrator`)**:
   - Tenant-isolated client/startup portfolios, Parent Orchestrator + 50+ parallel fleet scheduler with monotonic `lease_epoch` fencing, **The Plaza** typed commons, Speculative Merge Arbiter, and a unified **Harness Adapter Registry** orchestrating `openonyx engine` (first-class deterministic engine) alongside external harnesses (`Claude Code`, `Codex`, `Gemini CLI`, `OpenCode`, `Ollama`/`vLLM`, MCP/A2A) under one Policy Lattice and shared-cache worktrees.
4. **Structural Token Frugality & Budget-Democratic Profiles (`curia-token-frugality-and-budget`)**:
   - Unified infrastructure profiles scaling smoothly from **$0-API Local-Only (`Ollama`/`vLLM`/`LM Studio`)** → **Frugal 85/15 Hybrid Pyramid** (`guided` cheap/local leaf workers → frontier escalation on failure) → **High-Capital 50+ Frontier Fleet**, plus prompt-cache hit-rate telemetry, zero-token local forensics/AST/verify loops, Plaza anti-broadcast guard, honest `Option<f64>` pricing (`unknown` blocks `L4`), and hard per-mission / per-sprint / per-tenant `max_usd` circuit breakers.
5. **Zero-Token Timeline & Divergence Search (`curia-timeline-divergence-search`)**:
   - **Open-Core extension in `OnYX`**: read-only host tool `timeline_search` (sibling to `timeline_info`) scanning in-memory append-only `AgentGraph` (`ws.effect.*`, `ws.effect.symbols`, `agent.memory`, `ws.plan.text`) locally in Rust (0 scan tokens, `scrub_secrets`, `<= 2 KiB` output, `.onyx/vault/**` remains locked) + `QueryTimelineSearch` RPC on `onyx.engine.v1`.
   - **Curia layer**: cross-worker **SQLite FTS5 `timeline_fts`** index enabling instant divergence localization across 50 workers and one-click surgical `Fork` or human-confirmed `Rewind` (workers are strictly forbidden from self-rewinding).
6. **Device-Bound Mobile/Watch Approvals & Local-First Sovereignty (`curia-remote-approvals-and-sovereignty`)**:
   - `Ed25519` / WebAuthn Passkey device pairing over LAN/Tailscale/WireGuard/HTTPS, `(tenant_id, operation_key, branch_epoch)` deduplication frontier + `descriptor_hash` conflict detection, deterministic `RiskAssessment`, mandatory biometric step-up for `Critical` & Global Kill Switch, Watch 1-tap limited to `Low`/`Medium`, optional zero-knowledge E2E wake-up relay, and per-merge **Agent SBOM**.

### Out of Scope / Anti-Goals

- **Never** adding Kanban/sprint board state, desktop UI frameworks, SQLite, or commercial billing code to `S:\sources\OnYX`.
- **Never** streaming continuous raw desktop video to LLMs or requiring paid voice/audio APIs to operate any cockpit workflow (voice is strictly opt-in; text/keyboard steering has 100 % parity).
- **Never** artificially gating core factory infrastructure (Curia Board, TimeFreeze, `timeline_search`, Merge Arbiter, Agent SBOM, multi-tenant isolation) behind high-cost model tiers or subscriptions — humble local hardware and high-capital fleets share the exact same engine.
- **Never** allowing an autonomous worker to execute `/rewind` destructively without human confirmation (only non-destructive `Fork` or a human-confirmed `Rewind` proposal is permitted).
- **Never** allowing `L4` Bounded-YOLO on unconfined sandboxes (`!caps.is_hard_fs_net_isolated(mode)` — including Windows `env+job (no-FS)` and Linux `env+pgid` without `bwrap`) or with `unknown` model pricing.
- **Never** requiring a mandatory vendor cloud subscription to run missions, search timelines, or approve from mobile/watch.

---

## Capabilities

### New Capabilities (`Onyx Curia` v1.0 Commercial Repo)
- `curia-four-altitudes-cockpit`: 4-Altitude Desktop Command Center (Linux/Windows/macOS), silent-by-default HUD, Skydive-inspired push-to-talk contextual voice steering, visual overlays, `< 250 ms` `Esc×2` interrupt, and severe-protanomaly accessibility.
- `curia-board-sprint-dag`: Native Rust personal/sprint Kanban + swimlane DAG over SQLite WAL (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`), asymmetric HITL states, subgraph `YOLO up to here` / `STOP before`, continuous `Review` triage, and optimistic-`rev` Undo/Redo.
- `curia-multi-harness-orchestrator`: Multi-tenant consultancy isolation, Parent Orchestrator + 50-agent Fleet Scheduler, unified Multi-Harness Adapter Registry (`openonyx engine`, Claude Code, Codex, Gemini CLI, OpenCode, Ollama/vLLM, MCP/A2A), The Plaza, and Speculative Merge Arbiter.
- `curia-token-frugality-and-budget`: 85/15 heterogeneous routing, prompt-cache telemetry, zero-token local forensics/verify loops, Plaza anti-broadcast guard, honest optional pricing, and hard multi-scope `max_usd` circuit breakers.
- `curia-remote-approvals-and-sovereignty`: Device-bound cryptographic approvals (`Ed25519`/Passkeys), `(tenant_id, operation_key, branch_epoch)` + `descriptor_hash` frontier, Watch/Mobile exception UX, Local-First one-time-purchase economics, and verifiable Agent SBOMs.

### Shared Open-Core / Commercial Capability
- `curia-timeline-divergence-search`: Open-Core read-only `timeline_search` host tool & `QueryTimelineSearch` RPC (`S:\sources\OnYX`) + Curia cross-worker SQLite FTS5 `timeline_fts` index for zero-token divergence localization and surgical `Fork`/`Rewind`.

---

## Impact

- **Depends on:** [`SDD-nextlevel`](../SDD-nextlevel/proposal.md) (`engine-protocol`, `headless-worker-engine`, `on-demand-forensics`, `plaza-tool-bridge`, `fleet-worktree-and-merge-arbiter`), [`proposal1`](../proposal1/proposal.md), [`proposal2`](../proposal2/proposal.md), and [`atomic-batch-edit`](../atomic-batch-edit/proposal.md).
- **Small Open-Core addition in `S:\sources\OnYX` (0 new crates):**
  - `onyx-workspace/src/tools.rs`: add `timeline_search` schema alongside `timeline_info` (`is_host_timeline_tool`).
  - `open-onyx/src/ops.rs` & `open-onyx/src/session.rs`: implement pure-Rust in-memory `AgentGraph` trace searcher (`timeline_search`) with `scrub_secrets` and strict byte/hit caps.
  - `onyx-engine-proto/src/command.rs`: add `EngineCommand::QueryTimelineSearch { request_id, filter }`.
- **New Private `Onyx Curia` Repository (`onyx-curia`):**
  - `curia-core` (Rust + SQLite WAL/FTS5 + Curia Board + Multi-Harness Adapters + Policy/Risk/Crypto + `UniFFI`)
  - `curia-daemon` (local-first supervisor daemon: LAN/Tailscale/WireGuard API + Push Outbox)
  - `curia-desktop` (`Tauri 2` + Svelte 5 + Canvas2D/WebGPU shell for Linux/Windows/macOS; replaceable view shell over `CuriaViewModel` IPC for optional future `GPUI` shell)
  - `curia-ios` / `curia-watchos` (SwiftUI) and `curia-android` / `curia-wearos` (Kotlin Compose)

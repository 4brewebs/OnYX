# Design: onyx-curia-v1 (Onyx Curia v1.0 — Software Consultancy & Multi-Harness Operations Center)

## Context

`Onyx Curia` (short name: **`Curia`**, hexagonal onyx brand mark) is the commercial, local-first Desktop/Mobile/Watch operations center and software-consultancy factory built on top of the open-source `OnYX` / `openonyx engine` data plane defined in [`SDD-nextlevel`](../SDD-nextlevel/design.md).

Core engineering axioms inherited from `OnYX`:
- **Open Core stays clean**: `S:\sources\OnYX` (`MIT OR Apache-2.0`) keeps `onyx-core`, `onyx-soul`, and `onyx-soul-agents` at **0 external dependencies** and never embeds Kanban/sprint boards, desktop UI frameworks, or commercial billing. The only open-core extension required by `onyx-curia-v1` is the generic read-only `timeline_search` host tool (sibling to `timeline_info` in `onyx-workspace/src/tools.rs`) and `EngineCommand::QueryTimelineSearch` on `onyx.engine.v1`.
- **100 % Rust Brain**: all multi-tenant persistence, DAG/Sprint logic, harness supervision, Policy Lattice, Risk Scoring, cryptographic approval verification, and FTS5 timeline search live inside **`curia-core`** (Rust). UI shells are pure, replaceable projections over typed `CuriaViewModel` snapshots and `CuriaCommand` actions.
- **Severe-protanomaly accessibility everywhere**: zero state may rely on colour alone — every badge, DAG node, risk tier, and status uses a distinct **shape + glyph + text** (`○ LOW / OK`, `◇ MED / ATTENTION`, `△ HIGH / ESCALATION`, `⬢ CRIT / STOP`) at WCAG AA contrast (`>= 4.5:1` text, `>= 3:1` borders/focus), honouring `prefers-reduced-motion` and `forced-colors`.

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph DESK["Desktop Flagship · Linux / Windows / macOS (Tauri 2 + Svelte 5 + Canvas2D/WebGPU · GPUI-Ready Seam)"]
        A3["Altitude 3 · Consultancy Portfolio<br/>Clients/Tenants · Budget vs Spend · Cache Hit %"]
        A2["Altitude 2 · Curia Board &amp; The Plaza<br/>Personal/Sprint Kanban · Swimlane DAG · YOLO/STOP"]
        A1["Altitude 1 · Multi-Harness Hangar<br/>50+ Workers · 85/15 Routing · Merge Queue"]
        A0["Altitude 0 · On-Demand Glass-Box<br/>TimeFreeze (0 tok) · Divergence Search · Scent Heat · SBOM"]
        STEER["Skydive-Style Steering Bar<br/>Text/Keyboard Primary (0 video) · Optional Opt-In Voice · Visual Overlays · Esc×2 Kill"]
    end

    subgraph COMP["Mobile &amp; Smartwatch Companions (UniFFI → SwiftUI / Kotlin Compose)"]
        MOB["iOS / Android<br/>Review Queue · Diff + Biometric Step-Up · Kill Switch"]
        WATCH["watchOS / WearOS<br/>Client Pulse · Spend · 1-Tap Low/Med · Buzz Escalation"]
    end

    subgraph CORE["curia-core &amp; curia-daemon (100% Rust · Local-First · SQLite WAL + FTS5)"]
        VM["Typed IPC Seam (CuriaViewModel / CuriaCommand)<br/>Silent-by-Default Delta Events"]
        BOARD["Curia Board Engine<br/>Sprints · DAG WITH RECURSIVE · HITL Authority · rev Undo"]
        ORCH["Parent Orchestrator + Fleet Scheduler + Token Frugality<br/>85/15 Pyramid · Lease Fencing · Hard max_usd Breakers"]
        SEARCH["Timeline Divergence Engine (SQLite FTS5 timeline_fts)<br/>Cross-Worker 0-Token Search → Surgical Fork / Rewind"]
        SEC["Policy Lattice · L4 Honesty Gate · Ed25519/Passkey Frontier<br/>(tenant_id, operation_key, branch_epoch) + descriptor_hash"]
        DB[("SQLite WAL + FTS5<br/>Multi-Tenant ACID Store + blake3 Audit Chain")]
    end

    subgraph HARNESS["Multi-Harness Hangar (Shared-Cache Worktrees + Speculative Merge Arbiter)"]
        ONYX["openonyx engine (Primary · onyx.engine.v1)<br/>Ticks · TimeFreeze · timeline_search · ONYXTR2 · Scent"]
        EXT["External Harnesses (Pluggable Adapters)<br/>Claude Code · Codex · Gemini CLI · OpenCode · Ollama/vLLM · MCP/A2A"]
    end

    A3 & A2 & A1 & A0 & STEER <--> VM
    MOB & WATCH <-->|"LAN mDNS / Tailscale / WireGuard / E2E Ping"| SEC
    VM <--> BOARD & ORCH & SEARCH & SEC
    BOARD & ORCH & SEARCH & SEC <--> DB
    ORCH <== "onyx.engine.v1 (stdio / loopback)" ==> ONYX
    ORCH <== "HarnessAdapter Trait (sandboxed worktrees)" ==> EXT
```

---

## Decisions

### D-1. Desktop & Multi-Platform UI Stack Decision (Pragmatic Rust-Core Flagship)

| Platform | Chosen v1.0 Stack | Rationale & Future-Proofing |
| --- | --- | --- |
| **Shared Brain** | **`curia-core`** (Rust) + **`curia-daemon`** (Rust) | 100 % of SQLite WAL/FTS5, DAG math, Policy Lattice, Risk Scoring, Harness Adapters, Crypto, and ViewModels live here. Zero logic in UI code. |
| **Desktop (Linux, Windows, macOS)** | **`Tauri 2` + `curia-core` (Rust) + Svelte 5 + Canvas2D/WebGPU** (strict typed `CuriaViewModel` / `CuriaCommand` IPC) | Ships a complex, futuristic, WCAG-AA + keyboard/screen-reader accessible 4-Altitude cockpit (DAG zoom canvas, visual overlays, diff viewer, tables, command palette, voice bar) across **Linux, Windows, and macOS** in months instead of spending a year building text inputs, tables, and OS accessibility trees from scratch in GPUI. Because the IPC contract is strictly ViewModel-driven, a pure-Rust **`GPUI`** shell can replace or coexist with the Tauri shell later with **0 rewrites** in `curia-core`. |
| **Smartphone (iOS / Android)** | Thin native **SwiftUI** (iOS) + **Kotlin Compose** (Android) via **Mozilla `UniFFI`** | Native FaceID/BiometricPrompt step-up, Dynamic Island / Live Activities, instant startup, zero WebView overhead on mobile. |
| **Smartwatch (watchOS / WearOS)** | Thin native **SwiftUI** (watchOS) + **Compose for WearOS** | Glanceable complications/tiles, haptic escalation buzz, 1-tap `Low`/`Medium` approve, and wrist Kill Switch. |

Security hardening for the `Tauri 2` Desktop shell:
- Strict CSP (`default-src 'self'`; zero remote scripts, zero remote telemetry, zero `eval`).
- All filesystem, Git, sandbox, harness, and credential operations execute strictly in Rust (`curia-core` / `curia-daemon`), never directly from JS.
- Desktop communicates with `curia-daemon` via local authenticated IPC/loopback; closing the window keeps `curia-daemon` and active missions running cleanly in the background.

### D-2. The 4-Altitude Flight Deck & Skydive-Inspired Contextual Steering

Instead of scrolling walls of chat logs, operators navigate four altitude zoom levels (`Alt+1`..`Alt+4` or mouse/command-palette zoom):
1. **Altitude 3 — Consultancy Portfolio (`30,000 ft`):** Multi-tenant client/startup cards showing active sprint progress, live `$` spend vs `max_usd` cap, prompt-cache hit rate %, 85/15 worker mix, merge velocity, and exception counters (`Waiting for you`, `⬢ STOP`, `Review`).
2. **Altitude 2 — Curia Board & The Plaza (`10,000 ft`):** Synchronized Personal/Sprint Kanban + Swimlane DAG (`D-3`) paired with a compact collapsible **Plaza** feed (filtered to `Contract`, `ResourceLock`, `Handoff`, `Blocker`, `Directive`).
3. **Altitude 1 — Multi-Harness Hangar (`1,000 ft`):** Fleet table of active workers across `openonyx engine` and external harnesses, showing worktree branch, harness profile, isolation badge, token/cache meter, and Speculative Merge Queue status.
4. **Altitude 0 — On-Demand Glass-Box & TimeFreeze (`0 ft`):** Opens strictly when requested from any task/worker card: Glass-Box Graph (`Lanes`/`List`/`Classic`), interactive **TimeFreeze** tick scrubber (`0 tokens`), **Timeline Divergence Search** bar (`D-6`), unified diff with `Scent` AST heat badges, `Fork` / `Rewind` buttons, and verifiable **Agent SBOM**.

**Skydive-Inspired Steering — Keyboard/Text First-Class, Voice Strictly Opt-In (Zero Video Burn):**
- **Universal Text/Keyboard Quick-Steer (`Ctrl+K` / Steering Bar — Default & Always Free):** Any operator can type a mid-flight directive directly to the active tenant's **Parent Orchestrator** paired strictly with a **compact structured `ViewContext` JSON** (`<= 2 KiB`: active altitude, selected tenant/sprint/task IDs, visible DAG neighborhood, active approval/stop alerts). Example: *"Pause DB-02, set YOLO up to AU-10, and find where worker 4 switched to REST."* Zero video frames, zero audio API cost, 100 % feature parity.
- **Optional Voice Input Adapter (Opt-In, Disabled by Default):** Because cloud voice/realtime audio APIs are expensive and not every user has a mic or budget for them, voice is strictly an **optional input adapter** (OS dictation, optional local `whisper.cpp`, or BYO voice endpoint) that transcribes into the exact same text steering directive. Disabling voice removes zero capabilities and incurs zero overhead or cost.
- **Visual Workspace Overlays:** Responses from the Parent Orchestrator or Risk/Scent analyzers may attach declarative **Overlay Annotations** (`OverlayHint { target_kind: "dag_node" | "diff_hunk" | "file_line" | "sprout_preview", target_id, severity, label, pulse }`) rendered as non-intrusive visual halos/callouts on the Canvas2D/WebGPU layer (always paired with text + shape cues for protanomaly).
- **Physical Instant Interrupt (`Esc × 2` globally in-app or hardware/watch Kill Switch):** Bypasses all LLM turns, sets SQLite kill state, dispatches `EngineCommand::Kill` / `ProcessJob` teardown across the selected scope (Worker / Mission / Tenant / Global) within **`< 250 ms`**, and preserves sealed worktrees and `.tr.wal` history.

### D-3. Curia Board — Native Rust Personal/Sprint Kanban & Swimlane DAG

Built directly in `curia-core` over SQLite WAL (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`):
- **Personal + Sprint + Mission Modes:** Supports personal tasks (`mission_id IS NULL`), time-boxed sprints (`sprint_id` active sprint + backlog), and multi-agent mission DAGs in one unified engine.
- **Dual Synchronized Views:**
  - *Kanban / Sprint View*: state columns, sprint/backlog filter, batch "Approve all proposals", continuous **`Review` triage** (accepting `done` or returning with feedback automatically loads the next `review` card), and single-column mobile layout with state count bar.
  - *Swimlane DAG Graph View*: topological depth layout per squad/group queried via SQLite `WITH RECURSIVE` over `task_dependencies`, strict cycle rejection, automatic **transitive edge reduction** (redundant edges drawn dashed only when an endpoint is selected), **auto-folding of `>= 3` `done` tasks** into a collapsible stub (`"8 done"`), and persisted manual rank (`layout_order`).
- **Asymmetric HITL State Machine:**
  - Canonical states: `proposed` → `todo` (`blocked` computed live via `task_dependencies`) → `doing` → `waiting_for_you` → `review` → `done`.
  - Agents may propose tasks/edges, revise/withdraw unapproved `proposed` cards, start ready `todo` tasks, pause to `todo`, append `task_notes` (and local content-addressed PNG/JPEG/GIF/WebP screenshots; SVG rejected), raise `waiting_for_you` questions (global bell above `review`), and submit `doing → review` with a mandatory summary.
  - Agents **cannot** overwrite human-owned approved descriptions, hijack human-started tasks (`started_by = 'human'`), approve proposals, or close tasks to `done` unless covered by an active subgraph YOLO chain.
- **Visual Subgraph Bounded-YOLO (`YOLO up to here` & `STOP before`):**
  - `yolo_mode = 'up_to_here'` on target `T`: approves current ancestor proposals and lets `L4` workers auto-complete intermediate ancestors, **always landing `T` itself in `review`**. Proposals added later by agents still wait for human approval.
  - `yolo_mode = 'stop_before'` on sensitive node `S`: workers complete `S`'s dependencies and halt cleanly before starting `S` (`⬢ STOP` badge + dashed border).
- **Optimistic-`rev` Scoped Undo/Redo & Interop:** Every mutation increments `mission_tasks.rev`; human Undo/Redo compares expected `rev` and refuses to overwrite concurrent agent changes. Supports read-only self-contained HTML export and optional `kanvas.json` import/export while SQLite WAL remains the sole ACID truth.

### D-4. Multi-Harness Adapter Registry (`curia-core/src/harness.rs`)

`Onyx Curia` treats `openonyx engine` as its **Tier-1 deterministic engine** while orchestrating external coding harnesses side-by-side through a uniform Rust `HarnessAdapter` trait:

```rust
pub struct HarnessCapabilities {
    pub deterministic_ticks: bool,      // true for openonyx engine; false for external CLIs
    pub time_freeze_and_rewind: bool,   // true for openonyx engine; git-checkpoint-only for externals
    pub timeline_search_rpc: bool,      // true for openonyx engine
    pub native_plaza_tools: bool,       // true for openonyx engine; prompt/MCP bridge for externals
    pub structured_approvals: bool,     // true for openonyx engine; worktree/merge gate for externals
    pub supports_local_models: bool,    // true for openonyx engine (Ollama/vLLM) & OpenCode
}
```

| Harness | Transport & Isolation | Audit / Time-Travel Fidelity | Typical Consultancy Role |
| --- | --- | --- | --- |
| **`openonyx engine`** (Primary) | `onyx.engine.v1` over `--stdio` or loopback SSE | **Full** (`Tick { n }`, `ONYXTR2`/`.tr.wal`, `TimeFreeze`, `timeline_search`, `Scent`, `OperationKey`) | Parent Orchestrator, core Rust/backend/infra squads, high-assurance tasks |
| **Claude Code / Codex / Gemini CLI / OpenCode** | Sandboxed worktree + `ProcessJob` + PTY/JSON-stream adapter + MCP Plaza bridge | **Worktree-level** (Git pre/post tree checkpoints, Speculative Merge Arbiter, stdout/cost ledger, Agent SBOM) | Specialist frontend/refactor tasks or BYO-subscription slots the operator already pays for |
| **Ollama / vLLM / LM Studio** | Driven natively by `openonyx engine --provider openai --api-base ...` | **Full** (identical to `openonyx engine`, `$0.00` marginal API cost) | High-volume `guided` leaf workers, unit tests, lint fixes, docs |
| **MCP / A2A External Agents** | Scoped MCP/A2A bridge gated by Policy Lattice & `WorkspaceTrust` | **Contract-level** (inputs/outputs scrubbed & hashed in `audit_events`) | External SaaS integrations (Linear, GitHub, CI, design tools) |

**Honest Capability Badges:** When a task runs on an external harness without deterministic ticks, the UI honestly badges it (`◇ WORKTREE-ONLY`) rather than pretending `TimeFreeze` tick scrubbing exists for it — while still enforcing the exact same worktree isolation, Control Plane `Deny`, `FIX-102` hardened Git, Speculative Merge Arbiter, and Agent SBOM on merge.

### D-5. Structural Token Frugality & Budget-Democratic Infrastructure (`curia-core/src/frugality.rs`)

**Core Product Principle — Same Factory for Humble & Frontier Budgets:** `Onyx Curia` MUST work out of the box for a solo founder with a modest laptop and local/cheap models just as smoothly as for a capitalized studio running 50 frontier workers. Every user gets the **exact same deterministic infrastructure** (4 Altitudes, Curia Board, `openonyx engine`, `TimeFreeze`, `timeline_search`, `Scent`, hardened worktrees, Merge Arbiter, Mobile/Watch approvals, Agent SBOM); output quality and parallelism scale purely with the models and hardware the user chooses to attach, never via artificial software restrictions or expensive mandatory features (like voice).

Three first-class built-in routing presets (all editable per tenant/mission):
- **`Bootstrap / Local-Only ($0 API)`**: 100 % local models (`Ollama` / `vLLM` / `LM Studio`, `price = $0.00` explicitly marked `LocalZeroCost`) or ultra-low-cost APIs, small concurrency pool (`1–4` workers matched to local RAM/VRAM), `guided` profile by default, text-only steering. Allows anyone to build a company/consultancy with zero API burn.
- **`Frugal Pyramid (85/15 Default)`**: Parent Orchestrator and high-heat architectural tasks (`scent_heat_bp >= 6000`) use a frontier model, while 80–90 % of leaf tasks run on fast/cheap or local models in `openonyx engine --harness guided` (`localise → repair → validate`), escalating to frontier **only on retry failure or merge conflict**.
- **`Frontier Fleet (High Capital)`**: High-concurrency (`20–50+` workers) multi-harness mix with frontier models and optional voice steering when budget allows.

Additional structural frugality invariants across all tiers:
1. **Zero-Token Local Primitives:** `Scent` AST navigation (`scent_outline`, `scent_impact`, `scent_references`), `TimeFreeze` scrubbing, `timeline_search` scanning, Git diffs, and `Verify-on-Edit` (`cargo check`/lint/tests) run locally in Rust before involving any LLM.
2. **Prompt-Cache Prefix Discipline:** `curia-core` tracks per-worker `cached_tokens / input_tokens` ratio (via `EngineEvent::Telemetry` + `proposal1` cache-safe `[meter]`) and alerts in Altitude 3 if a harness/provider drops below configurable cache-efficiency thresholds (e.g., `< 50%` on multi-turn tasks).
3. **Silent-by-Default & Plaza Anti-Broadcast:** `stream_tokens = false` by default; only the Parent Orchestrator may send `broadcast` Plaza directives, eliminating $O(N^2)$ inter-agent chatter across 50 workers.
4. **Hard Multi-Scope Budget Circuit Breakers:** Every mission, sprint, and client tenant defines `max_usd` and `max_wall_secs` (with honest `Option<f64>` pricing — remote `unknown` is never coerced to `0.0` and blocks `L4`, whereas explicitly configured local `Ollama`/`vLLM` endpoints carry `LocalZeroCost` so humble offline setups CAN run `L4` inside a confined sandbox!). Reaching a cap stops new dispatches cleanly, sends `Cancel` to active workers, preserves sealed worktrees, and raises one escalation.

### D-6. Zero-Token Timeline & Divergence Search (`timeline_search` + `timeline_fts`)

Solves **silent divergence** (no compiler error, but the agent drifted from the human's mental model) without opening `.onyx/vault/**` and without burning tens of thousands of tokens:

1. **Open-Core Host Tool (`S:\sources\OnYX`):**
   - Register `timeline_search` alongside `timeline_info` in `onyx-workspace/src/tools.rs` (`is_host_timeline_tool`).
   - Runs **100 % in Rust (< 1 ms, 0 LLM scan tokens)** over the live append-only in-memory `AgentGraph` (`agent.memory` including pre-`/compact` turns, `ws.effect.*`, `ws.effect.symbols`, `ws.plan.text`, `ws.file.*`) plus milestone index metadata from `PackSnapshotStore`.
   - Parameters:
     ```json
     {
       "query": "REST",
       "path": "src/api.rs",
       "symbol": "handle_invoice",
       "kind": "decision | mutation | error | checkpoint | compact | any",
       "from_tick": 0,
       "to_tick": 65,
       "limit": 10
     }
     ```
   - Returns **scrubbed, strictly bounded output** (`limit <= 10`, snippet `<= 160` UTF-8 chars, total payload `<= 2 KiB` ≈ 300–500 tokens):
     `[{ tick, nearest_milestone_tick, kind, tool?, target?, symbols?, snippet, reversibility?, has_git_checkpoint }]`.
   - Recorded as a standard `Reply::observe` in `ONYXTR2` → **100 % deterministic offline replay**.
   - Exposed to `Onyx Curia` over `onyx.engine.v1` as `EngineCommand::QueryTimelineSearch { request_id, filter }` → `EngineEvent::ForensicResponse`.
2. **Curia Cross-Worker FTS5 Index (`curia-core`):**
   - As workers emit `Milestone`, `ApprovalNeeded`, `PlazaOutbound`, and `ArtifactSealed` events, `curia-daemon` indexes compact scrubbed summaries, touched paths, AST symbols, and ticks into SQLite FTS5 (`timeline_index` + `timeline_fts`) scoped by `tenant_id`.
   - Enables instant **cross-worker, cross-mission divergence search** from Desktop (`Ctrl+K` / Voice) or by the Parent Orchestrator in `< 5 ms` with **0 LLM tokens**.
3. **Asymmetric Divergence Surgery Safety Rule:**
   - Autonomous workers **MUST NEVER** execute destructive `/rewind` on their own (preventing silent erasure or infinite rewind loops).
   - After locating divergence tick `T_div` (and prior clean milestone `T_clean`):
     - In standalone `openOnyx`: agent reports `T_div`, `T_clean`, and affected reversible files, recommending `/rewind T_clean` or `/fork T_clean` for human confirmation.
     - In `Onyx Curia`: Parent Orchestrator may trigger a **non-destructive `Fork`** from `T_clean` (under a fresh `execution_id`) to test an alternative branch, or surface a 1-click **`Rewind to T_clean`** decision card to the human operator (Desktop/Mobile).

### D-7. Complete Multi-Tenant SQLite WAL + FTS5 Schema (`curia-core`)

`PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;` — every operational table carries mandatory `tenant_id` scoping. Inherits all tables from [`SDD-nextlevel` D-8](../SDD-nextlevel/design.md) (`tenants`, `projects`, `sprints`, `missions`, `mission_tasks` with `rev` & `branch_epoch`, `task_dependencies` + `idx_task_deps_reverse`, `task_notes`, `agent_leases`, `plaza_messages` + `plaza_fts`, `resource_locks`, `merge_queue`, `approvals` with `UNIQUE(tenant_id, operation_key, branch_epoch)` + `descriptor_hash`, `audit_events` blake3 chain, `devices`, `vault_pointers`, `agent_sboms`) and adds two v1.0 tables:

```sql
CREATE TABLE harness_adapters (
    adapter_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    kind TEXT NOT NULL,              -- 'openonyx' | 'claude_code' | 'codex' | 'gemini_cli' | 'opencode' | 'ollama' | 'mcp_a2a'
    display_name TEXT NOT NULL,
    binary_or_url TEXT NOT NULL,
    capabilities_json TEXT NOT NULL, -- HarnessCapabilities
    default_sandbox TEXT NOT NULL,   -- 'workspace-write' | 'strict-container'
    cost_profile_json TEXT NOT NULL, -- Option<f64> pricing per 1M in/cached/out
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE timeline_index (
    entry_id INTEGER PRIMARY KEY AUTOINCREMENT,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    mission_id TEXT REFERENCES missions(mission_id),
    task_id TEXT REFERENCES mission_tasks(task_id),
    execution_id TEXT NOT NULL,
    tick INTEGER NOT NULL,
    nearest_milestone_tick INTEGER NOT NULL,
    kind TEXT NOT NULL,              -- 'decision' | 'mutation' | 'error' | 'checkpoint' | 'compact' | 'plaza'
    tool TEXT,
    target_path TEXT,
    symbols_text TEXT,               -- Space-separated Scent AST symbols
    snippet TEXT NOT NULL,           -- Scrubbed <= 240 chars
    reversibility TEXT,
    created_at_ms INTEGER NOT NULL
);

CREATE VIRTUAL TABLE timeline_fts USING fts5(
    target_path, symbols_text, snippet,
    content='timeline_index', content_rowid='entry_id'
);
```

### D-8. Security, Honest `L4` Gates & Local-First Major-LTS Licensing Economics

- **Policy Lattice:** `Tenant/Org > Team > Project > Mission > Agent` (`Deny > Ask > Allow`).
- **Uniform `L4` Honesty Gate:** Bounded-YOLO (`L4`) and subgraph `YOLO up to here` require **all** preconditions: (1) explicit `max_usd` & `max_wall_secs` + known pricing (`Some(f64)` for remote APIs or explicit `LocalZeroCost` for local `Ollama`/`vLLM`/`LM Studio` endpoints); (2) `caps.is_hard_fs_net_isolated(mode) == true` (`bwrap` Linux, `sandbox-exec` macOS, or `strict-container` everywhere — **hard-refused** on Windows `Win32Job` `env+job (no-FS)` AND Linux `Landlock`/`None` `env+pgid` without `bwrap`); (3) `WorkspaceTrust == Trusted`; (4) Control Plane `Deny` + `FIX-102` hardened Git + symlink-safe Merge Arbiter.
- **Device-Bound Remote Approvals:** Paired `Ed25519` / WebAuthn Passkey devices over LAN (mDNS), Tailscale/WireGuard, or user HTTPS; anti-replay `action_nonce` + `risk_hash` + TTL; mandatory biometric step-up for `Critical` and Global Kill Switch; Watch 1-tap restricted to `Low`/`Medium`.
- **Major-LTS Perpetual Licensing (Zero Subscription, Zero Invasive DRM):**
  - **Always-Free Maintenance:** Bug fixes and security patches for any purchased Major LTS (`1.x.y`) are **always free**. New major features ship in the next Major LTS (`v2 LTS`, `v3 LTS`…) as an optional paid upgrade; users who stay on an older LTS keep it forever with full functionality.
  - **Personal & Solo Freelance (`29 €` Early Access / `29 €` per Major LTS):** Available strictly to natural persons (personal projects or solo freelancers / *autónomos* operating **without** an incorporated legal entity). Covers Linux + Windows + macOS Desktop. Mobile companion app (`iOS + watchOS` or `Android + WearOS`, Watch included free) is a one-time store purchase (`9,99 €`).
  - **Startup / Incorporated Company (`300 €` per Major LTS or curated `0.5 %` Equity Grant):** Mandatory once operating through an incorporated legal entity (SL, SA, LLC, Ltd, GmbH, Inc.). Cash-constrained founders may apply for the curated **Curia Founders Equity Grant (`0.5 %`)**, executed via a lightweight 1-page **Warrant / SAFE / Phantom Equity** agreement (avoiding upfront notary/transfer overhead and dirty cap-table friction).
  - **Enterprise / Corporation (Custom Negotiated):** Multi-seat teams, custom procurement, compliance/audit packages, and SLA.
  - **Offline Signed License Verification:** Desktop licenses verify locally via an embedded `Ed25519` public key (`tier`, `major_lts`, `holder_hash`, `issued_at`) — **zero phone-home telemetry, zero online DRM lockout**, preserving 100 % offline sovereignty.
- **Zero-Recurring-Cost Infrastructure:** 100 % local daemon + user compute + user API keys / local Ollama; optional stateless zero-knowledge E2E (`X25519 + ChaCha20-Poly1305`) wake-up ping relay carrying zero plaintext code/diffs, keeping vendor cloud cost near zero.

### D-9. Phased Delivery Roadmap (`onyx-curia-v1`)

- **Phase 1 (v1.0-alpha · Core + Open-Core `timeline_search` + Curia Board Desktop):** Land `timeline_search` / `QueryTimelineSearch` in `S:\sources\OnYX`; bootstrap `curia-core` + `curia-daemon` + `Tauri 2` Desktop (Linux/Windows/macOS) with Altitude 3 Portfolio, Altitude 2 Curia Board (Personal/Sprint Kanban + Swimlane DAG + `YOLO up to here`/`STOP before`), Altitude 0 On-Demand TimeFreeze + Divergence Search, and `< 250 ms` `Esc×2` Kill Switch.
- **Phase 2 (v1.0-beta · Multi-Harness Hangar + Budget Profiles + Contextual Steering):** Add `HarnessAdapter` registry (`openonyx engine`, Claude Code, Codex, Gemini CLI, OpenCode, Ollama), 50-worker Fleet Scheduler + The Plaza + Speculative Merge Arbiter, all three routing presets (`Bootstrap Local-Only $0`, `Frugal 85/15`, `Frontier Fleet`) + hard `max_usd` circuit breakers, keyboard/text contextual steering + visual workspace overlays, and optional opt-in voice input adapter.
- **Phase 3 (v1.0 GA · Native Mobile & Smartwatch Companions + One-Time Store Release):** Ship `UniFFI` SwiftUI (iOS/watchOS) & Kotlin Compose (Android/WearOS) apps with `Ed25519`/Passkey approvals, Watch pulse/1-tap/Kill Switch, StoreKit 2 / Google Play Billing / Desktop license unlock, and per-merge verifiable **Agent SBOM**.

---

## Open Questions

1. **Optional Opt-In Voice Backend (Off by Default):** Confirm whether the optional voice input adapter in v1.0 starts with zero-cost OS-native dictation first (macOS Speech / Windows Speech / Linux optional `whisper.cpp`) and keeps paid cloud voice APIs strictly BYO-opt-in.
2. **Optional Store Push Relay:** Confirm whether v1.0 GA enables the minimal zero-knowledge E2E APNs/FCM wake-up relay alongside BYO `ntfy`/Matrix/Webhook sinks.

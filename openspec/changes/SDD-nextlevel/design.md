# Design: SDD-nextlevel (OnYX Headless Engine & Onyx Curia Startup Factory)

## Context

OnYX (`v0.2.1`) already provides the deterministic foundation required for verifiable multi-agent software engineering:
- **Zero-dep kernel & execution identity**: `onyx-core/src/tick.rs` (4-phase synchronous loop), `onyx-soul-agents/src/root.rs` (`ExecutionRoot`, `ExecutionConfig`, `AgentBirth`, `AgentIdentity` under `onyx.agents.*`), and `onyx-soul-agents/src/operation.rs` (`OperationKey(ExecutionId, AgentBirth, NonZeroU64)`, `OperationLog` `tool.v2`). Both modules explicitly note that proving the external receiver frontier (inventory at rest, single dispatcher, atomic deduplication) belongs to the external control plane.
- **Git-native safety & semantic impact**: `onyx-workspace/src/worktree.rs` (`WorktreeManager`, `preview_three_way_merge`, TOCTOU-guarded `apply_clean_merge_checked`), `onyx-workspace/src/policy.rs` (`deny > ask > allow`, `classify_merge_delta`, Control Plane RO protection), `onyx-workspace/src/sandbox.rs` (`ProcessJob` RAII, `bwrap`/`landlock`/`sandbox-exec`/`Win32Job`/OCI), `onyx-workspace/src/trust.rs` (`blake3` Workspace Trust), and `onyx-workspace/src/impact.rs` (`onyx-scent` integer basis-point AST heat `0..=10_000`).
- **Time travel & projections**: `open-onyx/src/pack.rs` (`ONYXPK1`), `open-onyx/src/time_debug.rs` (`TimeFreeze`, `TimeDebugSnapshotStore`), `open-onyx/src/graph_proj.rs` (`onyx.graph.topology.v1`), and `open-onyx/src/workspace_view.rs` (`onyx.web.workspace.v1`).
- **Pending harness specs**: `openspec/changes/proposal1` (`agent-turn-recovery`, `agent-turn-meter`, `agent-context-edits`, `agent-free-profile`) and `openspec/changes/proposal2` (`llm-model-limits`, `context-token-budget`, `tool-call-validation`, `agent-guided-profile`, `agent-harness-switch`, `bench-solved-task-metrics`).

`SDD-nextlevel` defines:
1. The **open-source engine boundary** added to `S:\sources\OnYX` (`onyx-engine-proto` + `openonyx engine` + `proposal1`/`proposal2` core + Plaza bridge + shared-cache worktree/merge primitives), keeping `onyx-core`/`onyx-soul*` strictly at 0 external deps.
2. The **closed-source commercial orchestrator architecture** for **`Onyx Curia`** (short name: **`Curia`**, hexagonal onyx brand mark; separate private repo, one-time purchase, no subscription, Local-First/BYO-Compute) that encapsulates `openonyx engine` to run 50+ parallel agents across multiple isolated startups and a native Rust personal/sprint Kanban + DAG operations cockpit.

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph CLIENTS["4. Onyx Curia Native Experience Plane (Closed Source · One-Time Purchase)"]
        DESK["Desktop Command Center<br/>(GPUI 120 FPS Rust Native · or Flutter)<br/>Curia Board (Sprint Kanban + DAG) · Forensics"]
        MOB["Smartphone App<br/>(SwiftUI iOS / Compose Android)<br/>Live Activities · Review &amp; Exception Inbox · Kill Switch"]
        WATCH["Smartwatch Companion<br/>(watchOS / WearOS)<br/>Glanceable Pulse · Escalation Buzz · Quick Approve"]
    end

    subgraph CURIA["2. Onyx Curia Orchestrator Control Plane (Closed Source · Local-First Daemon)"]
        CORE["curia-core (Shared Rust Library + UniFFI)<br/>Curia Board Engine · ViewModels · Device Crypto · Sync · Policy Lattice"]
        DB["Embedded SQLite WAL + FTS5 (Multi-Tenant)<br/>Tenants · Sprints · Missions · Task DAG &amp; Notes · Leases · Plaza · Merge Queue · Audit · SBOM"]
        ORCH["Parent Orchestrator &amp; 50-Agent Fleet Scheduler<br/>Bounded-YOLO L4 (Subgraph YOLO/STOP) · Cost-Aware Routing · Fencing Leases"]
        PLAZA["The Plaza (Typed Agent Commons)<br/>Contracts · AST/File Locks · Handoffs · Blockers · Directives"]
        MERGE["Speculative Merge Arbiter<br/>3-Way Merge Queue · Verify Gates · Conflict Resolver"]
        POOL["Runner Fleet Pool (Local Stdio · OCI · SSH/LAN Nodes · External CLIs)"]
    end

    subgraph OPEN["1 & 3. OnYX / openOnyx Open-Core Engine (Open Source · MIT OR Apache-2.0 · THIS REPO)"]
        PROTO["onyx-engine-proto (onyx.engine.v1)<br/>NDJSON/stdio & HTTP+SSE · Silent-by-Default · On-Demand Forensics"]
        ENG["openonyx engine (EngineDriver PlatformDriver)<br/>ExecutionRoot + OperationKey · Multi-Approval · Incremental ONYXTR2"]
        WS["onyx-workspace + onyx-scent<br/>Shared-Cache Worktrees · Checkpoints · 3-Way Merge · Sandbox · Trust · AST Heat"]
        KERN["onyx-core + onyx-soul-agents (0 External Deps · Untouched)<br/>Tick { n } · AgentGraph · TimeFreeze · Offline Replay"]
    end

    DESK & MOB & WATCH <--> CORE
    CORE <--> ORCH & PLAZA & DB
    ORCH --> DB & PLAZA & MERGE & POOL
    POOL <== "onyx.engine.v1 (50+ Parallel Workers)" ==> PROTO
    PROTO --> ENG
    ENG --> WS & KERN
```

---

## Decisions

### D-1. Open-Core vs Closed-Source Repository & Licensing Boundary

- `S:\sources\OnYX` remains `MIT OR Apache-2.0` and contains **zero** proprietary `Onyx Curia` code, Kanban/sprint board state, billing/store logic, or heavy UI frameworks.
- `onyx-core`, `onyx-soul`, and `onyx-soul-agents` remain **permanently at 0 external dependencies** (verified by `cargo tree -p onyx-core -p onyx-soul -p onyx-soul-agents`).
- `onyx-engine-proto` is a new open-source workspace crate depending **only** on existing workspace crates (`serde`, `serde_json`, `blake3` — zero new crates in `Cargo.lock`).
- **`Onyx Curia`** lives in a separate private repository, imports `onyx-engine-proto` (MIT/Apache-2.0) and invokes `openonyx engine` as a subprocess (or embeds `onyx-workspace`/`open-onyx` libraries under Apache-2.0/MIT attribution via `NOTICE`).

### D-2. `onyx.engine.v1` Wire Protocol (`onyx-engine-proto`)

Transport:
- **Primary local transport (`--stdio`)**: Line-delimited JSON (NDJSON, max frame `256 KiB`) over `stdin` (`EngineCommand`) and `stdout` (`EngineEvent`), with `stderr` strictly reserved for scrubbed diagnostics. Rationale: launching 50+ parallel workers over OS pipes consumes zero TCP ports, needs zero ephemeral port discovery, and guarantees immediate worker teardown when the parent daemon dies.
- **Secondary remote/container transport (`--bind <addr>`)**: Pure-`std` HTTP/1.1 + SSE reusing `open-onyx/src/web.rs`'s bounded parser, auth, and `Last-Event-ID` cursor framing.

Normative Rust contract in `onyx-engine-proto/src/`:
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStartSpec {
    pub protocol: String,             // "onyx.engine.v1"
    pub execution_id: String,         // Bound to onyx_soul_agents::ExecutionId; strict [A-Za-z0-9_.-]{1,128} (no ':')
    pub compat_id: String,            // Bound to ExecutionConfig::compat
    pub workspace_root: String,
    pub vault_dir: String,
    pub goal: String,
    pub harness_mode: String,         // "guided" | "classic" | "free"
    pub provider: String,             // "gemini" | "openai" | "anthropic"
    pub model: String,
    pub effort: Option<String>,
    pub sandbox_mode: String,         // "workspace-write" | "strict-container" | "off"
    pub sandbox_net: String,          // "offline" | "localhost" | "unrestricted"
    pub autonomy_policy: AutonomyPolicyOverlay,
    pub enable_plaza_tools: bool,
    #[serde(default)]
    pub stream_tokens: bool,          // Default false (silent encapsulated mode)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    Ready { execution_id: String, sandbox_badge: String, git_head: Option<String>, trust_status: String },
    Milestone { tick: u64, tag: String, plan_summary: Option<String>, dirty_files: Vec<String> },
    ApprovalNeeded {
        operation_key: String,        // "{execution_id}:{agent_birth}:{request_seq}" (unambiguous; no ':' in execution_id)
        agent_birth: u64,
        request_seq: u64,
        branch_epoch: u64,            // Monotonic rewind counter so Curia's frontier isolates rewound counters
        tick: u64,
        tool: String,
        descriptor_hash: String,      // 32-byte hex blake3 over canonical (tool, args, route)
        summary: String,              // Scrubbed <= 120 chars
        args_preview: String,         // Scrubbed
        diff_preview: Option<String>, // Scrubbed unified diff
        scent_heat_bp: Option<u32>,
        impacted_callers: u32,
        reversibility: String,
        sandbox_badge: String,
    },
    PlazaOutbound { request_id: String, agent_birth: u64, op: PlazaToolOp },
    Telemetry { tick: u64, input_tokens: u64, output_tokens: u64, cached_tokens: u64, cost_usd: Option<f64>, context_fill_pct: u8 },
    TokenDelta { tick: u64, text: String }, // Suppressed unless stream_tokens == true
    ForensicResponse { request_id: String, ok: bool, payload: serde_json::Value },
    ArtifactSealed { tick: u64, commit_sha: Option<String>, tree_sha: Option<String>, pack_path: String, tr2_path: String, touched_files: Vec<String> },
    Settled { tick: u64, ok: bool, summary: String, commit_sha: Option<String> },
    FatalError { code: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum EngineCommand {
    ApprovalDecision { operation_key: String, approve: bool, reason: Option<String> },
    PlazaResponse { request_id: String, ok: bool, body: String },
    PlazaInbound { from: String, channel: String, topic: String, body: String },
    SetStreamTokens { enabled: bool },
    SwitchHarness { mode: String },
    QueryGraphTopology { request_id: String, tick: Option<u64> },
    QueryWorkspaceDiff { request_id: String, path: Option<String>, tick: Option<u64> },
    TimeFreeze { request_id: String, tick: Option<u64> },
    Rewind { request_id: String, tick: u64 },
    Fork { request_id: String, tick: u64, target_vault_dir: String },
    Cancel { reason: String },
    Kill { reason: String },
}
```

### D-3. `EngineDriver` & `ExecutionRoot` / `OperationKey` Wiring (`open-onyx/src/engine.rs`)

- `EngineDriver` implements `onyx_core::PlatformDriver` in the exact same layered stack as `WebDriver`:
  `RecordingBridge` → `DynamicLlmDriver` → `SubagentManagerDriver` → `WorkspaceToolBridge` → `EngineDriver`.
- **Empty-graph tick-0 bootstrap**: `onyx_soul_agents::root::begin_event` requires a strictly empty graph (`RootError::NotEmpty`) and emits an `OnyxEvent::Domain` (which `RecordingBus` does not record into `ONYXTR2`). Therefore, on a fresh execution `openonyx engine` executes a dedicated **tick-0 `begin_event` step before any workspace/mode/plan/LLM singleton concept is written** using `ExecutionConfig::new(ExecutionId::new(spec.execution_id), spec.compat_id)`, writes a tiny deterministic `vault_dir/engine.manifest.json` (`execution_id`, `compat_id`, `seed`, `agent_config`), and snapshots the post-begin root. `openonyx replay` reads `engine.manifest.json` to replay tick-0 `begin_event` before feeding `ReplayBridge`, preserving bit-identical `onyx.agents.root` and `AgentBirth`s offline.
- **Full root validation before approvals**: In `EngineDriver::present(&dyn GraphView, _)`, before emitting any `EngineEvent::ApprovalNeeded`, `EngineDriver` MUST call `onyx_soul_agents::execution_root(graph, vocab, config)` (not only `RootSchema::identity`, which explicitly skips root/uniqueness checks). Every `AgentState::WaitingApproval` across all agents is resolved to `(execution_id, birth, request_seq)` and keyed by `format!("{execution_id}:{birth}:{req}")` in a `BTreeMap<String, PendingApprovalSlot>`, attaching `branch_epoch` (current `restore_epoch`) and `descriptor_hash` (`blake3` over `(tool, args, route)`). Already-emitted keys are not re-emitted; decided keys are moved to a `BTreeSet<String>` tombstone set to reject duplicate decisions idempotently.
- Kill path: a dedicated stdin reader thread inspects incoming `EngineCommand::Kill` immediately (never waiting for a blocked tick), sets an `Arc<AtomicBool>` kill flag, triggers `ProcessJob` termination on active shell/MCP/subagent children, wakes `input_cv`, and guarantees worker exit in `< 250 ms`.

### D-4. Incremental `.tr.wal` Durability & Hardened `PackSnapshotStore`

- Today `RecordingBridge` writes `.tr` only on clean shutdown (`open-onyx/src/main.rs`), `Transcript::to_bytes` emits `ONYXTR1` when `commands.is_empty()`, and `Transcript::from_bytes` rejects any truncated tail with `Err("truncated transcript")` (with no per-record checksum).
- **Decision (closes sibling WAL layout)**: `IncrementalTranscriptWriter` (`open-onyx/src/pack.rs`) appends per-record checksummed frames (`magic + tag + poll + len + payload + blake3_32/fnv1a64`) to `<vault_dir>/transcript.tr.wal` with `file.sync_data()` at every milestone/turn boundary. On clean shutdown it compacts atomically into canonical `ONYXTR2` (`transcript.tr`) and removes `.tr.wal` — keeping legacy `ONYXTR1`/`ONYXTR2` parsers 100% untouched. On crash recovery, `openonyx inspect` and `openonyx replay` recover all valid checksummed WAL frames and discard only a partial torn tail.
- **Fleet-scale `PackSnapshotStore` hardening (`open-onyx/src/pack.rs`)**:
  - `save_milestone` MUST call `file.sync_data()` (not only userspace `flush()`).
  - `scan_existing` MUST index frame headers via streaming header reads + `seek(SeekFrom::Current(stored_len))` rather than loading the entire `snapshots.onyxpack` into RAM via `fs::read` (preventing multi-GiB RAM spikes across 50 parallel workers).
  - `decompress_payload` MUST cap zlib expansion with `decoder.take(meta.raw_len.saturating_add(1))` and a hard `MAX_SNAPSHOT_RAW_BYTES` ceiling to eliminate zip-bomb OOMs.
- Combined with `proposal1`'s `agent-turn-recovery` (`D-5`), any killed worker can be resumed from `snapshots.onyxpack` without orphan tool-call deadlocks and replayed bit-identically offline up to the last flushed turn.

### D-5. On-Demand Forensics (Zero Idle Overhead)

- By default `EngineDriver` neither builds `CachedGraphProjection` (`open-onyx/src/graph_proj.rs`) nor runs `WorkspaceWatch` (`open-onyx/src/workspace_view.rs`).
- Only when `QueryGraphTopology`, `QueryWorkspaceDiff`, `TimeFreeze`, `Rewind`, or `Fork` arrives does `EngineDriver` invoke the existing read-only projectors (`project_graph`, `resolve_tick_view`, `TimeDebugState`, `fork_pack_until_tick`), emitting `EngineEvent::ForensicResponse { request_id, ok, payload }`.
- `Rewind` operates strictly inside the worker's own worktree via `reconcile_rewind_effects_report`, bumps `restore_epoch` (returning the new `branch_epoch` so `Onyx Curia` isolates rewound `(agent_birth, request_seq)` counters in its `approvals` frontier), and never touches sibling worktrees or root `HEAD`. `Fork` validates `target_vault_dir` (rejecting path traversal and non-empty directories) before writing; resuming a forked vault requires a fresh `execution_id`.

### D-6. Generic Plaza Tool Bridge & Deterministic Replay (`onyx-workspace/src/plaza_bridge.rs`)

- Opt-in via `EngineStartSpec.enable_plaza_tools = true` (off by default in standalone `openonyx`).
- Registers four schemas in `WorkspaceTools`: `plaza_post`, `plaza_query`, `plaza_claim_lock`, `plaza_handoff`.
- Execution goes through a `PlazaTransport` trait injected into `WorkspaceToolBridge`:
  - Live `EngineDriver` sends `EngineEvent::PlazaOutbound` and waits on a per-`request_id` `Condvar` (bounded by timeout + kill flag) for `EngineCommand::PlazaResponse`.
  - Returned payload passes through `scrub_secrets` + `truncate_utf8` and returns as a normal `Reply::observe` recorded in `ONYXTR2`.
  - `EngineCommand::PlazaInbound` (Parent Orchestrator directive) enters as a sealed `IngressEvent::Command("/__onyx_plaza_in <json>")` also recorded in `ONYXTR2`.
  - Offline `ReplayBridge` therefore replays multi-agent Plaza interactions with **0 orchestrator calls and bit-identical state**.

### D-7. High-Density Parallel Worktrees & Hardened JSON Merge Arbiter (`onyx-workspace/src/worktree.rs`)

- **Shared build caches**: Add `shared_cache_dirs: Vec<SharedCacheEntry>` (`env_key`, `host_path`) to `SandboxConfig` (parsed in `[sandbox]`, strictly **Trust-gated** so untrusted repos cannot mount arbitrary host directories). `apply_sanitized_env` and container/bwrap mount builders pass through only validated cache paths (`CARGO_TARGET_DIR`, `SCCACHE_DIR`, `PNPM_STORE_DIR`, `UV_CACHE_DIR`, `GOMODCACHE`), preventing 50× build-directory disk blowup while keeping `env_clear()` and credential stripping intact.
- **Hardened Git & Symlink-Safe Atomic Merge Arbiter**:
  - Promote `state::git_cmd` (extended with `-c commit.gpgsign=false` and `--no-ext-diff` for diff calls) into a shared hardened Git builder used by all `WorktreeManager` operations (`worktree add`, `commit-tree`, `merge-tree`, `diff`, `cat-file`), preventing repository `post-checkout` hook execution, `diff.external` execution, or interactive GPG hangs.
  - Harden `apply_clean_merge` / `validate_merge_target_path` to reject case-insensitive `.git` segments (`.GIT`, `.Git`), normalized Control Plane paths (`//`, `/./`, `.git/config.worktree`), Git symlinks (`120000`), gitlinks (`160000`), and pre-existing symlinks on disk; preserve Unix executable bits (`100755`); and roll back partial writes on mid-apply I/O failure.
  - Expose `openonyx worktree merge-preview --json` and `openonyx worktree merge-apply --json` wrapping `preview_three_way_merge`, `classify_merge_delta`, `onyx-scent` impact calculation, and `apply_clean_merge_checked`.

### D-8. `Onyx Curia` Multi-Tenant Database Schema (Embedded SQLite WAL + FTS5)

In the private `Onyx Curia` daemon (`curia-daemon`), all fleet, personal/sprint Kanban, and DAG state lives in a single ACID SQLite database (`PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;`) with mandatory `tenant_id` scoping on every table (optional Postgres adapter behind the same Rust repository trait for studio/team servers):

```sql
CREATE TABLE tenants (
    tenant_id TEXT PRIMARY KEY,
    slug TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    workspace_root TEXT NOT NULL,
    default_autonomy TEXT NOT NULL DEFAULT 'L4',
    policy_json TEXT NOT NULL,
    budget_json TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE projects (
    project_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    name TEXT NOT NULL,
    repo_path TEXT NOT NULL,
    scent_idx_path TEXT,
    trust_hash TEXT NOT NULL
);

CREATE TABLE missions (
    mission_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    project_id TEXT NOT NULL REFERENCES projects(project_id),
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    spec_ref TEXT,
    parent_agent_id TEXT NOT NULL,
    autonomy_level TEXT NOT NULL,
    budget_json TEXT NOT NULL,
    spend_usd REAL,            -- NULL when any active model price is unknown
    tokens_used INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE sprints (
    sprint_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    project_id TEXT REFERENCES projects(project_id), -- NULL allowed for personal cross-project sprints
    name TEXT NOT NULL,
    goal TEXT,
    kind TEXT NOT NULL DEFAULT 'sprint', -- 'personal' | 'sprint' | 'mission'
    status TEXT NOT NULL,                -- 'planned' | 'active' | 'closed'
    starts_at_ms INTEGER,
    ends_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE mission_tasks (
    task_id TEXT PRIMARY KEY,
    mission_id TEXT REFERENCES missions(mission_id), -- NULL allowed for standalone personal/sprint cards
    sprint_id TEXT REFERENCES sprints(sprint_id),    -- NULL = backlog
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    squad TEXT NOT NULL,                             -- Swimlane / group id
    title TEXT NOT NULL,
    prompt TEXT NOT NULL,                            -- Human-owned Markdown description / acceptance checklist
    harness_mode TEXT NOT NULL,                      -- 'guided' | 'classic' | 'free'
    model_profile TEXT NOT NULL,
    worker_kind TEXT NOT NULL,                       -- 'openonyx' | 'external:<id>' | 'human'
    execution_id TEXT UNIQUE NOT NULL,               -- Strict [A-Za-z0-9_.-]{1,128} (no ':')
    branch_epoch INTEGER NOT NULL DEFAULT 0,         -- Incremented on Rewind to isolate rewound OperationKey counters
    worktree_branch TEXT,
    state TEXT NOT NULL,                             -- 'proposed' | 'todo' | 'doing' | 'waiting_for_you' | 'review' | 'done' ('blocked' computed)
    yolo_mode TEXT NOT NULL DEFAULT 'none',          -- 'none' | 'up_to_here' | 'stop_before'
    ask_question TEXT,                               -- Non-null while state == 'waiting_for_you'
    created_by TEXT NOT NULL,                        -- 'human' | 'parent' | 'agent:<id>'
    started_by TEXT,                                 -- 'human' | 'agent:<id>' (cleared when paused back to 'todo')
    started_at_ms INTEGER,
    layout_order INTEGER,                            -- Optional manual rank within topological level / column
    rev INTEGER NOT NULL DEFAULT 1,                  -- Optimistic concurrency revision for conflict-safe human Undo/Redo
    retries INTEGER NOT NULL DEFAULT 0,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE task_dependencies (
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    task_id TEXT NOT NULL REFERENCES mission_tasks(task_id) ON DELETE CASCADE,
    depends_on_id TEXT NOT NULL REFERENCES mission_tasks(task_id) ON DELETE CASCADE,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (tenant_id, task_id, depends_on_id),
    CHECK (task_id != depends_on_id)
);

CREATE INDEX idx_task_deps_reverse ON task_dependencies(tenant_id, depends_on_id);

CREATE TABLE task_notes (
    note_id INTEGER PRIMARY KEY AUTOINCREMENT,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    task_id TEXT NOT NULL REFERENCES mission_tasks(task_id),
    author TEXT NOT NULL,                            -- 'human' | 'parent' | 'agent:<id>'
    kind TEXT NOT NULL,                              -- 'note' | 'summary' | 'ask' | 'review_feedback' | 'proposal_changes'
    body_md TEXT NOT NULL,
    attachments_json TEXT NOT NULL DEFAULT '[]',     -- Content-addressed local image hashes (PNG/JPEG/GIF/WebP, SVG rejected)
    created_at_ms INTEGER NOT NULL,
    edited_at_ms INTEGER
);

CREATE TABLE agent_leases (
    lease_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    task_id TEXT NOT NULL REFERENCES mission_tasks(task_id),
    runner_id TEXT NOT NULL,
    lease_epoch INTEGER NOT NULL,
    heartbeat_at_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    status TEXT NOT NULL
);

CREATE TABLE plaza_messages (
    msg_id INTEGER PRIMARY KEY AUTOINCREMENT,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    mission_id TEXT NOT NULL REFERENCES missions(mission_id),
    from_agent_id TEXT NOT NULL,
    to_scope TEXT NOT NULL,     -- 'parent' | 'squad:<name>' | 'agent:<id>' | 'broadcast'
    channel_kind TEXT NOT NULL, -- 'contract' | 'handoff' | 'question' | 'blocker' | 'directive'
    topic TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    ref_commit TEXT,
    created_at_ms INTEGER NOT NULL
);

CREATE VIRTUAL TABLE plaza_fts USING fts5(topic, payload_json, content='plaza_messages', content_rowid='msg_id');

CREATE TABLE resource_locks (
    lock_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    project_id TEXT NOT NULL REFERENCES projects(project_id),
    resource_key TEXT NOT NULL, -- rel path or onyx-scent symbol id
    lock_mode TEXT NOT NULL,    -- 'read' | 'write'
    holder_task_id TEXT NOT NULL,
    lease_epoch INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    UNIQUE(tenant_id, project_id, resource_key)
);

CREATE TABLE merge_queue (
    merge_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    mission_id TEXT NOT NULL REFERENCES missions(mission_id),
    task_id TEXT NOT NULL REFERENCES mission_tasks(task_id),
    base_commit TEXT NOT NULL,
    sub_commit TEXT NOT NULL,
    risk_tier TEXT NOT NULL,
    verify_status TEXT NOT NULL,
    state TEXT NOT NULL,        -- 'queued' | 'verifying' | 'merged' | 'conflict' | 'quarantined'
    merged_tree_sha TEXT,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE approvals (
    approval_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    mission_id TEXT NOT NULL REFERENCES missions(mission_id),
    operation_key TEXT NOT NULL,        -- "{execution_id}:{agent_birth}:{request_seq}"
    branch_epoch INTEGER NOT NULL DEFAULT 0,
    descriptor_hash BLOB NOT NULL,      -- 32-byte blake3 of canonical (tool, args, route)
    tool TEXT NOT NULL,
    summary TEXT NOT NULL,
    risk_json TEXT NOT NULL,
    risk_hash BLOB NOT NULL,
    action_nonce TEXT NOT NULL,
    expires_at_ms INTEGER NOT NULL,
    status TEXT NOT NULL,
    decided_by_device TEXT,
    decision_sig BLOB,
    decided_at_ms INTEGER,
    UNIQUE(tenant_id, operation_key, branch_epoch)
);

CREATE TABLE audit_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    tenant_id TEXT NOT NULL,
    mission_id TEXT,
    execution_id TEXT,
    actor_json TEXT NOT NULL,
    kind TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    prev_hash BLOB NOT NULL,    -- 32-byte blake3 chain
    entry_hash BLOB NOT NULL,
    occurred_at_ms INTEGER NOT NULL
);

CREATE TABLE devices (
    device_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,     -- 'desktop' | 'ios' | 'watchos' | 'android' | 'wearos' | 'cli'
    pubkey_alg TEXT NOT NULL,   -- 'ed25519' | 'webauthn-es256'
    pubkey_bytes BLOB NOT NULL,
    push_endpoint_json TEXT,
    revoked_at_ms INTEGER,
    last_seen_at_ms INTEGER NOT NULL
);

CREATE TABLE vault_pointers (
    execution_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    pack_path TEXT NOT NULL,
    transcript_path TEXT NOT NULL,
    latest_tick INTEGER NOT NULL,
    pack_blake3 BLOB,
    tr2_blake3 BLOB,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE agent_sboms (
    sbom_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants(tenant_id),
    merge_id TEXT NOT NULL REFERENCES merge_queue(merge_id),
    model TEXT NOT NULL,
    provider TEXT NOT NULL,
    harness TEXT NOT NULL,
    policy_hash BLOB NOT NULL,
    prompt_hash BLOB NOT NULL,
    verify_results_json TEXT NOT NULL,
    tr2_blake3 BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL
);
```

### D-9. 50+ Parallel Agent Fleet Physics, Parent Orchestrator & The Plaza

1. **Always a Parent Orchestrator**: Every startup mission starts with 1 Parent Orchestrator (frontier model) that converts a PRD/OpenSpec into a `mission_tasks` DAG with explicit `depends_on`, squad tags, file/module boundaries, and verification commands.
2. **Heterogeneous Cost-Aware Routing**: Leaf tasks default to fast/cheap models in `harness = "guided"` (`proposal2`), escalating to frontier `classic`/`free` only on retry failure or architectural tasks.
3. **Read-Only vs Write-Leased Slots**: Scouts/researchers/reviewers run read-only against a shared immutable tree (0 worktree copies). Write workers get isolated Git worktrees + shared build caches (`D-7`) + advisory `resource_locks` via The Plaza.
4. **Plaza Anti-Noise Invariant**: Only the Parent Orchestrator may send `broadcast` directives. Peer agents communicate strictly via typed `contract` / `handoff` / `question` / `blocker` rows scoped to squad or topic — eliminating $O(N^2)$ token blowup across 50 agents.
5. **Serialized Speculative Merge Arbiter**: Workers never write to `main`. Completed commits enter `merge_queue`; the Arbiter applies `openonyx worktree merge-preview` + Verify Gate + `merge-apply` serially. On conflict, it spawns a short-lived Conflict Resolver worker fed with the 3-way diff and both workers' Plaza handoffs.

### D-10. Policy Lattice, Bounded-YOLO (`L4`) & Deterministic Risk Scoring

- Monotone policy inheritance: `Tenant/Org > Team > Project > Mission > Agent` (`Deny > Ask > Allow`).
- Autonomy levels: `L0Manual` → `L1AskAlways` → `L2AskHighRisk` → `L3AutoAllowlist` → `L4BoundedYolo` (default in `Onyx Curia` when preconditions hold).
- `L4` hard preconditions: (1) explicit `max_usd` & `max_wall_secs` + known model pricing (`Option<f64>::Some`); (2) kernel FS+net sandbox confinement (`caps.is_hard_fs_net_isolated(mode)` == `true`: `bwrap` on Linux, `sandbox-exec` on macOS, or `strict-container` everywhere — **hard-refused** on Windows `Win32Job` `env+job (no-FS)` AND on Linux `Landlock`/`None` `env+pgid` when `bwrap` userns is unavailable); (3) `WorkspaceTrust == Trusted`; (4) Control Plane paths unconditionally `Deny`.
- Composite `RiskAssessment` (`score_bp 0..=10_000`) maps deterministically to 4 protanomaly-safe tiers:
  - `Low` (`○ LOW`): private/test edit, `scent_heat_bp < 2500`, reversible Git checkpoint.
  - `Medium` (`◇ MED`): `src` edit `2500..6000` bp, reversible.
  - `High` (`△ HIGH`): public API `>= 6000` bp, sandboxed `shell_exec`, clean subagent merge.
  - `Critical` (`⬢ CRIT`, `requires_step_up = true`): governance paths (`sprout.toml`, `.github/workflows/**`), external driver spawn, unconfined shell, `L4` elevation, Global Kill Switch.

### D-11. Remote Approvals, Device-Bound Auth & Kill Switch Sequence

```mermaid
sequenceDiagram
    autonumber
    participant Worker as openonyx engine (Stdio Worker)
    participant Orch as Onyx Curia Daemon (SQLite + Policy)
    participant Push as Direct/Tailscale/E2E Push
    participant Dev as Desktop / Mobile / Watch

    Worker->>Orch: EngineEvent::ApprovalNeeded (operation_key, scent_heat_bp, diff)
    Orch->>Orch: Atomic dedupe on operation_key + RiskScorer + PolicyLattice
    alt Within L4 Bounds (Low/Med + Verified)
        Orch-->>Worker: EngineCommand::ApprovalDecision(approve=true, "L4-policy")
    else Escalated (High/Critical or Budget/Gate Failure)
        Orch->>Orch: Commit Approval + action_nonce + blake3 audit_events
        Orch-->>Push: E2E wake-up / SSE delta (scrubbed glanceable summary)
        Push-->>Dev: Buzz ("△ HIGH · merge auth.rs · heat 68%")
        Dev->>Orch: Signed Decision (device_sig + action_nonce + risk_hash + step-up if Critical)
        Orch->>Orch: Verify sig, TTL, anti-replay nonce, step-up -> commit audit_events
        Orch-->>Worker: EngineCommand::ApprovalDecision(approve/deny)
    end
    Note over Worker,Dev: Global Kill Switch -> SQLite commit -> EngineCommand::Kill to all 50 pipes -> ProcessJob kill (<250ms)
```

### D-12. `Onyx Curia` Core-First Native Multi-Platform UI Architecture

All business logic, SQLite WAL access, **Curia Board** engine, Fleet Scheduler, Plaza, E2E crypto, and ViewModel projections live in **`curia-core`** (Rust, compiled natively on Desktop and exposed via **Mozilla `UniFFI`** to Swift & Kotlin — or `flutter_rust_bridge` to Dart). Zero logic duplication across platforms:

| Choice | Stack | Strengths | Trade-off |
| --- | --- | --- | --- |
| **Primary Flagship (Recommended)** | `curia-core` (`UniFFI`) + **GPUI** (Desktop 120 FPS pure Rust) + thin **SwiftUI** (iOS/watchOS) + thin **Kotlin Compose** (Android/WearOS) | Zed-tier GPU Desktop IDE, native Dynamic Island / Live Activities / Watch Complications / WearOS Tiles, native FaceID/Biometric step-up, zero WebView bloat. | Three thin platform UI shells (mitigated by 100% logic in `curia-core`). |
| **Fast Single-Codebase Alternative** | `curia-core` (`flutter_rust_bridge`) + **Flutter (Impeller GPU)** for Desktop/iOS/Android/WearOS + thin **SwiftUI** watchOS | Fastest ship across Desktop + Mobile + WearOS from one UI codebase with GPU rendering. | Two languages (Rust + Dart); Desktop IDE chrome slightly less bespoke than GPUI. |
| **Web-Native Alternative** | `curia-core` + **Tauri 2** (Svelte 5 / React) + native Watch companions | Mature web graph libraries, small binary vs Electron. | OS WebView quirks on mobile/desktop; still needs native watch companions. |

UX Non-Negotiables (all clients):
- **Silent-by-default cockpit**: startup cards, Curia Board (Sprint Kanban & DAG), fleet gauges, merge velocity, spend bars, exception counter. Zero raw token scroll unless the user explicitly clicks *Stream* / *Inspect*.
- **On-demand forensic drawer**: Glass-Box Graph (`Lanes`/`List`/`Classic`), TimeFreeze scrubber, unified diff, Rewind/Fork per worker.
- **Protanomaly-safe accessibility**: every state uses distinct **shape + glyph + text** (`○`/`◇`/`△`/`⬢`), WCAG AA contrast (`>= 4.5:1` text, `>= 3:1` focus/borders), `prefers-reduced-motion`, and forced-colors support.

### D-12b. Curia Board — Native Rust Personal/Sprint Kanban & DAG Cockpit

Instead of bundling an external Python/JSON board inside `openOnyx` (keeping `openOnyx` a pure headless worker engine), `Onyx Curia` builds its own native Rust task-planning and sprint board directly inside **`curia-core`** backed by SQLite WAL (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`):

1. **Dual View — Personal / Sprint Kanban + Swimlane Dependency Graph (DAG)**:
   - **Kanban & Sprint view**: supports both **personal day-to-day boards** (tasks with `mission_id = NULL`, human or agent-assisted) and **sprint-scoped mission boards** (`sprint_id` active sprint vs backlog, drag-and-drop columns by state, batch "Approve all proposals", search/filter by sprint/squad/state, mobile single-column with state count bar).
   - **DAG Graph view**: lays out tasks by topological dependency depth across **squad/group swimlanes** (horizontal or vertical layout) queried directly from `task_dependencies` via SQLite `WITH RECURSIVE` (sub-millisecond cycle checks, `blocked` computation, and `YOLO up to here` ancestor-cone resolution), computes automatic **transitive edge reduction** (redundant edges stay in SQLite and render dashed only when an endpoint is selected), **auto-folds groups of ≥ 3 `done` tasks** into a collapsible stub (e.g. `"8 done"`) to eliminate spaghetti graphs at 40–80+ tasks, enforces acyclic edges on creation, and persists optional manual card/swimlane order.
2. **Asymmetric Human-in-the-Loop State Machine**:
   - Canonical states: `proposed` → `todo` (`blocked` dynamically computed whenever any `depends_on` task is not `done`) → `doing` → `waiting_for_you` (agent raised `ask`) → `review` → `done`.
   - **Strict authority boundary**: agents and the Parent Orchestrator may propose tasks/groups/edges, revise or withdraw unapproved `proposed` cards (e.g. after human *"Ask for changes"*), start ready `todo` tasks, pause back to `todo`, append `task_notes` (and safe local PNG/JPEG/GIF/WebP screenshots; SVG rejected), raise `waiting_for_you` questions, and finish with a mandatory summary (`doing → review`). Human-owned descriptions (`prompt`) are never silently overwritten by agents once approved. **Only the human operator approves proposals (`proposed → todo`) and accepts `done` (`review → done`)** — except for intermediate ancestors explicitly delegated via subgraph YOLO.
   - Tasks started manually by the human (`started_by = 'human'`) are never hijacked by autonomous workers unless the operator explicitly assigns/dispatches them.
3. **Visual Subgraph Bounded-YOLO (`YOLO up to here` & `STOP before`)**:
   - Directly couples visual DAG planning to `D-10`'s `L4BoundedYolo` lattice:
     - **`YOLO up to here` (`yolo_mode = 'up_to_here'`)** on target task `T`: approves current proposals in `T`'s ancestor cone and authorizes workers to auto-complete intermediate dependencies under `L4` bounds without intermediate human review, **always stopping with `T` itself in `review`** for a single consolidated human gate. New proposals linked into the chain later by agents still wait for human approval.
     - **`STOP before` (`yolo_mode = 'stop_before'`)** on any sensitive node (migrations, releases, governance): agents complete every dependency and halt cleanly before starting that node, rendered with a protanomaly-safe `⬢ STOP` badge + dashed ring.
     - Unconditionally obeys `D-10` `L4` preconditions (known pricing, budget/wall caps, kernel FS sandbox confinement, `WorkspaceTrust == Trusted`, Control Plane `Deny`).
4. **Frictionless Triage, Scoped Undo & Interoperability**:
   - **Continuous Review flow**: marking a card `done` or sending it back with feedback immediately advances the task panel to the next card in `review` within active filters.
   - **Global `Waiting for you` bell**: agent questions (`ask_question`) lift cards to `waiting_for_you`, surface above `review` in a cross-tenant/cross-sprint notification bell, and clear automatically on the next resolution note.
   - **Conflict-safe Scoped Undo/Redo**: human board edits compare and increment `mission_tasks.rev` (optimistic concurrency), so Undo/Redo never clobbers concurrent agent mutations (refusing to undo a field modified by a newer revision).
   - **Optional Interop Exports**: `curia-core` can export a self-contained read-only HTML board snapshot (for PRs/stakeholders) and optionally import/export `kanvas.json` for interoperability with external Git-tracked repos — while SQLite WAL remains the sole ACID source of truth inside `Onyx Curia`.

### D-13. Local-First One-Time Purchase Economics (Zero Subscription)

- The `Onyx Curia` Daemon (`curia-daemon`) runs on user hardware (Mac/Windows/Linux workstation, Mac Mini, home server, or BYO VPS) with user-supplied LLM keys, local models (Ollama/vLLM/LM Studio), or external CLI harnesses.
- Mobile & Watch connect directly over LAN (mDNS), Tailscale/WireGuard, or user HTTPS.
- Notifications use BYO sinks (`ntfy`, Matrix, Slack, webhooks) or an optional stateless, end-to-end encrypted (`X25519 + ChaCha20-Poly1305`) wake-up ping relay to APNs/FCM carrying zero plaintext code/diffs — keeping vendor cloud cost near zero so **one-time App Store / Desktop purchase** is permanently sustainable.

### D-14. Phased Delivery & Graduation Gates (Phases 1 → 4)

- **Phase 1 (Open-Core Engine + Onyx Curia Remote Ops, Curia Board & Single-Startup MVP)**: Land `engine-00`..`engine-03` in `S:\sources\OnYX`; ship `curia-core` + SQLite WAL + **Curia Board** (personal/sprint Kanban + swimlane DAG + asymmetric approval gates + subgraph `YOLO up to here`/`STOP before`) + Desktop/Mobile exception & review inbox, kill switch, and on-demand Graph/TimeFreeze.
- **Phase 2 (50-Agent Fleet, Multi-Tenant Startups & The Plaza)**: DAG scheduler with fencing leases, Parent Orchestrator + The Plaza + `resource_locks`, Speculative Merge Arbiter, shared-cache worktrees, remote SSH/OCI runners, and `proposal1`/`proposal2` heterogeneous routing.
- **Phase 3 (Verifiable Software Factory & Evals)**: OpenSpec Startup Recipes, Verification Gates, `openonyx bench --runs N` solve-rate CI gates, Agent SBOM & cryptographic attestations per merge, organizational memory (ADRs/skills).
- **Phase 4 (Company of Companies & Ecosystem)**: Full multi-org RBAC/ABAC, hardened per-tenant isolation, mature watchOS/WearOS companions, marketplace of recipes/skills/drivers, and A2A/MCP cross-orchestrator interop.

---

## Open Questions

1. **First commercial client milestone for `Onyx Curia` private repo**: Confirm whether Milestone M2 starts with **GPUI Desktop + SwiftUI/Compose (`UniFFI`)** (Flagship Option A) or **Flutter + `flutter_rust_bridge`** (Fast Multi-Platform Option B) once `S:\sources\OnYX`'s open-source `engine-00`..`engine-03` tracks are complete.
2. **Optional Store Push Relay**: Confirm whether v1.0 of `Onyx Curia` includes the minimal zero-knowledge APNs/FCM wake-up relay alongside BYO `ntfy`/Matrix/Webhook sinks.

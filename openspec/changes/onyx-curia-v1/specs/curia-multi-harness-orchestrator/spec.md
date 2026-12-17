## ADDED Requirements

### Requirement: Multi-Tenant Consultancy Isolation and 50+ Parallel Fleet Scheduler

`Onyx Curia` SHALL isolate multiple independent clients, startups, and personal workspaces (`tenants`) on a single `curia-daemon` instance using mandatory `tenant_id` scoping across every SQLite WAL table, isolated filesystem roots, Git worktree namespaces, scoped LLM credentials, independent budgets, and isolated Plaza channels. Every active mission MUST have exactly one **Parent Orchestrator Agent** owning the mission spec, Curia Board DAG, budget, and acceptance gates. The Fleet Scheduler SHALL support 50+ concurrent workers via bounded concurrency pools, monotonic `lease_epoch` fencing tokens, heartbeats, idempotent retries, and **The Plaza** typed commons (`Contract`, `ResourceLock`, `Handoff`, `Question`, `Blocker`, `Directive`).

#### Scenario: Two client tenants run 25 parallel workers each with zero cross-tenant leakage

- **GIVEN** Tenant A ("Client-FinLedger") and Tenant B ("Startup-MedScan") are active simultaneously on one `curia-daemon`
- **WHEN** each runs 25 parallel workers across worktrees, Plaza channels, and approval queues
- **THEN** zero SQLite rows, Plaza messages, FTS5 timeline entries, resource locks, secrets, or worktree files from Tenant A are ever visible or mutable from Tenant B

#### Scenario: Expired worker lease is fenced out cleanly

- **GIVEN** a worker holding `lease_epoch = 4` stops heartbeating past `expires_at_ms`
- **WHEN** the Fleet Scheduler revokes `epoch = 4` and dispatches a replacement worker with `lease_epoch = 5`
- **THEN** any late events or merge submissions tagged `epoch = 4` are rejected (`409 Conflict`) and the replacement resumes cleanly from the last incremental `snapshots.onyxpack` + `agent-turn-recovery`

---

### Requirement: Unified Multi-Harness Adapter Registry with Honest Capability Badges

`curia-core` SHALL expose a pluggable `HarnessAdapter` registry (`harness_adapters`) orchestrating `openonyx engine` as its primary Tier-1 deterministic worker engine alongside external harnesses (`Claude Code`, `Codex`, `Gemini CLI`, `OpenCode`, `Ollama`/`vLLM`, and scoped `MCP`/`A2A` agents) under the exact same Policy Lattice, `WorkspaceTrust` gate, shared-cache Git worktrees, and **Speculative Merge Arbiter** (`openonyx worktree merge-preview` / `merge-apply` with `FIX-102` hardened Git, symlink/case-insensitive `.git` rejection, and TOCTOU verification).

Each adapter MUST declare an explicit `HarnessCapabilities` struct (`deterministic_ticks`, `time_freeze_and_rewind`, `timeline_search_rpc`, `native_plaza_tools`, `structured_approvals`, `supports_local_models`). The UI MUST display honest capability badges (`○ FULL DETERMINISTIC` for `openonyx engine`, `◇ WORKTREE-ONLY` for external CLIs) and MUST NOT fabricate tick-level TimeFreeze controls for harnesses that do not support them.

#### Scenario: Mixed fleet combines openonyx engine, Claude Code, and local Ollama workers into one clean merge queue

- **GIVEN** a mission assigns backend task `API-01` to `openonyx engine` (`guided`), UI task `UI-02` to external adapter `claude_code`, and unit-test task `QA-03` to `openonyx engine` backed by local `Ollama`
- **WHEN** all three complete inside isolated shared-cache worktrees
- **THEN** each commit enters the serialized Speculative Merge Arbiter, passes Control Plane + symlink + Verify Gate checks, emits an Agent SBOM recording its exact harness/model, and merges cleanly without mutating root `HEAD` or `.git/index`

#### Scenario: Untrusted external harness attempt to touch Control Plane or symlink is blocked at merge

- **GIVEN** an external CLI harness inside a worktree modifies `.onyx/config.toml`, `.GIT/hooks/post-checkout`, or writes a symlink escaping the workspace
- **WHEN** `curia-daemon`'s Merge Arbiter evaluates `merge-preview` and `merge-apply`
- **THEN** the merge is hard-denied (`control_plane_denied` / `symlink_merge_denied`), zero bytes are written to root, and a `Critical` audit event is appended to the `blake3` audit chain

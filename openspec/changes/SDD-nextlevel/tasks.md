# Tasks: SDD-nextlevel

> Execution is split cleanly across two repositories:
> - **Part A (Tracks `engine-00` .. `engine-03`)**: Executed in **this open-source repository (`S:\sources\OnYX`)**, keeping `onyx-core` and souls at 0 external dependencies and zero new crates in `Cargo.lock`.
> - **Part B (Milestones `M1` .. `M4`)**: Executed in the **separate closed-source `Onyx Curia` repository** once Part A's `onyx.engine.v1` contract is green.

---

## Part A — Open-Source `S:\sources\OnYX` (Open-Core Headless Engine)

### Track `engine-00`: Critical `proposal1` & `proposal2` Harness Foundations

- [ ] 0.1 Complete `proposal1` `agent-turn-recovery` (`D-5`): inject deterministic synthetic error `tool_result` + 1 system note for orphan tool calls on the first tick after restore; verify red-to-green test (`orphan_tool_call_repaired_on_restore`).
- [ ] 0.2 Complete `proposal1` `agent-turn-meter` (`D-4`): project cache-safe `[meter]` line on last user/tool-result message with wall-time entering via `Ingress`; verify Anthropic `cache_control` prefix invariance and `ONYXTR2` replay parity.
- [ ] 0.3 Complete `proposal2` `llm-model-limits` & `context-token-budget` (`D-1`..`D-3`): add optional `context_tokens`, `price_in`, `price_cached_in`, `price_out` to `onyx-workspace/src/llm_profile.rs`; make `estimate_usage_cost_usd` return `Option<f64>` (`unknown`, never `0.0`); auto-compact on reported token budget; expose serializable `SessionTelemetrySnapshot`.
- [ ] 0.4 Complete `proposal2` `tool-call-validation`, `agent-guided-profile`, and `agent-harness-switch` (`D-5`..`D-7`): implement `guided` (`localise → repair → validate`) and runtime `/harness guided|classic|free` persisted in graph/snapshots/replay (refusing `free` when effective sandbox is `off`).

### Track `engine-01`: Open Wire Protocol (`onyx-engine-proto`)

- [ ] 1.1 Red tests first: add contract serialization tests for `EngineStartSpec` (default `stream_tokens = false`, strict `execution_id` charset `[A-Za-z0-9_.-]{1,128}` forbidding `:`), `EngineEvent` (`branch_epoch` + `descriptor_hash` on `ApprovalNeeded`), `EngineCommand`, canonical `operation_key` formatting, and secret-scrubbed preview bounds.
- [ ] 1.2 Create workspace member `onyx-engine-proto` (`Cargo.toml` depending only on `serde`, `serde_json`, `blake3` — zero new crates) with `spec.rs`, `event.rs`, `command.rs`, `plaza.rs`, `forensics.rs`.
- [ ] 1.3 Verify `cargo test -p onyx-engine-proto --locked` and `cargo tree -p onyx-core -p onyx-soul -p onyx-soul-agents` (zero `crates.io` deps).

### Track `engine-02`: Headless Worker Mode (`openonyx engine`) & Plaza Bridge

- [ ] 2.1 Red tests first (`open-onyx/tests/engine_stdio.rs`, `engine_recovery.rs`, `engine_security.rs`):
  - `engine_stdio_silent_by_default_and_on_demand_stream_toggle`
  - `engine_stdio_tick0_empty_graph_begin_event_and_execution_root_validation`
  - `engine_stdio_multi_approval_out_of_order_and_idempotent_dedupe`
  - `engine_stdio_kill_halts_process_tree_under_250ms`
  - `engine_stdio_refuses_l4_on_any_unconfined_sandbox_windows_or_no_bwrap_linux`
  - `engine_stdio_on_demand_graph_diff_timefreeze_rewind_branch_epoch_and_fork`
  - `engine_stdio_crash_recovers_tr_wal_and_replays_manifest_bit_identically`
  - `engine_stdio_pack_streaming_scan_and_bounded_zlib_rejects_zip_bomb`
  - `engine_stdio_plaza_tools_and_inbound_directive_replay_offline`
- [ ] 2.2 Implement `IncrementalTranscriptWriter` (`open-onyx/src/pack.rs`) writing checksummed frames + `sync_data()` to sibling `transcript.tr.wal` (compacting to canonical `ONYXTR2` on clean exit, torn-tail recovery on `inspect`/`replay`), plus `PackSnapshotStore` streaming header scan, `sync_data()`, and bounded zlib decompression (`take(raw_len + 1)` + hard cap).
- [ ] 2.3 Implement generic opt-in `PlazaTransport` and `plaza_post`/`plaza_query`/`plaza_claim_lock`/`plaza_handoff` tools in `onyx-workspace/src/plaza_bridge.rs` (disabled by default in standalone `openonyx`).
- [ ] 2.4 Implement `EngineDriver` and `openonyx engine [--stdio | --bind <addr>]` in `open-onyx/src/engine.rs` & `open-onyx/src/main.rs`, executing tick-0 `begin_event` on empty graph + writing `engine.manifest.json` (wired into `openonyx replay`), validating `execution_root(...)` before approvals, tracking multi-approval `BTreeMap` with `branch_epoch` + `descriptor_hash`, `< 250 ms` `ProcessJob` kill path, uniform `is_hard_fs_net_isolated` `L4` gate, and on-demand forensic RPCs (`QueryGraphTopology`, `QueryWorkspaceDiff`, `TimeFreeze`, `Rewind`, `Fork`).
- [ ] 2.5 Verify all tests in 2.1 pass in debug and release.

### Track `engine-03`: Fleet Worktree Hardening & JSON Merge Arbiter

- [ ] 3.1 Red tests first (`onyx-workspace/tests/workspace.rs`, `open-onyx/tests/engine_parallel.rs`):
  - `shared_cache_dirs_trusted_passes_cache_strips_secrets`
  - `shared_cache_dirs_untrusted_ignored_with_warning`
  - `worktree_git_hardened_ignores_hooks_ext_diff_and_gpgsign`
  - `worktree_merge_preview_and_apply_checked_json_contract`
  - `worktree_merge_apply_aborts_on_toctou_root_change`
  - `worktree_merge_denies_control_plane_case_variant_git_and_symlinks`
  - `ten_parallel_engine_workers_plaza_handoff_and_serialized_merge`
- [ ] 3.2 Add trust-gated `shared_cache_dirs` to `SandboxConfig` (`onyx-workspace/src/sandbox.rs`, `policy.rs`) and wire hardened Git (`FIX-102` + `commit.gpgsign=false` + `--no-ext-diff`) and symlink-safe atomic rollback merge into `WorktreeManager` (`onyx-workspace/src/worktree.rs`).
- [ ] 3.3 Expose `openonyx worktree merge-preview --json` and `openonyx worktree merge-apply --json` in `open-onyx/src/main.rs` & `ops.rs`.
- [ ] 3.4 Run full OnYX CI verification gate:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked`
  - `cargo test --workspace --release --locked`
  - `cargo doc --workspace --no-deps --locked`
  - `cargo tree -p onyx-core -p onyx-soul -p onyx-soul-agents`
  - `cargo audit` & `cargo deny check`
- [ ] 3.5 Update `README.md`, `README_es.md`, `open-onyx/README.md`, and `docs/manual/` (honest docs: document only shipped open-source engine capabilities).

---

## Part B — Closed-Source `Onyx Curia` Repository (Commercial Operations Center & Startup Factory Milestones)

### Milestone `M1`: `curia-core` + Local-First Daemon + SQLite WAL + Curia Board Engine (Phase 1 & 2 Core)

- [ ] M1.1 Bootstrap private `Onyx Curia` Cargo workspace (`curia-core`, `curia-daemon`) importing `onyx-engine-proto` (MIT/Apache-2.0) and spawning `openonyx engine --stdio` workers.
- [ ] M1.2 Implement multi-tenant SQLite WAL + FTS5 schema (`D-8`) including `sprints`, enriched `mission_tasks` (with optimistic `rev` and `branch_epoch`), normalized `task_dependencies` (with reverse index for `WITH RECURSIVE` DAG queries), `task_notes` (with safe local image attachments), tamper-evident `blake3` `audit_events` hash chain, and atomic `approvals` frontier scoped by `UNIQUE(tenant_id, operation_key, branch_epoch)` + `descriptor_hash`.
- [ ] M1.3 Implement **Curia Board** domain engine in `curia-core` (`D-12b`): SQLite `WITH RECURSIVE` acyclic DAG validator, dynamic `blocked` computation, asymmetric Human-in-the-Loop state machine (`proposed → todo → doing → waiting_for_you → review → done`), human-vs-agent mutation guards, subgraph `YOLO up to here` & `STOP before` resolver wired to `L4`, transitive edge reduction, optimistic-`rev` conflict-safe scoped Undo/Redo, and optional read-only HTML / `kanvas.json` import-export bridge.
- [ ] M1.4 Implement Parent Orchestrator runtime, 50-agent Fleet Scheduler (`lease_epoch` fencing, heartbeats, retries, cost-aware routing), **The Plaza** + `resource_locks`, and Speculative Merge Arbiter.
- [ ] M1.5 Implement Policy Lattice (`Org > Team > Project > Mission > Agent`), default Bounded-YOLO (`L4`) honesty gates, `RiskScorer`, Device Pairing (`Ed25519`/WebAuthn), Anti-Replay Approval Inbox, Global/Tenant/Mission Kill Switch, and BYO Webhook/Push Outbox.

### Milestone `M2`: Desktop Command Center & Curia Board UI (Silent-by-Default + On-Demand Forensics)

- [ ] M2.1 Expose `curia-core` ViewModels & commands via `UniFFI` (for GPUI/SwiftUI/Compose) or `flutter_rust_bridge` (for Flutter).
- [ ] M2.2 Build **Curia Board** native UI in Desktop & Mobile: Personal/Sprint Kanban view (drag-and-drop columns, sprint switcher & backlog, batch proposal approval, continuous `Review` triage queue, mobile single-column + state bar), Swimlane DAG Graph view (topological layout, transitive reduction, auto-folded `done` stubs, right-click `YOLO up to here` / `STOP before` & edge wiring, manual ordering), and global `Waiting for you` escalation bell.
- [ ] M2.3 Build Desktop operations cockpit around Curia Board: Multi-Tenant Startup Switcher, 50-agent Fleet Gauge, Plaza Inspector, Exception Inbox, Global Kill Switch, and **On-Demand** Glass-Box Graph (`Lanes`/`List`/`Classic`) + TimeFreeze/Rewind/Fork drawer (protanomaly-safe cues `○`/`◇`/`△`/`⬢`).

### Milestone `M3`: Smartphone & Smartwatch Native Apps + One-Time Purchase Store Integration

- [ ] M3.1 Ship iOS/watchOS (SwiftUI: Live Activities, Dynamic Island, Watch Complications, FaceID step-up) and Android/WearOS (Compose: WearOS Tiles, BiometricPrompt step-up) over LAN/Tailscale/HTTPS + optional zero-knowledge E2E wake-up relay.
- [ ] M3.2 Integrate one-time purchase unlock (StoreKit 2 / Google Play Billing / Desktop license key — zero subscription) and offline signed action queue.

### Milestone `M4`: Verifiable Software Factory, Evals & Company of Companies (Phase 3 & 4)

- [ ] M4.1 Add OpenSpec Startup Recipes, Verification Gates, `openonyx bench --runs N` eval-as-CI routing feedback, and per-merge **Agent SBOM** attestation.
- [ ] M4.2 Add remote SSH/OCI/LAN runner fleet pooling, multi-org RBAC/ABAC, recipe/skill marketplace, and A2A/MCP cross-orchestrator interop.

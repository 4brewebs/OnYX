# Tasks: onyx-curia-v1

> Execution is cleanly split across the open-core boundary:
> - **Track `open-core-00` (Small Open-Core Extension in `S:\sources\OnYX`)**: Adds read-only `timeline_search` (sibling to `timeline_info`) and `QueryTimelineSearch` RPC in `onyx-engine-proto` / `open-onyx` with **0 new crates** and **0 board/UI code** in `S:\sources\OnYX`. Builds directly on [`SDD-nextlevel`](../SDD-nextlevel/tasks.md) Tracks `engine-00`..`engine-03`.
> - **Milestones `V1-M1` .. `V1-M4` (Closed-Source `Onyx Curia` Repository)**: `curia-core`, `curia-daemon`, `curia-desktop` (`Tauri 2` + Svelte 5 + Canvas2D/WebGPU for Linux/Windows/macOS), and native `UniFFI` companions (`curia-ios`/`watchos`, `curia-android`/`wearos`).

---

## Track `open-core-00`: Zero-Token `timeline_search` & `QueryTimelineSearch` (`S:\sources\OnYX`)

- [ ] 0.1 Red tests first (`open-onyx/tests/timeline_search.rs`, `onyx-workspace/tests/workspace.rs`):
  - `timeline_search_finds_pre_compaction_decision_and_mutation_with_zero_vault_access`
  - `timeline_search_filters_by_path_symbol_kind_and_tick_range`
  - `timeline_search_scrubs_secrets_and_enforces_2kib_and_10_hit_caps`
  - `timeline_search_replays_bit_identically_offline_in_onyxtr2`
  - `engine_stdio_query_timeline_search_rpc_returns_correlated_hits`
- [ ] 0.2 Register `timeline_search` schema alongside `timeline_info` in `onyx-workspace/src/tools.rs` (`is_host_timeline_tool`).
- [ ] 0.3 Implement pure-Rust in-memory `AgentGraph` trace searcher in `open-onyx/src/ops.rs` and wire host execution in `open-onyx/src/session.rs` (`scrub_secrets` before truncation, `<= 160` char snippets, `<= 2048` byte payload cap, `<= 10` hits).
- [ ] 0.4 Add `EngineCommand::QueryTimelineSearch { request_id, filter }` to `onyx-engine-proto` and wire handler in `open-onyx/src/engine.rs`.
- [ ] 0.5 Verify OnYX CI gates (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo tree -p onyx-core -p onyx-soul -p onyx-soul-agents`).

---

## Milestone `V1-M1`: `curia-core` + `curia-daemon` + SQLite WAL/FTS5 + Curia Board Engine

- [ ] M1.1 Bootstrap private `onyx-curia` Cargo workspace (`curia-core`, `curia-daemon`) importing `onyx-engine-proto` (MIT/Apache-2.0) and spawning `openonyx engine --stdio` workers.
- [ ] M1.2 Implement complete multi-tenant SQLite WAL + FTS5 schema (`D-7`): `tenants`, `projects`, `sprints`, `missions`, `mission_tasks` (`rev` + `branch_epoch`), `task_dependencies` + `idx_task_deps_reverse`, `task_notes`, `harness_adapters`, `timeline_index` + `timeline_fts`, `agent_leases`, `plaza_messages` + `plaza_fts`, `resource_locks`, `merge_queue`, `approvals` (`UNIQUE(tenant_id, operation_key, branch_epoch)` + `descriptor_hash`), `audit_events` (`blake3` chain), `devices`, `vault_pointers`, `agent_sboms`.
- [ ] M1.3 Implement **Curia Board** domain engine (`D-3`) with red-to-green tests:
  - `curia_board_rejects_cycles_via_with_recursive_and_computes_blocked`
  - `curia_board_enforces_asymmetric_hitl_authority_and_human_started_lock`
  - `curia_board_subgraph_yolo_up_to_here_and_stop_before_respect_l4_gates`
  - `curia_board_optimistic_rev_undo_refuses_to_clobber_concurrent_agent_edit`
  - `curia_board_rejects_svg_attachments_and_exports_html_and_kanvas_json`
- [ ] M1.4 Implement **Policy Lattice**, uniform `L4` honesty gate (`is_hard_fs_net_isolated` on both Windows and no-`bwrap` Linux), `RiskScorer`, `(tenant_id, operation_key, branch_epoch)` + `descriptor_hash` frontier, and `< 250 ms` scoped/global Kill Switch.
- [ ] M1.5 Implement **Timeline Divergence Engine** (`timeline_fts` incremental indexing + cross-worker `< 5 ms` search + non-destructive `Fork` from `T_clean` + human-confirmed `Rewind` proposal, forbidding worker self-rewind).

---

## Milestone `V1-M2`: Desktop Flagship v1.0 (`curia-desktop` · Linux, Windows, macOS)

- [ ] M2.1 Define strict typed `CuriaViewModel` / `CuriaCommand` IPC boundary in `curia-core` (zero business logic in JS; `GPUI`-ready seam) and scaffold `Tauri 2` + Svelte 5 + Canvas2D/WebGPU shell with strict CSP (`default-src 'self'`, zero `eval`, zero remote scripts) and background `curia-daemon` persistence.
- [ ] M2.2 Build **Altitude 3 (Consultancy Portfolio)** & **Altitude 2 (Curia Board + The Plaza)**: multi-tenant client cards, spend/cache bars, synchronized Personal/Sprint Kanban + Swimlane DAG Canvas (transitive edge reduction, auto-folded `done` stubs, right-click `YOLO up to here`/`STOP before` & edge wiring, continuous `Review` queue, global `Waiting for you` bell).
- [ ] M2.3 Build **Altitude 0 (On-Demand Glass-Box & TimeFreeze)**: silent-by-default toggle, interactive `TimeFreeze` tick scrubber (`0 tokens`), `Ctrl+K` **Timeline Divergence Search** jumping directly to `T_div` / `T_clean` with 1-click `Fork` / `Rewind`, `Scent` AST heat unified diff, and Agent SBOM viewer.
- [ ] M2.4 Accessibility & packaging verification on Linux (AppImage/deb), Windows (MSI/NSIS), and macOS (DMG): protanopia/achromatopsia audit (`○`/`◇`/`△`/`⬢` + WCAG AA contrast), `prefers-reduced-motion`, `forced-colors`, full keyboard navigation, and `Esc × 2` `< 250 ms` Kill Switch E2E tests.

---

## Milestone `V1-M3`: Multi-Harness Hangar, Budget-Democratic Routing & Contextual Steering (Opt-In Voice)

- [ ] M3.1 Implement `HarnessAdapter` registry (`curia-core/src/harness.rs`) supporting `openonyx engine` (Tier-1 deterministic), external CLIs (`Claude Code`, `Codex`, `Gemini CLI`, `OpenCode`), local `Ollama`/`vLLM`/`LM Studio` (`LocalZeroCost`), and scoped `MCP`/`A2A` under shared-cache worktrees, `FIX-102` hardened Git, symlink-safe Speculative Merge Arbiter, and honest capability badges (`○ FULL DETERMINISTIC` vs `◇ WORKTREE-ONLY`).
- [ ] M3.2 Build **Altitude 1 (Multi-Harness Hangar)** and **Token Frugality Engine** (`D-5`): all three routing presets (`Bootstrap Local-Only $0`, `Frugal 85/15`, `Frontier Fleet`), prompt-cache hit-rate alerts, Plaza anti-broadcast enforcement, honest `Option<f64>` / `LocalZeroCost` pricing, and hard per-mission/sprint/tenant `max_usd` circuit breakers (`full_local_only_bootstrap_sprint_zero_api_spend`).
- [ ] M3.3 Build **Skydive-Inspired Contextual Steering** (`D-2`): keyboard/text-first Steering Bar (`Ctrl+K` feeding `ViewContext` JSON `<= 2 KiB`, zero video frames, 100 % feature parity), declarative `OverlayHint` visual callouts over DAG/diffs/Sprout previews, text-driven Divergence Search (`"find where X happened and fork before it"`), and strictly opt-in Voice input adapter (off by default, zero overhead when disabled).

---

## Milestone `V1-M4`: Native Mobile & Smartwatch Companions + One-Time Purchase Release

- [ ] M4.1 Expose `curia-core` over **Mozilla `UniFFI`** and build thin native **SwiftUI** (iOS/watchOS: Live Activities, Dynamic Island, Watch Complications, FaceID step-up) and **Kotlin Compose** (Android/WearOS: Tiles, BiometricPrompt step-up) clients.
- [ ] M4.2 Implement `Ed25519` / WebAuthn Passkey device pairing over LAN (mDNS), Tailscale/WireGuard, and user HTTPS + optional stateless zero-knowledge E2E (`X25519 + ChaCha20-Poly1305`) push wake-up relay + offline signed decision queue.
- [ ] M4.3 Implement offline `Ed25519` Major-LTS perpetual license verification (`Personal & Freelance 29 €` / `Startup & Company 300 € or 0.5% Warrant` / `Enterprise`, zero phone-home DRM, always-free `1.x` security & bug patches), one-time store companion unlock (`9,99 €` Mobile + Watch included on StoreKit 2 / Google Play Billing), verifiable per-merge **Agent SBOM** export for client delivery, and full offline acceptance tests (`offline_lts_license_runs_without_phone_home_drm`, `full_offline_consultancy_run_zero_cloud_calls`).

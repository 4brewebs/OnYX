# Design: add-fs-delete-and-timeline-info

## 1. `fs_delete` Safety & Integration

- **Path resolution (`WorkspacePolicy::resolve_for_delete`)**:
  - Rejects empty paths, NUL bytes, workspace root itself, and paths outside `self.root` via `join_raw`.
  - Verifies the parent directory through `verify_components` so no ancestor symlink escapes `self.root`.
  - Joins the final file name onto the canonical parent without following a final symlink (`symlink_metadata`).
  - Rejects any path inside `.git/` (case-insensitive component match), any Control Plane path (raw and resolved), directories (`is_dir()`), symlinks (`is_symlink()`), and non-regular files (`!is_file()`).
- **Permissions & modes**:
  - Added to `is_mutating_tool`, `approval_required_names`, `extract_rule_subject` (`path`), `evaluate_permission_in_mode` (control-plane `Deny`), and `WorkspacePolicy::for_worktree` (`fs_delete(*)`).
  - Blocked in `Plan` and `Explore` modes automatically.
- **Checkpoints, ledger, preview & UI**:
  - `WorkspaceToolBridge` captures a pre-mutation Git tree checkpoint before executing `fs_delete` (same as `fs_write`/`fs_edit`) and embeds `[checkpoint:<head>:<tree>]` in the observation.
  - `WorkspaceLedgerSystem` records `ws.effect.*` as `AutoReversible` with the checkpoint SHA, so `/undo` and `/rewind` restore deleted tracked files.
  - `preview_tool_diff` renders a capped unified deletion diff (`--- a/<rel>`, `+++ /dev/null`, `-...` lines) or a binary summary line for non-UTF-8 files.
  - `WorkspaceTools::fs_delete` invalidates `seen_reads` for the deleted path.
  - `WorkspaceWatch` automatically fires `WsCause::Tool` via `is_mutating_tool("fs_delete")`; `workspace_view::resolve_tick_view` treats `fs_delete` as a checkpointed filesystem tool (not `approx`).

## 2. `timeline_info` Read-Only Metadata Tool

- **Schema & dispatch**:
  - Schema declared in `onyx-workspace/src/tools.rs` (`timeline_info`, `requires_approval: false`, optional boolean `include_vault_sessions`, default `false`).
  - Included in `WorkspaceTools::all_tool_names_with_subagents()` and `schemas_with_subagents_and_drivers(true, ..)`, with `is_host_timeline_tool("timeline_info") == true`.
  - `WorkspaceToolBridge` skips `is_host_timeline_tool`; `SubagentManagerDriver` dispatches it (checking explicit `deny` rules if configured) and is never instantiated in `openonyx replay`, preserving 0-I/O deterministic replay.
- **Metadata computation (`open-onyx/src/time_debug.rs`)**:
  - Pure helper `collect_timeline_info(...)` gathers:
    - Live state from `TimeDebugState` (or graph fallback when `TimeDebugState` is absent, e.g. `openonyx run`): `present_tick`, `cursor_tick`, `frozen`, `ram_ring_count`, `ram_ring_range`.
    - Active persistence state from `SharedPackStore` (or `snapshot_dir` fallback): `persistence_enabled`, `active_branch` (short dir name, never full host path), `lineage_root` (stem before `.fork-`), `fork_count`, and sibling lineage `branches` (`label`, `parent`, `fork_suffix`, `is_active`, `milestones_count`, `first_tick`, `latest_tick`, capped at 64 with `branches_truncated`).
    - Active milestones (last 32 `{ tick, tag }` + `milestones_total`), plus live `recorded_effects_count`, `checkpointed_effects_count`, and `pending_revert_files_count`.
    - Optional `vault_sessions` summary (when `include_vault_sessions: true`): short session directory names under `.onyx/vault/` excluding `unassigned` and `subagent-logs` (capped at 64).
  - Never reads raw snapshot payloads (`load_tick` is never called) and never exposes absolute host paths or secret contents.

# Tasks: add-fs-delete-and-timeline-info

## 1. `fs_delete` in `onyx-workspace`
- [x] 1.1 Update `onyx-workspace/src/policy.rs`: add `"fs_delete"` to `is_mutating_tool`, `extract_rule_subject`, `evaluate_permission_in_mode`, and `for_worktree`; implement `WorkspacePolicy::resolve_for_delete` blocking escapes, `.git/**`, Control Plane paths, directories, symlinks, and non-regular files.
- [x] 1.2 Update `onyx-workspace/src/tools.rs`: register `fs_delete` in tool lists, `approval_required_names`, `schemas`, `execute_with_tick`, `preview_tool_diff`, and implement `WorkspaceTools::fs_delete` with `invalidate_seen_file`.
- [x] 1.3 Update `onyx-workspace/src/bridge.rs` and `onyx-workspace/src/state.rs`: capture pre-mutation Git checkpoints and record `AutoReversible` effects for `fs_delete`; skip `is_host_timeline_tool` in `WorkspaceToolBridge`.

## 2. `timeline_info` in `onyx-workspace` + `open-onyx`
- [x] 2.1 Declare `timeline_info` schema, `is_host_timeline_tool`, and tool-name registration in `onyx-workspace/src/tools.rs` & re-export in `onyx-workspace/src/lib.rs`.
- [x] 2.2 Implement read-only `collect_timeline_info` (metadata-only, bounded, no absolute host paths, no raw snapshot payloads) in `open-onyx/src/time_debug.rs`.
- [x] 2.3 Wire `timeline_info` dispatch in `SubagentManagerDriver` (`open-onyx/src/subagent.rs`) and attach timeline context in `open-onyx/src/main.rs` (`chat`, `serve`, `run`).
- [x] 2.4 Update `open-onyx/src/workspace_view.rs` (`resolve_tick_view` treats `fs_delete` as exact fs effect) and `open-onyx/src/gemini.rs` (`BASE_INSTRUCTION` mentions `fs_delete` and `timeline_info`).

## 3. Tests & Verification
- [x] 3.1 Add unit & integration tests for `fs_delete` (happy path, permissions/modes, symlink/dir/control-plane/`.git` rejection, diff preview, checkpoint & `/undo` restore) in `onyx-workspace`.
- [x] 3.2 Add unit & end-to-end driver tests for `timeline_info` (active branch + sibling forks, no-persistence fallback, `include_vault_sessions`, no absolute paths/blobs, deny rule respected) in `open-onyx`.
- [x] 3.3 Run `cargo test -p onyx-workspace --locked`, `cargo test -p open-onyx --bin openonyx --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all -- --check`, and `openspec validate --all --strict`.

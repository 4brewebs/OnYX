# Tasks

## 1. Bridge hook (onyx-workspace)

- [ ] 1.1 Add `ToolCompletionHook` and `with_tool_completion_hook`, called after `push_reply` for executed root tools only; verify unit test `tool_completion_hook_fires_for_executed_root_tools_only` (fires for an executed `fs_write`; not for a denied call nor an isolated-worktree tool) with the existing bridge test scaffolding.

## 2. Triggers in the watcher

- [ ] 2.1 Wire `Tool`, `Tick` and `Rewind` causes with the rate and coalescing rules; verify unit tests (fake compute, injected clock) `tick_triggers_are_rate_limited_to_one_per_interval`, `tool_trigger_is_urgent_and_bypasses_interval`, `trigger_during_run_causes_exactly_one_rerun`, `no_subscribers_marks_dirty_and_connect_recomputes`, `status_request_while_dirty_recomputes` (D-20).
- [ ] 2.2 Trigger from `publish_snapshot` (tick change, restore-epoch change) and wire the hook and restore epoch in serve (`main.rs`); verify black-box tests in `open-onyx/tests/web_serve_workspace.rs`: `status_updates_after_fs_write_without_fresh`, `status_updates_after_shell_exec_that_writes_a_file`, `status_unchanged_for_read_only_tools_and_token_streaming`, `status_updates_after_external_edit_on_next_tick`, `status_updates_after_rewind`.

## 3. Verify

- [ ] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

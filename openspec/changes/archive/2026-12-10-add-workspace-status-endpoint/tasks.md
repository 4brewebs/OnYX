# Tasks

## 1. Core module (no HTTP) — SDD U1, status part

- [x] 1.1 Create `open-onyx/src/workspace_view.rs` with the constants, `GitRunner` (hardened env, `-c` flags, timeout, output caps) and register `mod workspace_view;` in `open-onyx/src/main.rs`; verify unit tests `git_runner_ignores_repo_fsmonitor_and_external_diff`, `git_runner_does_not_rewrite_index`, `git_runner_kills_on_timeout` (fake `git` sleeping 30 s → `Timeout` in < 7 s), `git_runner_caps_output`.
- [x] 1.2 Implement `compute_status` for `WsView::Live` (algorithm, field rules, confinement, digest, `fp`); verify unit tests `status_lists_added_modified_deleted_untracked_sorted_by_path`, `status_uses_empty_tree_before_first_commit`, `status_reports_not_git_and_git_missing`, `status_in_repo_subdirectory_is_relative_and_ignores_outside_changes`, `status_digest_changes_on_same_counts_edit`, `status_digest_stable_without_changes`, `status_file_fp_changes_on_same_counts_edit_and_is_stable_otherwise`, `status_hides_secret_like_ignored_and_fs_read_denied_paths_and_counts_them`, `status_caps_files_and_sets_truncated` (2100 files), `untracked_binary_and_too_large_are_classified_without_full_read`, `symlink_is_listed_as_symlink_and_never_read`, `symlinked_parent_directory_is_not_followed`, `fifo_is_never_opened`.

## 2. Watcher core — SDD U2, Initial and Fresh only

- [x] 2.1 Implement `WorkspaceWatch` (thread `onyx-ws-watch`, `boot` from `fill_os_random`, `rev`, digest comparison, injectable compute and clock, `Initial`/`Fresh` causes, git mutex, quit wiring); verify unit tests `unchanged_digest_does_not_bump_rev`, `changed_digest_bumps_rev`, `fresh_waits_for_result_and_times_out_with_cached`, `watch_thread_exits_on_quit` (joins within 1 s), and a review check that `trigger` only locks, sets fields and notifies.

## 3. HTTP route and guard — SDD U3, status part

- [x] 3.1 Add `GET /api/v1/workspace/status[?fresh=1]` in the authenticated `match` (`web.rs:2739`), serialising the contract; `no_workspace` when the hub has no `workspace_root`; verify black-box tests in new `open-onyx/tests/web_serve_workspace.rs`: `workspace_status_live_matches_disk`, `workspace_status_has_no_file_content`, `workspace_status_unavailable_when_not_a_git_repo`, `workspace_status_same_rev_without_changes`, `workspace_status_new_boot_after_restart`.
- [x] 3.2 Extract the Fetch Metadata/Origin check from the POST guard into a private fn and apply it to `GET /api/v1/workspace/*`; verify `workspace_endpoints_require_authentication`, `workspace_endpoints_reject_invalid_bearer_without_cookie_fallback`, `workspace_endpoints_reject_cross_site_fetch_metadata`, `workspace_endpoints_reject_foreign_origin_without_fetch_metadata`, `existing_get_routes_are_not_affected_by_the_new_guard`, and that the existing POST guard tests stay green.

## 4. Verify

- [x] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass (after `fix-sandbox-pids-limit` is merged).

## Workflow follow-up

- Vitral's `workspace-chat-block` consumes this contract; docs land in `update-docs-and-doctor-for-0-2-1`.

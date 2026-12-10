# Tasks

## 1. Resolution (pure)

- [x] 1.1 Add `live_effects_snapshot` and the pure resolver; verify unit tests `tick_resolution_picks_first_later_effect_with_tree`, `tick_resolution_marks_approx_when_non_fs_effect_in_between`, `tick_resolution_rejects_malformed_shas`.

## 2. HTTP

- [x] 2.1 Handle `?tick=N` in status and diff, with LRU and 503; verify black-box tests `tick_view_matches_state_before_first_later_edit`, `tick_view_without_checkpoint_is_unavailable_not_guessed`, `tick_view_rejects_non_numeric_tick`, `tick_view_never_uses_client_supplied_sha` (fake git logs its args), `tick_view_in_repo_subdirectory_does_not_report_outside_files_as_deleted`, `tick_view_uses_checkpoint_head_not_current_head`, `tick_diff_404_for_path_not_in_that_view`, `tick_view_ids_are_stable`.

## 3. Verify

- [x] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

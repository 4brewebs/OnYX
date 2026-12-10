# Tasks

## 1. Pure computation

- [x] 1.1 Implement `compute_last_run` and `WebLastRun`; verify unit tests `last_run_none_without_shell_or_verify`, `last_run_from_declared_command_maps_exit_codes`, `last_run_ignores_non_test_shell_when_a_test_command_is_declared`, `last_run_without_declared_command_is_generic_not_test`, `last_run_ignores_rules_from_untrusted_config`, `last_run_from_verify_markers_pass_fail_blocked`, `last_run_running_until_terminal_entry`, `last_run_excerpt_bounded_ansi_stripped_and_scrubbed`, `excerpt_uses_the_same_mark`, `last_run_ignores_subagents`, `last_run_run_id_is_the_seq_of_the_call_and_stable`.

## 2. Snapshot wiring

- [x] 2.1 Add `last_run` to `WebStateSnapshot` and compute it in `publish_snapshot` from the received graph; verify black-box tests `last_run_after_rewind_before_the_run_is_null`, `last_run_after_rewind_after_the_run_is_kept`, `last_run_in_frozen_scrub_follows_cursor`, and that existing `onyx.web.state.v1` tests stay green.

## 3. Verify

- [x] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

# Tasks

## 1. Diff core — SDD U1, diff part

- [ ] 1.1 Implement `validate_rel_path` and `compute_diff` (live), header stripping, untracked synthesis, limits, redaction; verify unit tests `diff_rejects_bad_paths` (table: `""`, `/etc/passwd`, `../x`, `a/../b`, `./a`, `-x`, `--output=/tmp/x`, `a\0b`, `a\\b`; asserts `/tmp/x` absent), `diff_rejects_paths_not_in_changeset`, `diff_strips_headers_and_starts_at_hunk`, `diff_synthesizes_untracked_file`, `diff_truncates_bytes_lines_and_long_lines`, `diff_scrubs_secrets_and_sets_redacted`, `diff_replaces_redacted_with_presentation_mark`, `diff_never_emits_raw_secret`, `scrub_secrets_token_unchanged_outside_panel`.

## 2. HTTP route — SDD U3, diff part

- [ ] 2.1 Add `GET /api/v1/workspace/diff` with 400/404/409/503 handling; verify black-box tests in `open-onyx/tests/web_serve_workspace.rs`: `workspace_diff_requires_rev_and_returns_409_when_stale`, `workspace_diff_traversal_and_absolute_paths_never_leak_canary` (also `%2e%2e%2f` and double encoding), `workspace_diff_option_like_path_is_not_interpreted_by_git`, `workspace_busy_returns_503_with_retry_after` (fake `git` sleeping 2 s holds the mutex), `workspace_diff_redacts_secret_end_to_end`.

## 3. Verify

- [ ] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

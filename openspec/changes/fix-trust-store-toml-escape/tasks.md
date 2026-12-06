# Tasks

## 1. Red test

- [ ] 1.1 Take Forja's `onyx-workspace/tests/trust_store.rs` (branch `test/develop-ports`, `67fd3df`) into the tree if it is not already there; verify `workspace_path_with_newline_does_not_corrupt_the_store` fails with `cargo test -p onyx-workspace --test trust_store -- --ignored` on add4345.
- [ ] 1.2 Add `workspace_path_with_carriage_return_round_trips` (path with `\r`; trust, list, evaluate) and `workspace_path_cannot_forge_a_second_record` (path `a\n[[workspace]]\nroot = "x"`; exactly one listed root, none equal to `x`) to the same file; verify both fail on add4345. Mark each `#[cfg(unix)]`.

## 2. Fix

- [ ] 2.1 In `onyx-workspace/src/trust.rs` make `escape_toml_string` also replace `\n` and `\r` with their two-character escapes (after the `\` and `"` replacements); verify the three tests of 1.1 and 1.2 pass.
- [ ] 2.2 Remove the `#[ignore = "BUG: …"]` from `workspace_path_with_newline_does_not_corrupt_the_store`; verify `cargo test -p onyx-workspace --test trust_store` runs it and passes (no ignored tests left in that file), and that `workspace_path_with_quote_backslash_and_hash_round_trips` and `corrupt_store_fails_closed_and_is_not_overwritten` still pass.

## 3. Docs

- [ ] 3.1 Add a CHANGELOG `[Unreleased]` Fixed entry for FIX-103; verify it says a workspace path with a line break no longer corrupts `trusted_workspaces.toml`.

## 4. Verify

- [ ] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

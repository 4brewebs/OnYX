# Tasks

## 1. Red test

- [ ] 1.1 Add `checkpoint_and_restore_ignore_repo_fsmonitor_and_external_diff` (canary scripts in the repo's own `.git/config`; checkpoint then restore) to `onyx-workspace` tests; verify it fails on add4345.

## 2. Hardened helper

- [ ] 2.1 Add `git_cmd(root)` with the environment, `-c` flags, null stdin and timeout of design.md; verify unit tests `git_cmd_clears_env_and_sets_safe_config` and `git_cmd_kills_on_timeout` (fake `git` in a temp `PATH` that sleeps 30 s → failure in < 7 s for a 5 s call).
- [ ] 2.2 Migrate every `Command::new("git")` in `onyx-workspace/src/state.rs` to `git_cmd`; verify `rg 'Command::new\("git"\)' onyx-workspace/src/state.rs` returns only the helper, test 1.1 passes, and `checkpoint_does_not_write_real_index` passes.

## 3. Docs

- [ ] 3.1 Add a CHANGELOG `[Unreleased]` Security entry for FIX-102; verify it names `core.fsmonitor` and `diff.external`.

## 4. Verify

- [ ] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

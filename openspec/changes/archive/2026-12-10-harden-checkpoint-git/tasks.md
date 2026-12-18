# Tasks

## 1. Red test

- [x] 1.1 Add `checkpoint_and_restore_ignore_repo_fsmonitor` (canary script in the repo's own `.git/config`; checkpoint then restore) to `onyx-workspace` tests; verify it fails on add4345.
- [x] 1.2 Add `checkpoint_and_restore_neutralize_repo_filters` (`filter.<x>.clean`/`smudge`/`process` drivers from `.git/config` and an `include.path` file, referenced from `.gitattributes` and `info/attributes`, with `required=true`); verify it fails before the filter neutralization.

## 2. Hardened helper

- [x] 2.1 Add `git_cmd(root)` with the environment, `-c` flags, null stdin and timeout of design.md; verify unit tests `git_cmd_clears_env_and_sets_safe_config` and `git_cmd_kills_on_timeout` (fake `git` in a temp `PATH` that sleeps 30 s → failure in < 7 s for a 5 s call).
- [x] 2.2 Migrate every `Command::new("git")` in `onyx-workspace/src/state.rs` to `git_cmd`; verify `rg 'Command::new\("git"\)' onyx-workspace/src/state.rs` returns only the helper, tests 1.1 and 1.2 pass, and `checkpoint_does_not_touch_real_index` passes.

## 3. Docs

- [x] 3.1 Add a CHANGELOG `[Unreleased]` Security entry for FIX-102; verify it names `core.fsmonitor` and `diff.external`.

## 4. Verify

- [x] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

# Tasks

## 1. Red tests with the real binary

- [ ] 1.1 Add `rewind_from_subdir_keeps_files_outside_workspace` (`openonyx serve` with `ServeGuard` + `FakeOpenAi` scripted `fs_write`, `TempWorkspace` with `git init`, workspace = `repo/sub`, uncommitted edit in `repo/other/b.txt`, then `/rewind`) in `open-onyx/tests/`; verify it fails on add4345 (confirms R-2 with the binary).
- [ ] 1.2 Add `rewind_keeps_user_staged_changes` and `undo_keeps_user_staged_changes` (stage `notes.md`, agent writes, rewind/undo, assert `git diff --cached --name-only`); verify they fail on add4345.

## 2. Confined restore

- [ ] 2.1 Rewrite `restore_git_tree_checkpoint` to the temp-index, prefix-confined procedure of design.md and delete the `git reset --quiet HEAD`; verify tests 1.1 and 1.2 pass and the existing rewind/undo tests stay green (`cargo test -p onyx-workspace` and `cargo test -p open-onyx`).
- [ ] 2.2 Keep `restore_git_tree_checkpoint_for_targets` deleting only agent-created targets under the prefix; verify unit test `restore_removes_agent_created_file_under_prefix_only` (a user untracked file outside the prefix and one inside survive).
- [ ] 2.3 Add unit test `checkpoint_does_not_touch_real_index` (`.git/index` bytes and mtime unchanged after checkpoint + restore); verify it passes.

## 3. Docs

- [ ] 3.1 Add to the CHANGELOG `[Unreleased]` a Fixed entry for FIX-101 and, in manual chapter 04 (ES/EN), one sentence that rewind only touches the workspace directory and keeps staged changes; verify `mdbook build docs`.

## 4. Verify

- [ ] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

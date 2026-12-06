# Proposal: fix-checkpoint-restore-scope (FIX-101)

**Owner:** Lince. **Release:** 0.2.1 (blocks the tag; rewind is the release's selling point). **Source:** `SDD-fixes.md` FIX-101 (R-2 + R-11), D-8 of `SDD-workspace-panel.md` v3.

## Why

When the workspace is a subdirectory of a larger repository, the checkpoint tree only contains that subdirectory, and the restore (`git read-tree --reset -u <tree>`) makes the whole repository match it: tracked files **outside** the workspace are deleted (reproduced with plain git; R-2). Separately, every rewind or undo runs `git reset --quiet HEAD`, which **unstages** everything the user had in `git add` (R-11). File contents survive; the staging work does not.

## What Changes

- Restore only changes paths **under the workspace prefix**; nothing outside it changes (content or existence), including uncommitted changes outside.
- Checkpoint and restore never modify the user's real `.git/index`.
- Workspace at the repository root: behaviour unchanged (apart from not touching the index).
- Agent-created untracked files under the prefix are still removed when going back.

Out of scope: hardening git config (`harden-checkpoint-git`), the panel's own git (`add-workspace-status-endpoint`).

## Capabilities

### New Capabilities

### Modified Capabilities
- `checkpoint-restore`: restore scope and index handling.

## Impact

- Code: `onyx-workspace/src/state.rs` — `capture_git_tree_checkpoint_excluding` (`:236-317`), `restore_git_tree_checkpoint` (`:353-373`; the `git reset --quiet HEAD` at `:368-372`), `restore_git_tree_checkpoint_for_targets` (`:378-`); callers in `open-onyx/src/time_debug.rs` and `open-onyx/src/ops.rs:458` keep their signatures.
- Dependencies: none. Independent of `fix-sandbox-pids-limit` for implementation, but its black-box tests need `shell_exec`-free flows (only `fs_write`), so they run before FIX-100 too. Parallel with `harden-checkpoint-git` (different requirements; both edit `state.rs`, so merge one after the other and rebase).
- No new crates, no `unsafe`.

# Design: fix-checkpoint-restore-scope

## Context

See proposal.md. At add4345 the checkpoint runs `git add -A -- . :(exclude)…` from the workspace directory with `GIT_INDEX_FILE` pointing at a **non-existent** temp file (`state.rs:268-290`), so the tree holds only the workspace subtree. Restore runs `git read-tree --reset -u <tree>` from the workspace directory (`:354-357`), which applies to the whole repository, then `git reset --quiet HEAD` when HEAD exists (`:362-372`). Evidence [E]: reproduced in a local git experiment by the spec author (a file outside the workspace was deleted on restore); the evidence script is not part of the repository.

## Goals / Non-Goals

**Goals:** confine restore to the prefix; never touch the real index. **Non-Goals:** git config hardening (FIX-102); changing what a checkpoint excludes.

## Decisions

- **Restore through a temporary index (architect direction; any approach that passes the scenarios is acceptable):**
  1. Compute the prefix with `git rev-parse --show-prefix` (empty at the root).
  2. Create a temp index seeded from `HEAD` (`GIT_INDEX_FILE=<tmp> git read-tree HEAD`, or empty when there is no HEAD).
  3. Read the checkpoint tree into that index **under the prefix only** (`git read-tree --prefix=` cannot overwrite; use `git restore --source=<tree> --worktree -- ':(top)<prefix>'` or `git checkout-index` from a temp index built with `git read-tree <tree>` run from the prefix), so only `:(top)<prefix>` paths reach the disk.
  4. Delete files under the prefix that are absent from the checkpoint tree using the existing safe-deletion rule of `restore_git_tree_checkpoint_for_targets` (only targets the agent created; user untracked files stay).
  5. Remove the temp index. Never run `git reset` on the real index.
- **Checkpoint tree stays prefix-relative** (no format change), so existing `RecordedEffect.tree_sha` values and the panel's tick view (which diffs with `--relative`) keep working. Rejected alternative: seed the checkpoint index from HEAD so the tree holds the whole repo — not sufficient alone (outside uncommitted changes would still be lost without a pathspec) and changes the tree shape that `add-workspace-tick-view` relies on.

## Risks / Trade-offs

- [git version differences in `git restore`] → product already requires git ≥ 2.38 for worktrees; `restore` exists since 2.23.
- [Black-box confirmation pending] → the [E] reproduction used plain git; the first task makes it red with the real binary.

## 1. Core transactional engine (`onyx-workspace/src/tools.rs`)
- [x] 1.1 Add `FsBatchEditArgs` / `FsBatchEditEntry` types and the `fs_batch_edit` `ToolSchema` (files list, `edits` vs `content` entry variants) to the tool registry, `all_tool_names()`, `all_tool_names_with_subagents()`, and `approval_required_names()`.
- [x] 1.2 Implement the two-phase executor: Phase 1 dry-run (read current content, validate policy + hunks in memory, produce final bytes per file) and Phase 2 commit (`atomic_write` per file), with rollback of any already-committed files via captured pre-batch bytes on any Phase 2 I/O error.
- [x] 1.3 Build the structured failure report for dry-run failures (path + hunk index + reason), I/O failures (rolled-back confirmation + failing path/reason), and malformed entries (both/none of `edits`+`content`).
- [x] 1.4 ~~Serialize the whole batch under an explicit guard~~ — not needed: the bridge already executes tool calls synchronously and serially, so mid-transaction interleaving is impossible; noted in design.md as a correction.

## 2. Policy, read-before-edit & approval (`bridge.rs`, `policy.rs`)
- [x] 2.1 Register `fs_batch_edit` in all `policy.rs` tool lists so `resolve_for_write`/`resolve_existing` confinement, protected-path blocks, `.env*`/Control Plane/`.git/` blocks apply per `files[].path`; one blocked path aborts the whole batch pre-write.
- [x] 2.2 Extend the `require_read_before_edit` gate to check every `edits` entry path against per-agent read history, denying the batch and naming the unread path.
- [x] 2.3 Single-approval semantics: one approval decision covers the batch; the approval/TUI surface lists every affected path.
- [x] 2.4 Worktree auto-approval: `fs_edit(*)` confinement also grants `fs_batch_edit(*)` for subagent worktrees.

## 3. Checkpoints, undo & effect recording (`bridge.rs`)
- [x] 3.1 Extend the checkpoint-capture branch to include `fs_batch_edit`, capturing one shared `(head, tree)` per batch as a single `PendingCheckpoints` entry.
- [x] 3.2 Wire undo for the batch entry through `restore_git_tree_checkpoint_for_targets` with the full set of batch file targets.
- [x] 3.3 Record the batch as a single mutation effect (`RecordedEffect`), keeping `ONYXTR2`/snapshot replay semantics unchanged.

## 4. AST impact analysis (`impact.rs`)
- [x] 4.1 Extend `evaluate_mutation_impact` to handle `fs_batch_edit`: iterate `files[]`, evaluate each entry's epicenters against the post-dry-run content, and union the sets for impact escalation (best-effort, errors degrade to no escalation).

## 5. Verification
- [x] 5.1 Unit tests in `onyx-workspace/src/tests/`: cross-file atomicity (failing hunk ⇒ zero files touched), policy abort, read-before-edit denial with path named, rollback on simulated Phase 2 I/O error, and structured error report shape.
- [x] 5.2 Unit tests: checkpoint capture (one entry per batch) + full-batch undo restore; `fs_edit`/`fs_write` regression suite passes unchanged.
- [x] 5.3 Run `cargo test -p onyx-workspace`, `clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --check`, and `openspec validate --all --strict`.

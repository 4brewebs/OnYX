## Why

The agent currently edits multiple files by issuing one `fs_edit`/`fs_write` tool call per file. Each call is atomic **per file** (multi-hunk `edits` arrays all-or-nothing), but there is no **cross-file transaction**: if a coordinated multi-file refactor (e.g. renaming a symbol across 8 files) applies to 5 files and the 6th hunk does not match, the workspace is left in a half-migrated, non-compiling state that the model must then manually diagnose and roll back via `git`. This makes large refactors brittle, forces conservative step-by-step editing, and wastes ticks on recovery.

## What Changes

- Add a new workspace tool `fs_batch_edit` that accepts a list of file-level edit groups (`path` + `edits: [{old_text, new_text}]`, plus optional `fs_write`-style full-content entries) and applies them **transactionally**: all files all-or-nothing across the batch.
- On failure (any hunk missing/ambiguous, any path blocked by policy, any I/O error) the batch MUST leave **zero files modified** and return a structured per-file error report (file, hunk index, reason) so the model can correct and retry.
- Pre-apply the batch's `policy`/trust gates (protected paths, `.env*` blocking, read-before-edit requirement) **before any file is touched**; a single blocked path aborts the entire batch.
- When mutation checkpoints are enabled (`with_checkpoints`), capture a single shared Git tree checkpoint for the whole batch (one `head`+`tree` pair), so a failed or user-undone batch reverts atomically via the existing `restore_git_tree_checkpoint_for_targets` machinery.
- Preserve existing tools unchanged: `fs_edit`/`fs_write` keep their current per-file semantics; `fs_batch_edit` is additive and optional.
- Register `fs_batch_edit` in the policy vocabulary with the same confinement and approval semantics as `fs_edit` (e.g. `fs_batch_edit(*)` auto-approval inside subagent worktrees mirrors `fs_edit(*)`).
- Extend best-effort AST impact analysis (`onyx-workspace/src/impact.rs`) to consider all files in the batch when computing mutation impact, not just a single path.

## Impact

- Capability: `atomic-batch-edit` (new).
- Files: `onyx-workspace/src/tools.rs`, `onyx-workspace/src/bridge.rs`, `onyx-workspace/src/policy.rs`, `onyx-workspace/src/impact.rs`, `onyx-workspace/src/lib.rs`, `open-onyx/src/command.rs` (tool dispatch), and corresponding unit tests in `onyx-workspace/src/tests/`.
- No new crates, no `unsafe`, no network I/O, zero changes to `ONYXTR2` tick format (the tool is recorded as a normal mutation effect, same as `fs_edit`).

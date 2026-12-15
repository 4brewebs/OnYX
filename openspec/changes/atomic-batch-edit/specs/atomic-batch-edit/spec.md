# atomic-batch-edit

## Purpose

Atomic multi-file batch editing for the workspace tool layer.

## ADDED Requirements

### Requirement: fs_batch_edit tool surface
The system SHALL provide an `fs_batch_edit` workspace tool accepting `files: [{ path, edits?: [{ old_text, new_text }] | content }]` that atomically applies coordinated edits to multiple files in a single call.

#### Scenario: Tool is registered and approval-required
- **WHEN** the tool registry is built (`all_tool_names()` / `all_tool_names_with_subagents()`)
- **THEN** `fs_batch_edit` is present in both lists (all `scent` feature variants)
- **AND** it is listed in `approval_required_names()`
- **AND** an entry providing both `edits` and `content`, or neither, is rejected with a clear error

### Requirement: Cross-file atomicity
The system SHALL apply all `files[]` entries all-or-nothing: if any entry fails validation or any disk write errors, zero files on disk are left modified.

#### Scenario: One hunk fails across a 3-file batch
- **WHEN** a batch of 3 files is submitted and the 2nd file's hunk does not match
- **THEN** no file on disk is modified
- **AND** the returned error report is `[{ path, hunk_index?, reason }]` naming the 2nd path and hunk index

#### Scenario: Disk write fails mid-commit
- **WHEN** Phase 2 commit has written 2 of 4 files and the 3rd write errors
- **THEN** the 2 already-written files are restored to their pre-batch content
- **AND** the returned error report names the failed path and reason

### Requirement: Semantics reuse
The system SHALL reuse existing per-file semantics: `edits` hunks behave exactly like `fs_edit` (unique-substring match, sequential application) and `content` entries behave exactly like `fs_write` (atomic temp-file + rename via `write_atomic`).

#### Scenario: Edit semantics identical to fs_edit
- **WHEN** a batch entry uses `edits` with a non-unique `old_text`
- **THEN** the batch fails with the same uniqueness error `fs_edit` would produce
- **AND** `fs_edit` and `fs_write` tools keep their current names, schemas, and per-file semantics unchanged

### Requirement: Policy parity
The system SHALL apply the same policy gates to every `files[].path` as to `fs_edit`/`fs_write`, with a single approval decision covering the whole batch.

#### Scenario: One blocked path aborts the whole batch
- **WHEN** a batch contains a protected path (`.env*`, Control Plane, `.git/`, or policy-blocked path)
- **THEN** the batch is denied before any file is written
- **AND** the denial names the blocked path

#### Scenario: Read-before-edit gate applied per path
- **WHEN** `require_read_before_edit` is enabled and a batch edits 2 files but only 1 was previously `fs_read`
- **THEN** the batch is denied with a policy-violation message naming the unread path

#### Scenario: Single approval covers the batch
- **WHEN** the approval surface presents a pending `fs_batch_edit`
- **THEN** one approval decision covers all `files[]` entries
- **AND** the approval listing shows every affected path
- **AND** a worktree `fs_edit(*)` auto-approval confinement also grants `fs_batch_edit(*)`

### Requirement: Checkpoints and undo
The system SHALL capture one shared Git tree checkpoint per batch and restore all batch files atomically on undo.

#### Scenario: One checkpoint per batch with full-batch undo
- **WHEN** a successful 4-file batch runs with checkpoints enabled
- **THEN** exactly one `(head, tree)` checkpoint entry is stored for the batch
- **AND** undoing that entry restores all 4 files to their pre-batch content via `restore_git_tree_checkpoint_for_targets`
- **AND** the batch is recorded as a single mutation effect with no change to `ONYXTR2` tick or snapshot formats

### Requirement: Best-effort AST impact analysis
The system SHALL evaluate mutation impact for `fs_batch_edit` across all `files[]` entries, unioning epicenters, degrading to no escalation on analysis errors.

#### Scenario: Epicenters unioned across files
- **WHEN** impact analysis runs on a batch spanning files with renamed public symbols
- **THEN** the union of epicenters from all entries is considered for impact escalation
- **AND** an analysis error degrades to no escalation, never to a denial

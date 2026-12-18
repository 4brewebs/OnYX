## Design Notes

### Tool surface (`onyx-workspace/src/tools.rs`)
- New tool `fs_batch_edit` with schema:
  ```json
  {
    "files": [
      { "path": "crates/a/src/x.rs", "edits": [{ "old_text": "...", "new_text": "..." }] },
      { "path": "crates/b/src/y.rs", "content": "full file body (write semantics)" }
    ]
  }
  ```
  `edits` reuses the exact hunk semantics of `fs_edit` (unique-substring match, sequential application); `content` entries reuse `fs_write` semantics. At least one `files[]` entry is required.
- Reuse the existing `write_atomic(path, bytes)` helper (temp-file-in-same-dir + `rename`) for the on-disk write so each file swap stays hardlink/symlink-safe.

### Transactional execution (two-phase apply)
- **Phase 1 — dry-run / shadow apply.** For every `files[]` entry, in order: run policy checks, read the current file, resolve and validate every hunk against the in-memory buffer (uniqueness + sequential offsets), and produce the final `bytes` for that file **without touching disk**. Collect per-entry results.
- **Phase 2 — commit.** Only if Phase 1 succeeded for **all** entries, write every file via `write_atomic` in the same order.
- **Failure path.** If Phase 1 fails anywhere, or any Phase 2 write errors (I/O), restore the Phase-1 in-memory originals for any files already written in Phase 2 (using `write_atomic` with the captured pre-batch bytes), then return `Err` with a structured report: `[{ path, hunk_index?, reason }]`. Zero partial mutation.
- Concurrency: **no explicit guard needed** (verified during task 1.2): the bridge executes tool calls synchronously and serially, so a batch cannot interleave with another mutation mid-transaction.

### Policy, read-before-edit & trust (`bridge.rs`, `policy.rs`)
- `fs_batch_edit` is added to the policy vocabulary, to `approval_required_names()`, to `all_tool_names()` / `all_tool_names_with_subagents()` variants, and to `policy.rs` tool lists so `resolve_for_write`/`resolve_existing` confinement applies per `files[].path` (protected paths, `.env*` blocking, Control Plane/`.git/` blocks behave identically to `fs_edit`).
- The `require_read_before_edit` gate (`bridge.rs`) checks **each** `files[].path` with `edits` (not `content`) against the per-agent read history; one unread path denies the whole batch with the same policy-violation message naming that path.
- Subagent worktree auto-approval mirrors `fs_edit`: an `fs_edit(*)` confinement grants `fs_batch_edit(*)` within the same worktree.
- Approval prompt: a single approval covers the whole batch; the TUI/`--approval` surface lists every affected `files[].path` (one `approve` decision, not one per file).

### Checkpoints & undo (`bridge.rs` mutation path)
- Extend the checkpoint-capture branch (`capture_git_tree_checkpoint` around the `fs_write | fs_edit | fs_delete` match) to include `fs_batch_edit`, storing **one** shared `(head, tree)` pair keyed by the batch (one `PendingCheckpoints` entry, not one per file).
- `/undo` on the batch entry calls `restore_git_tree_checkpoint_for_targets` with the **full** set of batch file targets, so the TimeFreeze/undo path reverts all files of the batch atomically.
- The tool is recorded as a single mutation effect (one `RecordedEffect`), keeping `ONYXTR2`/tick replay semantics identical to a normal `fs_edit`.

### AST impact analysis (`impact.rs`)
- `evaluate_mutation_impact` currently branches on a single `path` argument; extend it so that for `fs_batch_edit` it iterates `files[]`, evaluates each entry's epicenters against the (post-dry-run) in-memory content, and unions the epicenter sets for impact-escalation decisions. Best-effort only, same as today: analysis errors degrade to "no escalation", never to a denial.

### Compatibility
- `fs_edit` and `fs_write` are untouched: same names, schemas, semantics, and per-file atomicity. `fs_batch_edit` is purely additive; models that do not emit it keep working unchanged.

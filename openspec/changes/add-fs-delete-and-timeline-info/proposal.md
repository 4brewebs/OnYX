# Proposal: add-fs-delete-and-timeline-info

**Release:** 0.2.1. **Source:** Live self-hosting dogfooding session inside `openonyx`.

## Why

Operating an agent inside `openonyx` exposed two small tooling symmetry gaps:

1. **No `fs_delete` tool:** Workspace file tools cover read, list, write, and edit (`fs_read`, `fs_list`, `fs_write`, `fs_edit`), but deleting a file forces the agent back to `shell_exec` (`rm` / `Remove-Item`), bypassing structured diff previews, pre-mutation Git checkpoints, and file-scoped permission rules.
2. **No read-only `timeline_info` tool:** Because `WorkspacePolicy::is_ignored` rightly blocks `.onyx/vault/` from filesystem tools, an agent asked about active timeline state or fork count can only guess from chat history instead of reading structured lineage metadata.

## What Changes

- **`fs_delete` (`onyx-workspace` + `open-onyx`)**: add a single-file workspace deletion tool gated by `WorkspacePolicy` (control-plane, `.git/**`, directory, symlink, and workspace-escape protection), approval rules (`is_mutating_tool`, `approval_required_names`), unified delete diff previews (`preview_tool_diff`), pre-mutation Git checkpoints (`/undo` and `/rewind` restorable), `WorkspaceLedgerSystem` effect tracking, `WorkspaceWatch` refresh triggers, and past-tick view resolution.
- **`timeline_info` (`onyx-workspace` schema + `open-onyx` driver)**: add a read-only host tool returning structured JSON metadata for the active timeline (`present_tick`, `cursor_tick`, `frozen`, RAM ring range, active branch, lineage forks, milestones, recorded/checkpointed effect counts, and optional vault session labels) without exposing raw snapshot blobs, file contents, or host absolute paths, while keeping `.onyx/vault/` isolated from all filesystem tools.
- **System prompt update (`open-onyx/src/gemini.rs`)**: document `fs_delete` and `timeline_info` concisely in `BASE_INSTRUCTION`.

## Capabilities

### New Capabilities
- `fs-delete`: safe, checkpointed, approval-gated single-file deletion inside the workspace.
- `timeline-info`: read-only session timeline and vault lineage metadata inspection without breaking vault isolation.

### Modified Capabilities
None.

## Impact

- Code: `onyx-workspace/src/{policy.rs, tools.rs, bridge.rs, state.rs, lib.rs}`, `open-onyx/src/{time_debug.rs, subagent.rs, main.rs, workspace_view.rs, gemini.rs}`.
- Zero new crates, zero `unsafe`, zero breaking wire/protocol changes, deterministic offline `replay` unaffected.

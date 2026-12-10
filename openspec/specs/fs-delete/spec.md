# fs-delete Specification

## Purpose

Define the safe, workspace-confined `fs_delete` tool for removing a single regular file with Control Plane, `.git/`, directory, and symlink protection, approval/mode gating, unified deletion diff previews, and pre-mutation Git checkpoints for `/undo` and `/rewind`.

## Requirements

### Requirement: Single-file workspace deletion confined by WorkspacePolicy

`fs_delete` SHALL remove an existing regular file inside the workspace root and invalidate cached read state for that path. It SHALL reject workspace escapes, directories, symlinks, non-regular files, Control Plane paths (`.onyx/config.*`, `.onyx/vault/**`, `.git/config`, `.git/hooks/**`, `.env*`), and any path inside `.git/`.

#### Scenario: Deleting a regular workspace file succeeds

- **GIVEN** an existing regular file `notes/tmp.md` inside the workspace
- **WHEN** `fs_delete` is executed with `{"path":"notes/tmp.md"}`
- **THEN** `notes/tmp.md` is removed from disk and the observation reports the deleted path and byte size

#### Scenario: Deleting directories, symlinks, .git internals, or Control Plane paths is blocked

- **GIVEN** a directory `src`, a symlink `link.txt`, `.git/HEAD`, `.env`, and `.onyx/config.toml`
- **WHEN** `fs_delete` is called on each path
- **THEN** every call fails with an actionable error and leaves the target untouched on disk

### Requirement: Approval, mode gating, diff preview, and checkpointed undo for fs_delete

`fs_delete` SHALL be classified as a mutating tool requiring approval by default, blocked in read-only modes (`Plan`, `Explore`), and matchable by path permission rules (`fs_delete(<glob>)`). Before execution, the bridge SHALL capture a pre-mutation Git checkpoint and record an `AutoReversible` workspace effect so `/undo` and `/rewind` restore deleted tracked files. `preview_tool_diff` SHALL render a unified deletion diff for text files.

#### Scenario: Plan mode blocks fs_delete

- **GIVEN** a workspace in `Plan` mode
- **WHEN** `evaluate_permission_in_mode` evaluates `fs_delete`
- **THEN** the decision is `Deny`

#### Scenario: Deleted tracked file is recorded with a pre-mutation checkpoint

- **GIVEN** a Git repository with committed file `keep.txt`
- **WHEN** `fs_delete` executes through `WorkspaceToolBridge`
- **THEN** the observation includes a `[checkpoint:<head>:<tree>]` tag and `WorkspaceLedgerSystem` records an `AutoReversible` effect with `tree_sha`

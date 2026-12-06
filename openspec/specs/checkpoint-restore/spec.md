# checkpoint-restore Specification

## Purpose

Describes the git tree checkpoints taken before root `fs_write`/`fs_edit` effects and the restore used by `/rewind`, `/undo` and the time debugger. Baseline written from `onyx-workspace/src/state.rs` at add4345 (v0.2.0).

## Requirements

### Requirement: Checkpoint before a root file write

The system SHALL record, before a root `fs_write`/`fs_edit` in a git workspace, a `(head_sha, tree_sha)` pair where the tree is built by `git add -A -- .` from the workspace directory into a temporary index, excluding OnYX pack, tick and trace files.

#### Scenario: Checkpoint in a git workspace

- **GIVEN** a workspace that is a git work tree
- **WHEN** the agent runs `fs_write` on `a.txt`
- **THEN** the recorded effect carries a `tree_sha` and the real `.git/index` is not used to build it

#### Scenario: No checkpoint outside git

- **GIVEN** a workspace that is not inside a git work tree
- **WHEN** the agent runs `fs_write`
- **THEN** no `tree_sha` is recorded

### Requirement: Restore resets work tree and index

The system SHALL restore a checkpoint with `git read-tree --reset -u <tree_sha>` run from the workspace directory and then, when `HEAD` exists, `git reset --quiet HEAD`.

#### Scenario: Restore resets the index to HEAD

- **GIVEN** a user with a staged change and a recorded checkpoint
- **WHEN** the user runs `/rewind` to before the checkpointed write
- **THEN** the work tree matches the checkpoint tree and the index equals `HEAD` (the staged change is unstaged)

#### Scenario: Workspace in a repository subdirectory

- **GIVEN** a repository with tracked `sub/a.txt` and `other/b.txt`, and the workspace is `sub/`
- **WHEN** a checkpoint taken from `sub/` is restored
- **THEN** `other/b.txt` is removed from disk, because the checkpoint tree only contains `sub/` (reproduced with plain git commands equivalent to the code; not yet with the binary)

### Requirement: Restore deletes files created after the checkpoint

The system SHALL delete target files created after the checkpoint that are absent from the checkpoint tree, without touching other untracked files.

#### Scenario: New file written by the agent is removed

- **GIVEN** the agent created `new.txt` with `fs_write` after the checkpoint
- **WHEN** the user rewinds to before that write
- **THEN** `new.txt` no longer exists and other untracked user files remain

### Requirement: Git configuration is inherited

The system SHALL run checkpoint and restore git commands with the inherited environment and the repository, global and system git configuration.

#### Scenario: Repository fsmonitor runs during a checkpoint

- **GIVEN** a repository whose `.git/config` sets `core.fsmonitor` to a script
- **WHEN** a checkpoint is taken
- **THEN** the script is executed

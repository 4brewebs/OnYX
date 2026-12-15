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

### Requirement: Restore deletes files created after the checkpoint

The system SHALL delete target files created after the checkpoint that are absent from the checkpoint tree, without touching other untracked files.

#### Scenario: New file written by the agent is removed

- **GIVEN** the agent created `new.txt` with `fs_write` after the checkpoint
- **WHEN** the user rewinds to before that write
- **THEN** `new.txt` no longer exists and other untracked user files remain

### Requirement: Restore is confined to the workspace prefix

The system SHALL restore a checkpoint by changing only paths under the workspace's prefix inside the repository, leaving every path outside it unchanged in content and existence.

#### Scenario: Subdirectory workspace keeps outside files

- **GIVEN** a repository with tracked `sub/a.txt` and `other/b.txt`, an uncommitted edit in `other/b.txt`, and the workspace `sub/`
- **WHEN** the agent runs `fs_write` on `sub/a.txt` and the user runs `/rewind` to before it
- **THEN** `sub/a.txt` has its previous content and `other/b.txt` exists with the uncommitted edit intact

#### Scenario: Root workspace behaves as before

- **GIVEN** the workspace is the repository root
- **WHEN** the user rewinds to before an `fs_write`
- **THEN** the work tree under the root matches the checkpoint tree

### Requirement: Restore preserves the user's index

The system SHALL leave the repository's real index unchanged by a checkpoint, a rewind and an undo.

#### Scenario: Staged change survives a rewind

- **GIVEN** the user staged `notes.md` with `git add` and the agent then ran `fs_write` on `a.txt`
- **WHEN** the user runs `/rewind` to before the write, and later `/undo`
- **THEN** `git diff --cached --name-only` still lists `notes.md` after each command

### Requirement: Checkpoint and restore ignore repository-controlled programs

The system SHALL run every git process of checkpoint and restore without executing programs configured by the repository, the user's global or the system git configuration (fsmonitor, repository hooks under `.git/hooks/**` or `core.hooksPath`, `filter.<x>.clean`/`smudge`/`process` drivers, external diff, textconv, pagers, credential prompts).

#### Scenario: fsmonitor canary during checkpoint and restore

- **GIVEN** a repository whose `.git/config` sets `core.fsmonitor` to a script that creates a canary file
- **WHEN** the agent runs `fs_write` (checkpoint) and the user rewinds (restore)
- **THEN** the canary file does not exist

#### Scenario: repository hook canary

- **GIVEN** a repository with an executable `.git/hooks/post-index-change` hook (or `core.hooksPath` pointing to a script) that creates a canary file
- **WHEN** a checkpoint and a restore run
- **THEN** the canary file does not exist

#### Scenario: filter driver canary

- **GIVEN** a repository whose config (`.git/config` or an included file) defines `filter.<x>.clean`, `smudge` or `process` as a script that creates a canary file, `filter.<x>.required=true`, and `.gitattributes` or `info/attributes` assigns `filter=<x>` to tracked paths
- **WHEN** a checkpoint and a restore run
- **THEN** the canary file does not exist, the checkpoint records a `tree_sha`, and the restored files match the checkpoint byte for byte

### Requirement: Bounded git processes

The system SHALL stop a checkpoint or restore git process that runs longer than its time limit and report the operation as failed instead of hanging the session.

#### Scenario: Hanging git

- **GIVEN** a `git` on `PATH` that sleeps forever
- **WHEN** a checkpoint is attempted
- **THEN** the attempt fails within the time limit and no `tree_sha` is recorded

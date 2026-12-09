## REMOVED Requirements

### Requirement: Git configuration is inherited
**Reason**: Inheriting repository config let a hostile `.git/config` (`core.fsmonitor`, `diff.external`) execute code during OnYX's own checkpoint and restore (R-3).
**Migration**: Replaced by "Checkpoint and restore ignore repository-controlled programs". No user action; repositories that relied on fsmonitor for speed lose it only inside OnYX checkpoints.

## ADDED Requirements

### Requirement: Checkpoint and restore ignore repository-controlled programs

The system SHALL run every git process of checkpoint and restore without executing programs configured by the repository, the user's global or the system git configuration (fsmonitor hooks, `filter.<x>.clean`/`smudge`/`process` drivers, external diff, textconv, pagers, credential prompts).

#### Scenario: fsmonitor canary during checkpoint and restore

- **GIVEN** a repository whose `.git/config` sets `core.fsmonitor` to a script that creates a canary file
- **WHEN** the agent runs `fs_write` (checkpoint) and the user rewinds (restore)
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

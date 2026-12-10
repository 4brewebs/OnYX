# cli-doctor Specification

## Purpose

Describes the `openonyx doctor` health report for a workspace. Baseline written from `open-onyx/src/ops.rs` at add4345 (v0.2.0), limited to the git checks that release 0.2.1 touches.

## Requirements

### Requirement: Git version check

The system SHALL report the git version when it is at least 2.38.0, and a failed check that disables async subagent worktree merges otherwise or when git cannot be run.

#### Scenario: git missing

- **GIVEN** no `git` executable on `PATH`
- **WHEN** the user runs `openonyx doctor`
- **THEN** the report contains a line starting with `git >= 2.38.0 check failed`

### Requirement: Workspace git worktree check

The system SHALL warn `workspace <path> is not a git worktree` when the workspace is not inside a git work tree.

#### Scenario: Plain directory

- **GIVEN** a workspace directory without git
- **WHEN** the user runs `openonyx doctor`
- **THEN** the warnings include that the workspace is not a git worktree

### Requirement: Process-limit mechanism report

The system SHALL print in `openonyx doctor` the active `max_pids` mechanism (`cgroup`, `userns`, `uid+margin` or `none`), the effective value, and whether it limits the job or the whole user.

#### Scenario: Linux with bwrap and no writable cgroup

- **GIVEN** Linux, bwrap available and a non-writable cgroup
- **WHEN** the user runs `openonyx doctor`
- **THEN** a check line names the `userns` mechanism, the value and "per job"

#### Scenario: Off mode

- **GIVEN** the effective sandbox mode is `off`
- **WHEN** the user runs `openonyx doctor`
- **THEN** a warning names the `uid+margin` mechanism and says the limit is per user, not per job

### Requirement: Workspace panel git notice

The system SHALL print in `openonyx doctor` the warning `Workspace panel needs git` when the `git` executable cannot be run.

#### Scenario: git missing

- **GIVEN** no `git` executable on `PATH`
- **WHEN** the user runs `openonyx doctor`
- **THEN** the warnings include `Workspace panel needs git`

#### Scenario: git present

- **GIVEN** a working `git`
- **WHEN** the user runs `openonyx doctor`
- **THEN** the output does not contain `Workspace panel needs git`

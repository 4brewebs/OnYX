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

## ADDED Requirements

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

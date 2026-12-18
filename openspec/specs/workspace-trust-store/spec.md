# workspace-trust-store Specification

## Purpose

Defines how `trusted_workspaces.toml` records workspace roots safely across hostile path characters and fails closed when corrupt.

## Requirements

### Requirement: Workspace roots survive hostile characters

The system SHALL record each trusted workspace root in `trusted_workspaces.toml` so that reading the file returns exactly the roots that were written, whatever characters the path contains, including `"`, `\`, `#`, a tab, a line feed and a carriage return. A single workspace path SHALL NOT make the file unreadable or add, change or remove the record of another workspace.

#### Scenario: Path with a line feed does not corrupt the store

- **GIVEN** a store that already trusts workspace `good`, and a workspace directory named `odd\nroot = "x"` (a line feed inside the name)
- **WHEN** the user trusts the `odd` workspace
- **THEN** the store stays readable, `good` is still `Trusted`, and trusting a third workspace `other` still succeeds

#### Scenario: Path with a line feed round-trips

- **GIVEN** a workspace directory whose name contains `\n`
- **WHEN** it is trusted and the trusted workspaces are listed
- **THEN** the listed root equals the normalized key of that workspace, with the line feed intact, and the workspace evaluates as `Trusted`

#### Scenario: Path with a carriage return round-trips

- **GIVEN** a workspace directory whose name contains `\r`
- **WHEN** it is trusted and the trusted workspaces are listed
- **THEN** the listed root equals the normalized key of that workspace, with the carriage return intact

#### Scenario: Quote, backslash, hash and tab keep working

- **GIVEN** a workspace directory whose name contains `"`, `#` and a tab
- **WHEN** it is trusted
- **THEN** it evaluates as `Trusted` and its listed root equals its normalized key

#### Scenario: Forged record through the path name

- **GIVEN** a workspace directory named `a\n[[workspace]]\nroot = "x"` (a name cannot contain `/`, so the forged value has none)
- **WHEN** it is trusted
- **THEN** the store lists exactly one record for it and no record whose root is `x`

### Requirement: A corrupt store fails closed

The system SHALL treat an unreadable `trusted_workspaces.toml` as granting no trust and SHALL NOT overwrite it when trusting a workspace.

#### Scenario: Hand-corrupted store

- **GIVEN** a `trusted_workspaces.toml` containing a `[[workspace]]` block with a line that is not `key = value`
- **WHEN** a workspace is evaluated and then trusted
- **THEN** the evaluation reports the config as not trusted, the trust call returns an error, and the file content is unchanged

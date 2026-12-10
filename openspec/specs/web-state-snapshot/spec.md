# web-state-snapshot Specification

## Purpose

Describes the `onyx.web.state.v1` session snapshot served by `GET /api/v1/state` and pushed as `event: state` on the chat stream. Baseline written from `open-onyx/src/web.rs` (`WebStateSnapshot`, `publish_snapshot`) at add4345 (v0.2.0).

## Requirements

### Requirement: State snapshot schema

The system SHALL serve the session snapshot with `"schema": "onyx.web.state.v1"` on `GET /api/v1/state` and in `event: state`.

#### Scenario: State endpoint

- **WHEN** an authenticated client requests `GET /api/v1/state`
- **THEN** the JSON body has `"schema": "onyx.web.state.v1"`

### Requirement: Publish only on change

The system SHALL bump the snapshot version and wake chat subscribers only when the snapshot content, ignoring its version, differs from the previous one.

#### Scenario: Unchanged snapshot

- **WHEN** the session publishes a snapshot identical to the previous one
- **THEN** no new `event: state` frame is sent

### Requirement: Root agent flag

The system SHALL mark an agent snapshot with `is_root: true` exactly when the agent has no `agent.parent` link.

#### Scenario: Subagent

- **WHEN** a subagent with a parent link is listed
- **THEN** its `is_root` is `false`

### Requirement: last_run field

The system SHALL include in the state snapshot a field `last_run` that is `null` or an object with `run_id`, `source` (`verify` or `shell`), `is_test`, `state` (`pass`, `fail`, `blocked` or `running`), `command`, `exit_code`, `tick` and `excerpt`, keeping the schema name `onyx.web.state.v1`.

#### Scenario: No runs yet

- **WHEN** a session has no `shell_exec` and no verify marker
- **THEN** `last_run` is `null`

### Requirement: Declared test commands

The system SHALL report as a test run (`source: "shell"`, `is_test: true`) a root `shell_exec` whose command, trimmed, equals a `[[verify.rules]]` command of a trusted workspace config, with `state` `pass` for exit code 0, `fail` for another code, `blocked` for a tool error or denial, and `running` until a result exists.

#### Scenario: Failing declared test

- **GIVEN** a trusted config with `[[verify.rules]] command = "python -m unittest"`
- **WHEN** the agent runs `shell_exec "python -m unittest"` and it exits with 1
- **THEN** `last_run` has `source` `shell`, `is_test` true, `state` `fail` and `exit_code` 1

#### Scenario: Untrusted config is ignored

- **GIVEN** the same rule in an untrusted workspace config
- **WHEN** the agent runs that command
- **THEN** the run is not reported as a test

#### Scenario: Running then failed keeps the id

- **WHEN** a declared test command starts and later fails
- **THEN** `state` goes from `running` to `fail` with the same `run_id`

### Requirement: Verify markers

The system SHALL report a `[verify: PASS]`, `[verify: FAIL]` or `[verify: BLOCKED]` block in a root `fs_write`/`fs_edit` observation as `source: "verify"`, `is_test: true`, with `state` from the marker and `exit_code` parsed from `(exit N)` when present.

#### Scenario: Verify failure

- **WHEN** an `fs_write` observation contains `[verify: FAIL] cargo test (exit 101)`
- **THEN** `last_run.state` is `fail`, `command` is `cargo test` and `exit_code` is 101

### Requirement: Generic last command

The system SHALL report the last root `shell_exec` with `is_test: false` only when no trusted verify rule is declared, and SHALL ignore non-test commands when a rule is declared.

#### Scenario: No declared tests

- **GIVEN** no trusted verify rules
- **WHEN** the agent runs `shell_exec "ls"`
- **THEN** `last_run.is_test` is false

#### Scenario: Declared tests hide other commands

- **GIVEN** a trusted rule `python -m unittest` that ran earlier
- **WHEN** the agent then runs `shell_exec "ls"`
- **THEN** `last_run` still describes the unittest run

### Requirement: Root agent only, latest wins, stable id

The system SHALL consider only the root agent's memory, choose the latest candidate by memory sequence, and set `run_id` to the sequence number of the `call` memory that started the run (the preceding `call` for verify markers, or the observation's own sequence if none).

#### Scenario: Subagent runs are ignored

- **WHEN** only a subagent runs a declared test command
- **THEN** `last_run` is `null`

### Requirement: Bounded, clean, redacted excerpt

The system SHALL fill `excerpt` with at most 12 lines of at most 200 characters from the run's observation, after removing ANSI escape sequences and control characters other than tab, scrubbing secrets and showing each as `██ redacted`.

#### Scenario: Noisy failing output

- **GIVEN** a failing test whose output has 50 coloured lines and a line containing `sk-abcdefghijklmnopqrstuvwxyz`
- **WHEN** the snapshot is published
- **THEN** `excerpt` has at most 12 lines, no ESC character, no raw key, no `[REDACTED]`, and the secret appears as `██ redacted`

### Requirement: last_run follows the timeline

The system SHALL compute `last_run` from the graph being shown, so it is `null` after a rewind to before the run, kept after a rewind to after it, and follows the cursor while the time debugger is frozen.

#### Scenario: Rewind before the run

- **GIVEN** a failed declared test at tick 14
- **WHEN** the user rewinds to tick 10
- **THEN** `last_run` is `null`

#### Scenario: Frozen scrub

- **GIVEN** runs at ticks 14 and 20
- **WHEN** the user freezes and moves the cursor to tick 16
- **THEN** `last_run.tick` is 14

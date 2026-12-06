# sandbox-process-limits Specification

## Purpose

Describes how `[sandbox]` process limits (`max_pids`, `max_memory_mb`) are applied to child processes spawned by tools (`shell_exec`, `[verify]` commands, Sprout services). Baseline written from the code at add4345 (v0.2.0).

## Requirements

### Requirement: Default process limits

The system SHALL default `max_pids` to 128 and `max_memory_mb` to 4096 when `config.toml` does not set them.

#### Scenario: Defaults without configuration

- **GIVEN** a workspace with no `[sandbox]` limits in any `config.toml`
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is 128 and `max_memory_mb` is 4096

### Requirement: max_pids applied as the user's RLIMIT_NPROC on Unix

On Linux and macOS, in modes `off` and `workspace-write` (with or without bwrap/sandbox-exec), the system SHALL set the child's soft `RLIMIT_NPROC` to `min(max_pids, hard limit)` before exec, inherited by the bwrap runner and the shell inside it.

#### Scenario: Limit counts every task of the real user

- **GIVEN** the default `max_pids = 128` on Linux and a user who already owns more than 128 tasks
- **WHEN** `shell_exec` runs `true`
- **THEN** the spawn fails with `sh: Cannot fork` (mode `off`) or `bwrap: Creating new namespace failed` (bwrap runner)

### Requirement: Container and Windows limits

The system SHALL pass `max_pids` as `--pids-limit` in `strict-container` mode and as the job object's active process limit on Windows.

#### Scenario: strict-container uses the container limit

- **WHEN** a tool runs in `strict-container` mode with `max_pids = 128`
- **THEN** the container command carries `--pids-limit=128`

### Requirement: max_memory_mb applied as RLIMIT_AS on Unix

On Linux and macOS the system SHALL set the child's soft `RLIMIT_AS` to `max_memory_mb` MiB (capped at the hard limit), per process.

#### Scenario: Address-space limit per process

- **WHEN** a child process is spawned with `max_memory_mb = 4096`
- **THEN** its `/proc/self/limits` shows `Max address space` of 4294967296 bytes

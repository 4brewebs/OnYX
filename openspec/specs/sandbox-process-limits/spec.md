# sandbox-process-limits Specification

## Purpose

Describes how `[sandbox]` process limits (`max_pids`, `max_memory_mb`) are applied to child processes spawned by tools (`shell_exec`, `[verify]` commands, Sprout services). Baseline written from the code at add4345 (v0.2.0).

## Requirements

### Requirement: Default process limits

The system SHALL default `max_pids` to `max(1024, 32 × nproc)` tasks, where `nproc` is the parallelism available to the process, or to 1024 when it cannot be read, and `max_memory_mb` to 4096, when `config.toml` does not set them.

#### Scenario: Defaults without configuration

- **GIVEN** a workspace with no `[sandbox]` limits in any `config.toml`
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is `max(1024, 32 × nproc)` (1024 if `nproc` is unreadable) and `max_memory_mb` is 4096

#### Scenario: Defaults on an 8-way machine

- **GIVEN** no `[sandbox]` limits in any `config.toml` and an available parallelism of 8
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is 1024 and `max_memory_mb` is 4096

#### Scenario: Defaults on a 64-way machine

- **GIVEN** no `[sandbox]` limits and an available parallelism of 64
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is 2048

#### Scenario: Parallelism unavailable

- **GIVEN** no `[sandbox]` limits and the available parallelism cannot be determined
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is 1024

#### Scenario: Explicit value wins

- **GIVEN** `max_pids = 300` in `config.toml`
- **WHEN** the sandbox configuration is loaded
- **THEN** `max_pids` is 300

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

### Requirement: max_pids limits the job's tasks

On Linux in `workspace-write` mode, the system SHALL enforce `max_pids` on the tasks (processes and threads) of the spawned job only, through a per-job cgroup v2 `pids.max` when the cgroup is writable, otherwise through `RLIMIT_NPROC` set inside the job's new user namespace.

#### Scenario: Busy user, default config

- **GIVEN** the default `[sandbox]` config, bwrap available, and a user who already owns at least 1000 tasks
- **WHEN** `shell_exec` runs `true`
- **THEN** the tool returns `exit_code: 0`

#### Scenario: Limit is visible and real inside the job

- **GIVEN** `max_pids = 200` and the user-namespace mechanism
- **WHEN** the job reads `/proc/self/limits` and then tries to create 250 threads
- **THEN** `Max processes` shows 200 and thread creation fails with `EAGAIN` before the 250th

#### Scenario: Limit is never inherited from outside the namespace

- **GIVEN** the bwrap runner and the user-namespace mechanism
- **WHEN** a job is spawned
- **THEN** the bwrap process itself runs without a lowered `RLIMIT_NPROC` and does not fail with `Creating new namespace failed`

### Requirement: Shared-counter fallback

In `off` mode, on Linux without bwrap and on macOS, the system SHALL set `RLIMIT_NPROC` to `min(hard limit, current tasks of the uid + max(2048, 64 × nproc))`, using 2048 as margin when `nproc` cannot be read, computed at each spawn.

#### Scenario: Busy user in off mode

- **GIVEN** `--sandbox off`, default config and a user who already owns at least 1000 tasks
- **WHEN** `shell_exec` runs `true`
- **THEN** the tool returns `exit_code: 0`

#### Scenario: Fork bomb is still stopped

- **GIVEN** `--sandbox off` and the fallback limit
- **WHEN** a job tries to create tasks without bound
- **THEN** task creation fails with `EAGAIN` once the uid reaches the computed limit

### Requirement: Verify and Sprout use the same limits

The system SHALL apply the same `max_pids` mechanism to `[verify]` commands and Sprout services as to `shell_exec`.

#### Scenario: Verify command on a busy host

- **GIVEN** a trusted `[[verify.rules]]` command, default config and a user with at least 1000 tasks
- **WHEN** a root `fs_write` triggers verification
- **THEN** the verify block reports PASS or FAIL from the command, never `Cannot fork`

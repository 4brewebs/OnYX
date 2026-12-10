## ADDED Requirements

### Requirement: Refresh after writing tool calls

The system SHALL recompute the live workspace view as soon as possible after a root tool that may write (`fs_write`, `fs_edit`, `shell_exec`, `service_start`, `service_stop`, `service_exec`, `subagent_merge`, or any `mcp__*` tool) has executed, whatever its result.

#### Scenario: fs_write updates the status without fresh

- **GIVEN** a chat SSE client is connected and the status shows no changes
- **WHEN** the agent runs `fs_write` on `notes.txt` and a client requests the status without `fresh` 2 seconds later
- **THEN** `rev` increased and `notes.txt` is listed

#### Scenario: shell_exec that writes a file

- **WHEN** the agent runs `shell_exec` with `touch made.txt`
- **THEN** within 2 seconds the status lists `made.txt` without `fresh`

### Requirement: No refresh for read-only or denied calls

The system SHALL NOT recompute the view because of a read-only tool, a denied call, a policy error, or a tool run in an isolated subagent worktree.

#### Scenario: fs_read and streamed answer

- **GIVEN** a stable status revision
- **WHEN** the agent runs `fs_read` and streams an answer within the same tick
- **THEN** the number of recomputations caused by tools stays the same and `rev` is unchanged

### Requirement: Refresh on session ticks

The system SHALL recompute the view when the session tick advances, at most once per second, merging triggers that arrive inside the one-second window into one run at its end.

#### Scenario: Edit made outside the agent

- **GIVEN** a file edited by the user outside the agent while a chat client is connected
- **WHEN** the user sends a prompt and the session advances a tick
- **THEN** the status lists the edited file without `fresh`

#### Scenario: Burst of ticks

- **WHEN** 10 ticks happen within one second
- **THEN** at most 2 recomputations run for them

### Requirement: Refresh after rewind

The system SHALL recompute the view immediately after the workspace is restored by a rewind or undo.

#### Scenario: Rewind before a write

- **GIVEN** the status lists `notes.txt` written by the agent
- **WHEN** the user rewinds to before that write
- **THEN** within 2 seconds the status no longer lists `notes.txt`, without `fresh`

### Requirement: Serialized recomputation

The system SHALL never run two recomputations at once; a trigger that arrives during a run SHALL cause exactly one more run after it.

#### Scenario: Trigger during a run

- **WHEN** three triggers arrive while a recomputation is running
- **THEN** exactly one more recomputation runs afterwards

### Requirement: No work without viewers

When no chat SSE client is connected, the system SHALL only mark the view as dirty on triggers and SHALL recompute on the next chat SSE connection or the next status request.

#### Scenario: Idle server

- **GIVEN** no chat SSE client and no status request
- **WHEN** the agent runs five `fs_write` calls
- **THEN** no recomputation runs until a client connects or requests the status, and that first request reflects all five writes

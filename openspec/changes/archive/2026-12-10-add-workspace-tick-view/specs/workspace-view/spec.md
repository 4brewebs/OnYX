## ADDED Requirements

### Requirement: Past-tick status from checkpoints

The system SHALL answer `GET /api/v1/workspace/status?tick=N` by comparing the tree of the first recorded effect with tick greater than N that has a checkpoint tree (ordered by tick, then id) against that effect's recorded `HEAD` (or the empty tree when none), with `view` = `{"kind":"tick","tick":N,"resolved_tick":<effect tick>,"approx":<bool>,"source":"checkpoint"}`.

#### Scenario: State before the first later edit

- **GIVEN** at tick 5 `a.txt` was modified and at tick 9 the agent ran `fs_write` on `a.txt` again (checkpoint recorded)
- **WHEN** a client requests `status?tick=6`
- **THEN** `view.kind` is `tick`, `view.resolved_tick` is 9, and `files` lists `a.txt` as it was before the tick-9 write

#### Scenario: Uses the checkpoint's HEAD

- **GIVEN** the agent committed after the checkpointed write
- **WHEN** a client requests the past-tick status
- **THEN** the diff base is the `HEAD` recorded with the checkpoint, not the current `HEAD`

#### Scenario: Subdirectory workspace

- **GIVEN** the workspace is a subdirectory of a larger repository
- **WHEN** a client requests a past-tick status
- **THEN** files outside the workspace are not reported as deleted

### Requirement: Approximation flag

The system SHALL set `view.approx` to true when any recorded effect whose tool is neither `fs_write` nor `fs_edit` has a tick in `(N, resolved_tick]`, and false otherwise.

#### Scenario: Shell effect in between

- **GIVEN** a `shell_exec` effect at tick 7 and a checkpointed `fs_write` at tick 9
- **WHEN** a client requests `status?tick=6`
- **THEN** `view.approx` is true

### Requirement: No guessing without a checkpoint

The system SHALL return `available: false` with `reason: "no_checkpoint"` when no later checkpoint exists and N is before the present tick, SHALL serve the live view when N is at or after the present tick, and SHALL return `reason: "tick_unavailable"` when the server has no time debugger.

#### Scenario: No later checkpoint in the past

- **GIVEN** no checkpointed effect after tick 3 and a present tick of 10
- **WHEN** a client requests `status?tick=3`
- **THEN** `available` is false and `reason` is `no_checkpoint`

#### Scenario: Present tick

- **WHEN** a client requests `status?tick=<present tick>` and no later checkpoint exists
- **THEN** the response is the live view (`view.kind` is `live`)

### Requirement: Tick parameter validation

The system SHALL answer 400 `{"error":"bad_tick"}` when `tick` is not an unsigned integer, and SHALL use only server-recorded checkpoint ids, never a sha or tree supplied by the client.

#### Scenario: Non-numeric tick

- **WHEN** a client requests `status?tick=abc`
- **THEN** the server answers 400 `bad_tick`

#### Scenario: Client-supplied sha

- **WHEN** a client requests `status?tick=<40-hex sha>` or adds `&tree=<sha>`
- **THEN** the first gets 400 and the second's `tree` is ignored; no client value reaches git

### Requirement: Past-tick diff

The system SHALL answer `GET /api/v1/workspace/diff?path=P&tick=N` with the diff between the resolved checkpoint's base and tree for P, accepting only paths that are members of that tick view (404 `not_changed` otherwise).

#### Scenario: Path not in that view

- **GIVEN** `b.txt` changed only after the resolved checkpoint
- **WHEN** a client requests `diff?path=b.txt&tick=6`
- **THEN** the server answers 404 `not_changed`

### Requirement: Past-tick row fingerprint and size

The system SHALL set `size` to null in the tick view and each row's `fp` to the first 16 hex characters of the blake3 hash of the tree id, path and status, and `view_id` to `tick:<boot>:<first 16 hex of blake3(tree)>`.

#### Scenario: Same checkpoint, same ids

- **WHEN** a client requests the same past tick twice
- **THEN** both responses have the same `view_id` and the same `fp` values, and every `size` is null

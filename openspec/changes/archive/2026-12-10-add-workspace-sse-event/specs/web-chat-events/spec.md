## MODIFIED Requirements

### Requirement: Event names on the chat stream

The system SHALL emit only the event names `state`, `stream`, `ping` and `workspace` on the chat stream.

#### Scenario: Event allowlist

- **WHEN** a client reads the chat stream during a session with tool calls
- **THEN** every frame's event name is one of `state`, `stream`, `ping`, `workspace`

## ADDED Requirements

### Requirement: Workspace event on connect

The system SHALL send an `event: workspace` frame with the current workspace payload to every chat stream client right after connecting, once a workspace result exists, and SHALL compute one if none exists.

#### Scenario: First frames after connecting

- **GIVEN** a git workspace and a running `serve`
- **WHEN** an authenticated client opens the chat stream
- **THEN** it receives `event: state` and then `event: workspace` with `boot` and `rev`

### Requirement: Workspace event on revision change

The system SHALL send `event: workspace` to chat stream clients whenever the workspace `rev` changes, within 2 seconds of the writing tool call that caused it, and never for an unchanged `rev`.

#### Scenario: After fs_write

- **WHEN** the agent runs `fs_write` on `notes.txt`
- **THEN** within 2 seconds the client receives `event: workspace` with a greater `rev` and `summary.files` counting `notes.txt`

#### Scenario: Token streaming only

- **WHEN** the agent only streams an answer and reads files
- **THEN** no new `event: workspace` frame is sent

### Requirement: Workspace event payload

The system SHALL send in `event: workspace` the JSON fields `schema` (`onyx.web.workspace.v1`), `boot`, `rev`, `tick`, `cause` (`initial`, `tool`, `tick`, `rewind` or `fresh`), `available`, `reason`, `summary` `{files, added, removed, hidden, truncated}` and `history`.

#### Scenario: Shape

- **WHEN** a client receives `event: workspace`
- **THEN** its data parses as JSON with exactly those top-level fields and `summary.added`/`summary.removed` summing text files only

### Requirement: Workspace event carries no paths or content

The system SHALL NOT include file paths or file content in `event: workspace`.

#### Scenario: Unique file name

- **GIVEN** the agent wrote `zebra-canary-5512.txt` containing `CONTENT-CANARY`
- **WHEN** a client receives the resulting `event: workspace`
- **THEN** the data contains neither `zebra-canary-5512` nor `CONTENT-CANARY`

### Requirement: Revision history ring

The system SHALL send the whole history of revisions (at most 128 entries, oldest first) in every `event: workspace`, each entry with `rev`, `tick`, `anchor_tick`, `cause`, `available`, `files`, `added` and `removed`, where `anchor_tick` is `tick + 1` for cause `tool` and `tick` otherwise.

#### Scenario: History grows and is capped

- **WHEN** 130 distinct revisions have been produced
- **THEN** `history` has 128 entries and the oldest two are gone

#### Scenario: Anchor after the tool observation

- **WHEN** a revision is caused by an `fs_write` executed at tick 42
- **THEN** its history entry has `tick` 42 and `anchor_tick` 43, matching the tick of the tool's observation memory

### Requirement: History truncated on rewind

The system SHALL drop history entries whose `tick` is greater than the session tick after a rewind, and SHALL send `event: workspace` once after the rewind even if the workspace digest did not change.

#### Scenario: Rewind to before two writes

- **GIVEN** history entries at ticks 10, 20 and 30
- **WHEN** the user rewinds to tick 15
- **THEN** the next `event: workspace` has no history entry with `tick` greater than 15

### Requirement: Identity across restarts

The system SHALL identify each payload by the pair `(boot, rev)`, where a new server process has a new `boot` and may restart `rev` at a lower value.

#### Scenario: Restart of serve

- **WHEN** `serve` restarts and a client reconnects
- **THEN** the first `event: workspace` has a different `boot`

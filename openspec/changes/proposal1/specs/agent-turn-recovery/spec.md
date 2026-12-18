## ADDED Requirements

### Requirement: Orphan tool calls are repaired after restore

The system SHALL, on the first tick after a restore, give every tool call without a result an error result saying the process stopped before the tool returned, and add one system note with the number of repaired calls, before the next provider request.

#### Scenario: Snapshot between call and result

- **GIVEN** a snapshot taken after an agent emitted a tool call and before its result arrived
- **WHEN** the snapshot is restored and the agent continues
- **THEN** the next request contains an error result for that call and one note saying one call was repaired

#### Scenario: Nothing to repair

- **GIVEN** a snapshot where every tool call has a result
- **WHEN** it is restored
- **THEN** no result and no note are added

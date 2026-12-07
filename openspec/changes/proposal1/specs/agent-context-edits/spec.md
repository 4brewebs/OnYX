## ADDED Requirements

### Requirement: Model-proposed memory edits

The system SHALL let an agent propose edits of its own memory (drop or replace entries by sequence number) that are applied only through an `AgentMemoryEdit` event processed by a soul-agents system, and SHALL keep dropped or replaced entries in the graph, hidden and with their original text, instead of deleting or overwriting them.

#### Scenario: Drop an old tool result

- **GIVEN** an agent whose memory has entries 1 to 10, where 4 is a tool call and 5 its result
- **WHEN** the agent proposes dropping entries 4 and 5
- **THEN** both entries are marked hidden, the next projected request omits them, and the graph still contains them

#### Scenario: Replace keeps the original

- **GIVEN** an agent whose entry 6 has text `A`
- **WHEN** the agent proposes replacing entry 6 with text `B`
- **THEN** a new entry with text `B` takes the place of entry 6 in the next request, and entry 6 stays in the graph, hidden, with text `A`

#### Scenario: Replay reproduces the edit

- **GIVEN** a recorded trace that includes an accepted memory edit
- **WHEN** the trace is replayed
- **THEN** the projected requests are identical to the original run

### Requirement: Invalid edits are rejected whole

The system SHALL reject an edit without changing memory, and return a short error naming the cause, when it references a missing sequence number, the goal, the latest user message, a duplicated sequence number, or only one side of a tool call and its result.

#### Scenario: Orphaning a tool call

- **GIVEN** entry 4 is a tool call and entry 5 its result
- **WHEN** the agent proposes dropping only entry 5
- **THEN** no entry changes and the agent receives an error saying the call and its result must be edited together

### Requirement: Rollback after provider rejection

The system SHALL revert the agent's memory to the last version the provider accepted, through an `AgentMemoryRevert` event, when the request that follows an edit is rejected for its shape.

#### Scenario: Provider rejects the edited request

- **GIVEN** the provider accepted the request at memory version 3 and an edit produced version 4
- **WHEN** the provider rejects the request built from version 4 as malformed
- **THEN** memory returns to version 3 and the agent receives a note that its edit was undone

#### Scenario: Revert a replace

- **GIVEN** version 4 replaced entry 6 (text `A`) with a new entry (text `B`)
- **WHEN** memory reverts to version 3
- **THEN** the next request shows entry 6 with text `A`, the entry with text `B` is hidden, and both remain in the graph

## ADDED Requirements

### Requirement: Harness mode switchable at runtime

The system SHALL let the user change an agent's harness mode between `default` and `phased` during a session with a `/harness <mode>` command, applied through an `AgentHarnessSet` event that takes effect at the next turn boundary and is recorded in the trace.

#### Scenario: Switch to phased mid-session

- **GIVEN** an agent running with the default harness that has completed two turns
- **WHEN** the user sends `/harness phased`
- **THEN** the third request uses the phased prompt with the same tool definitions, the agent is in the localise phase, and its memory from the first two turns is kept

#### Scenario: Switch during a turn

- **GIVEN** an agent in the middle of a turn with a pending tool call
- **WHEN** the user sends `/harness phased`
- **THEN** the current turn finishes with the previous harness and the next turn uses the phased one

#### Scenario: Replay keeps the switch

- **GIVEN** a recorded trace that includes a harness switch
- **WHEN** the trace is replayed
- **THEN** the projected requests are identical to the original run

#### Scenario: Return to phased resumes the phase

- **GIVEN** a phased agent in the repair phase that was switched to `default`
- **WHEN** the user sends `/harness phased`
- **THEN** the agent resumes in the repair phase, not in localise

#### Scenario: Snapshot right after a switch

- **GIVEN** an agent just switched to `phased` in the repair phase
- **WHEN** a snapshot is saved, restored and the session continues
- **THEN** the agent keeps the phased mode and the repair phase, and the run equals one without the interruption

### Requirement: Rejected switches leave the mode unchanged

The system SHALL reject a switch, keep the current mode and report the reason, when the mode is unknown or is `minimal`, which changes the tool definitions and is only chosen when the agent starts.

#### Scenario: Minimal is not switchable

- **GIVEN** an agent running with the default harness
- **WHEN** the user sends `/harness minimal`
- **THEN** the mode stays `default` and the reply says `minimal` is chosen in the profile at start

#### Scenario: Show the current mode

- **GIVEN** an agent with the phased harness in the repair phase
- **WHEN** the user sends `/harness` without an argument
- **THEN** the reply shows `phased` and the phase `repair`

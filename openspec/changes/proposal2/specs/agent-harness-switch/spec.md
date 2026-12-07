## ADDED Requirements

### Requirement: Harness mode switchable at runtime

The system SHALL let the user change an agent's harness mode (`default`, `phased`, `minimal`) during a session with a `/harness <mode>` command, applied through an `AgentHarnessSet` event that takes effect at the next turn boundary and is recorded in the trace.

#### Scenario: Switch to phased mid-session

- **GIVEN** an agent running with the default harness that has completed two turns
- **WHEN** the user sends `/harness phased`
- **THEN** the third request uses the phased prompt and the localise tools, and the agent's memory from the first two turns is kept

#### Scenario: Switch during a turn

- **GIVEN** an agent in the middle of a turn with a pending tool call
- **WHEN** the user sends `/harness minimal`
- **THEN** the current turn finishes with the previous harness and the next turn uses the minimal one

#### Scenario: Replay keeps the switch

- **GIVEN** a recorded trace that includes a harness switch
- **WHEN** the trace is replayed
- **THEN** the projected requests are identical to the original run

### Requirement: Rejected switches leave the mode unchanged

The system SHALL reject a switch, keep the current mode and report the reason, when the mode is unknown or when it is `minimal` and the effective sandbox mode is `off`.

#### Scenario: Minimal without sandbox

- **GIVEN** a session with `--sandbox off`
- **WHEN** the user sends `/harness minimal`
- **THEN** the mode stays as it was and the reply names `minimal` and `off`

#### Scenario: Show the current mode

- **GIVEN** an agent with the phased harness in the repair phase
- **WHEN** the user sends `/harness` without an argument
- **THEN** the reply shows `phased` and the phase `repair`

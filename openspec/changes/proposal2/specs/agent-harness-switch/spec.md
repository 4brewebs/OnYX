## ADDED Requirements

### Requirement: Three harness modes switchable at runtime

The system SHALL offer three harness modes, `guided` (fixed phases for small models), `classic` (the current loop, the default) and `free` (short prompt, shell only), and SHALL let the user change between any of them during a session with `/harness <mode>`, applied through an `AgentHarnessSet` event that takes effect at the next turn boundary and is recorded in the trace.

#### Scenario: Classic to guided mid-session

- **GIVEN** an agent in `classic` mode that has completed two turns
- **WHEN** the user sends `/harness guided`
- **THEN** the third request uses the guided prompt with the same tool definitions, the agent is in the localise phase, and its memory from the first two turns is kept

#### Scenario: Switch during a turn

- **GIVEN** an agent in the middle of a turn with a pending tool call
- **WHEN** the user sends `/harness free`
- **THEN** the current turn finishes in the previous mode and the next turn uses `free`

#### Scenario: Classic to free

- **GIVEN** an agent in `classic` mode whose memory has calls to the file-read tool
- **WHEN** the user sends `/harness free` and the next request is projected
- **THEN** the request offers only the shell tool, past calls to tools not offered appear as plain text, and the graph memory is unchanged

#### Scenario: Replay keeps the switch

- **GIVEN** a recorded trace that includes switches between the three modes
- **WHEN** the trace is replayed
- **THEN** the projected requests are identical to the original run

#### Scenario: Return to guided resumes the phase

- **GIVEN** a guided agent in the repair phase that was switched to `classic`
- **WHEN** the user sends `/harness guided`
- **THEN** the agent resumes in the repair phase, not in localise

#### Scenario: Snapshot right after a switch

- **GIVEN** an agent just switched to `guided` in the repair phase
- **WHEN** a snapshot is saved, restored and the session continues
- **THEN** the agent keeps the guided mode and the repair phase, and the run equals one without the interruption

### Requirement: Rejected switches leave the mode unchanged

The system SHALL reject a switch, keep the current mode and report the reason, when the mode is unknown or when it is `free` and the effective sandbox mode is `off`.

#### Scenario: Free without sandbox

- **GIVEN** a session with `--sandbox off` and an agent in `classic` mode
- **WHEN** the user sends `/harness free`
- **THEN** the mode stays `classic` and the reply names `free` and `off`

#### Scenario: Unknown mode

- **GIVEN** an agent in `classic` mode
- **WHEN** the user sends `/harness turbo`
- **THEN** the mode stays `classic` and the reply lists `guided`, `classic` and `free`

#### Scenario: Show the current mode

- **GIVEN** an agent in `guided` mode in the repair phase
- **WHEN** the user sends `/harness` without an argument
- **THEN** the reply shows `guided` and the phase `repair`

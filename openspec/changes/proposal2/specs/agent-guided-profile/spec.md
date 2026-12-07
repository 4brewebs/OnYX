## ADDED Requirements

### Requirement: Opt-in guided harness profile

The system SHALL offer an LLM profile option `harness = "guided"` that runs an agent through fixed phases (localise, repair, validate) enforced by a soul-agents policy over the existing systems, offering the same tool definitions as the classic loop and rejecting with a short error any call not allowed in the current phase, and SHALL keep the classic loop (`harness = "classic"`) as the default.

#### Scenario: Off-phase call rejected

- **GIVEN** an agent with the guided profile in the localise phase
- **WHEN** it calls a write or shell tool
- **THEN** the tool does not run and the agent receives a one-line error naming the phase and the allowed tools

#### Scenario: Tool definitions unchanged across phases

- **GIVEN** an agent with the guided profile
- **WHEN** it moves from localise to repair
- **THEN** the tool definitions in the next request are byte-identical to the previous one

#### Scenario: Localise ends without a tool call

- **GIVEN** an agent with the guided profile in the localise phase
- **WHEN** a turn ends with an assistant message and no tool call
- **THEN** the agent moves to the repair phase, the message stays in its memory, and repair tool calls are accepted

#### Scenario: Validation failure returns to repair

- **GIVEN** an agent in the validate phase whose `[verify]` command fails
- **WHEN** the result is processed
- **THEN** the agent returns to the repair phase and the failure output is in its memory

### Requirement: Three-profile comparison recipe

The system SHALL document a bench recipe that runs the classic loop (`harness = "classic"`), the guided profile, the free profile from `proposal1` and a guided-until-repair-then-classic variant on the same tasks with `--runs N`, and reports the outcome metrics for each.

#### Scenario: Recipe output

- **GIVEN** a small model and the documented recipe with N = 5
- **WHEN** the bench runs
- **THEN** the report has one row per profile with solve rate, tokens per solved task and turns per solved task

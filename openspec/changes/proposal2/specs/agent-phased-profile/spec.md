## ADDED Requirements

### Requirement: Opt-in phased harness profile

The system SHALL offer an LLM profile option `harness = "phased"` that runs an agent through fixed phases (localise, repair, validate) enforced by a soul-agents policy over the existing systems, exposing only the tools allowed in the current phase, and SHALL keep the current loop as the default.

#### Scenario: Tools limited by phase

- **GIVEN** an agent with the phased profile in the localise phase
- **WHEN** the request is projected
- **THEN** it offers only read and search tools, and no write or shell tools

#### Scenario: Localise ends without a tool call

- **GIVEN** an agent with the phased profile in the localise phase
- **WHEN** a turn ends with an assistant message and no tool call
- **THEN** the agent moves to the repair phase, the message stays in its memory, and the next request offers the repair tools

#### Scenario: Validation failure returns to repair

- **GIVEN** an agent in the validate phase whose `[verify]` command fails
- **WHEN** the result is processed
- **THEN** the agent returns to the repair phase and the failure output is in its memory

### Requirement: Three-profile comparison recipe

The system SHALL document a bench recipe that runs the current loop, the phased profile and the minimal profile from `proposal1` on the same tasks with `--runs N`, and reports the outcome metrics for each.

#### Scenario: Recipe output

- **GIVEN** a small model and the documented recipe with N = 5
- **WHEN** the bench runs
- **THEN** the report has one row per profile with solve rate, tokens per solved task and turns per solved task

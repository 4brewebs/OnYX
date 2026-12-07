## ADDED Requirements

### Requirement: Opt-in minimal harness profile

The system SHALL offer an LLM profile option `harness = "minimal"` that uses a short descriptive system prompt and exposes only the shell tool with an optional per-call timeout, and SHALL keep the current harness as the default.

#### Scenario: Default unchanged

- **GIVEN** a profile without the `harness` key
- **WHEN** an agent starts
- **THEN** it uses the current prompt and tool set

#### Scenario: Timeout clamped

- **GIVEN** the minimal profile and the default policy (`max_command_timeout` of 600 seconds)
- **WHEN** the model calls the shell tool with `timeout_s = 7200`
- **THEN** the command runs with a 600-second timeout and the result says the value was clamped

#### Scenario: No timeout argument

- **GIVEN** the minimal profile and the default policy
- **WHEN** the model calls the shell tool without `timeout_s`
- **THEN** the command runs with `command_timeout` (30 seconds)

### Requirement: Minimal profile requires a sandbox

The system SHALL refuse to start an agent with the minimal profile when the effective sandbox mode is `off`, with an error naming the profile and the mode.

#### Scenario: Sandbox off

- **GIVEN** `--sandbox off` and the minimal profile
- **WHEN** the agent is started
- **THEN** it does not start and the error names `harness = "minimal"` and `off`

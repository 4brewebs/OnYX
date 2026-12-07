## ADDED Requirements

### Requirement: Per-turn meter visible to the model

The system SHALL append to each projected request one meter line with the turn number, context tokens and their share of the model window, cumulative input tokens with the cached share, output tokens, cost or `unknown`, and elapsed time.

#### Scenario: Second turn

- **GIVEN** an agent that completed one turn with usage reported by the provider
- **WHEN** the second request is projected
- **THEN** it contains exactly one meter line with turn 2 and the usage reported so far

### Requirement: Meter does not break prompt caching

The system SHALL place the meter line at the end of the last message of the request and SHALL NOT place it in the system block or tool definitions.

#### Scenario: Anthropic cached prefix

- **GIVEN** an Anthropic profile with `cache_control` on the system block and the last tool definition
- **WHEN** two consecutive requests are projected
- **THEN** the system block and tool definitions are byte-identical in both

### Requirement: Elapsed time enters as Ingress

The system SHALL measure elapsed time in the adapter, deliver it to the brain as an Ingress event and record it in the trace, so a replay produces the same meter lines.

#### Scenario: Replay

- **GIVEN** a recorded trace with three turns
- **WHEN** it is replayed on a slower machine
- **THEN** the three meter lines equal the recorded ones

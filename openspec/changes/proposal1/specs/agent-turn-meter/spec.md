## ADDED Requirements

### Requirement: Per-turn meter visible to the model

The system SHALL append to each projected request one meter line with the turn number, context tokens and their share of the model window, cumulative input tokens with the cached share, output tokens, cost or `unknown`, and elapsed time.

#### Scenario: Second turn

- **GIVEN** an agent that completed one turn with usage reported by the provider
- **WHEN** the second request is projected
- **THEN** it contains exactly one meter line with turn 2 and the usage reported so far

#### Scenario: First turn

- **GIVEN** an agent that has not received any provider response
- **WHEN** the first request is projected
- **THEN** its meter line shows turn 1, `ctx` as the character estimate prefixed with `~`, input and output 0, and cost 0 or `unknown`

#### Scenario: Meter is not stored

- **GIVEN** an agent after three turns
- **WHEN** its memory entries are read from the graph
- **THEN** none of them contains a meter line

### Requirement: Meter does not break prompt caching

The system SHALL add the meter line only at projection time, at the end of the last user or tool-result message of the request, SHALL NOT store it in agent memory, and SHALL NOT place it in the system block or tool definitions.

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

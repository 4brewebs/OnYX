## ADDED Requirements

### Requirement: Compaction triggered by reported tokens

The system SHALL decide automatic compaction from the input and output tokens the provider reported for the last turn, compared with `auto_compact_ratio` times the model window, and SHALL fall back to the character estimate only before the first reported usage.

#### Scenario: Small window

- **GIVEN** a 32 000-token window, ratio 0.8, and a last turn reporting 25 000 input and 1 000 output tokens
- **WHEN** the next request is projected
- **THEN** compaction runs before that request is sent

#### Scenario: First request

- **GIVEN** a new session with no reported usage
- **WHEN** the first request is projected
- **THEN** the character estimate decides whether to compact

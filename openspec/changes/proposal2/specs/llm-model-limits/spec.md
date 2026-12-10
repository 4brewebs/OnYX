## ADDED Requirements

### Requirement: Per-profile model window and prices

The system SHALL read optional `context_tokens`, `price_in`, `price_cached_in` and `price_out` from the active LLM profile, and SHALL use them before the built-in tables.

#### Scenario: Local model with a declared window

- **GIVEN** a profile for a local model with `context_tokens = 32000`
- **WHEN** the session starts
- **THEN** the model window used for budgets and the meter is 32 000 tokens

#### Scenario: Unknown model without a declared window

- **GIVEN** a model name not in the built-in table and no `context_tokens`
- **WHEN** the session starts
- **THEN** the window is 200 000 tokens, and both `openonyx doctor` and the status bar warn once that it is assumed

### Requirement: Unknown cost is reported as unknown

The system SHALL report cost as `unknown` when no price is known for the model, in the status bar, the model meter and the bench report, and SHALL NOT report it as zero.

#### Scenario: New model name

- **GIVEN** a model with no built-in price and no profile prices
- **WHEN** a turn completes
- **THEN** the status bar shows cost `unknown`

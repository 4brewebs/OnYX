## ADDED Requirements

### Requirement: Repeated runs per candidate

The system SHALL accept `--runs N` in `openonyx bench`, run each live candidate N times per task sequentially, and run `replay:` candidates once.

#### Scenario: Three runs

- **GIVEN** one live candidate and `--runs 3`
- **WHEN** the bench runs
- **THEN** the report lists three runs for that candidate

### Requirement: Outcome metrics

The system SHALL report per candidate the solve rate, tokens per solved task computed as all tokens of all runs divided by the number of solved runs, mean turns of solved runs, and the minimum and maximum tokens of solved runs.

#### Scenario: Failed runs are paid for

- **GIVEN** three runs using 10 000, 12 000 and 50 000 tokens, of which only the first two solve the task
- **WHEN** the report is generated
- **THEN** the solve rate is 2/3 and tokens per solved task is 36 000

#### Scenario: Nothing solved

- **GIVEN** three runs and none solves the task
- **WHEN** the report is generated
- **THEN** the solve rate is 0/3 and tokens per solved task is shown as not applicable

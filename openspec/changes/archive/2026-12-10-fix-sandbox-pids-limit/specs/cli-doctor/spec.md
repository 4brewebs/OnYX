## ADDED Requirements

### Requirement: Process-limit mechanism report

The system SHALL print in `openonyx doctor` the active `max_pids` mechanism (`cgroup`, `userns`, `uid+margin` or `none`), the effective value, and whether it limits the job or the whole user.

#### Scenario: Linux with bwrap and no writable cgroup

- **GIVEN** Linux, bwrap available and a non-writable cgroup
- **WHEN** the user runs `openonyx doctor`
- **THEN** a check line names the `userns` mechanism, the value and "per job"

#### Scenario: Off mode

- **GIVEN** the effective sandbox mode is `off`
- **WHEN** the user runs `openonyx doctor`
- **THEN** a warning names the `uid+margin` mechanism and says the limit is per user, not per job

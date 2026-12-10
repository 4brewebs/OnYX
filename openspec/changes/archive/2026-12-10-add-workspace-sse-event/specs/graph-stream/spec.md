## ADDED Requirements

### Requirement: Graph stream never carries workspace events

The system SHALL NOT send `event: workspace` on the graph stream.

#### Scenario: Write during a graph subscription

- **GIVEN** a client subscribed to `GET /api/v1/graph/events`
- **WHEN** the agent runs `fs_write`
- **THEN** the graph stream carries no `event: workspace` frame

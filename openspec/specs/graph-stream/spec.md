# graph-stream Specification

## Purpose

Describes the Glass-Box Graph Server-Sent Events stream `GET /api/v1/graph/events` that pushes `onyx.graph.topology.v1` frames to the `/graph` viewer. Baseline written from `open-onyx/src/web.rs` (`publish_live_graph`, `handle_graph_sse`) at add4345 (v0.2.0).

## Requirements

### Requirement: Topology frame on connect

The system SHALL send an `event: topology` frame with the current live projection when a subscriber connects and a live graph exists.

#### Scenario: Connect during a session

- **GIVEN** a running session with a live graph
- **WHEN** an authenticated client opens the graph stream
- **THEN** the first event is `event: topology`

### Requirement: Frame on every publication

The system SHALL send a new `event: topology` frame every time the live graph is published, even when the projection is identical to the previous one.

#### Scenario: Re-publication without change

- **WHEN** the same graph is published twice at the same tick
- **THEN** subscribers receive two identical `event: topology` frames

### Requirement: Keep-alive ping

The system SHALL send a named `event: ping` frame when no frame was sent for 15 seconds.

#### Scenario: Idle graph stream

- **WHEN** 15 seconds pass without a publication
- **THEN** the subscriber receives `event: ping`

### Requirement: Subscriber limit

The system SHALL accept at most 4 concurrent graph subscribers and answer a fifth with 429, a `Retry-After: 5` header and a JSON body whose only field is `error`.

#### Scenario: Fifth subscriber

- **GIVEN** 4 open graph streams
- **WHEN** a fifth client connects
- **THEN** it receives `429 Too Many Requests`, `Retry-After: 5` and `{"error":"graph viewer limit reached (4 concurrent subscribers)"}`

### Requirement: No reconnection hint and no milestone events

The system SHALL NOT send an SSE `retry:` field or any `milestones` event on the graph stream; milestones are only served by `GET /api/v1/graph/milestones`.

#### Scenario: Milestones only on request

- **WHEN** a milestone is saved during a session
- **THEN** the graph stream carries no milestone event and the list is visible only through `GET /api/v1/graph/milestones`

### Requirement: Graph stream never carries workspace events

The system SHALL NOT send `event: workspace` on the graph stream.

#### Scenario: Write during a graph subscription

- **GIVEN** a client subscribed to `GET /api/v1/graph/events`
- **WHEN** the agent runs `fs_write`
- **THEN** the graph stream carries no `event: workspace` frame

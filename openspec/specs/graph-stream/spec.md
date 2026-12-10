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

The system SHALL send a new `event: topology` frame when the live graph is published with a projection that differs byte-wise from the current live frame, and SHALL NOT bump the version or wake subscribers when it is byte-identical.

#### Scenario: Re-publication without change

- **WHEN** the same graph is published twice at the same tick
- **THEN** subscribers receive one `event: topology` frame

#### Scenario: New tick

- **WHEN** the graph is published at a new tick
- **THEN** subscribers receive a new `event: topology` frame

#### Scenario: New subscriber after suppression

- **GIVEN** a suppressed identical publication
- **WHEN** a new client connects
- **THEN** it still receives the current frame on connect

### Requirement: Keep-alive ping

The system SHALL send a named `event: ping` frame when no frame was sent for 15 seconds.

#### Scenario: Idle graph stream

- **WHEN** 15 seconds pass without a publication
- **THEN** the subscriber receives `event: ping`

### Requirement: Subscriber limit

The system SHALL accept at most 4 concurrent graph subscribers and answer a fifth with 429, a `Retry-After: 3` header and the JSON body `{"error":"too_many_subscribers","message":<text>,"retry_after":3}`.

#### Scenario: Fifth subscriber

- **GIVEN** 4 open graph streams
- **WHEN** a fifth client connects
- **THEN** it receives `429 Too Many Requests`, `Retry-After: 3` and a JSON body with `error` `too_many_subscribers` and `retry_after` 3

### Requirement: Graph stream never carries workspace events

The system SHALL NOT send `event: workspace` on the graph stream.

#### Scenario: Write during a graph subscription

- **GIVEN** a client subscribed to `GET /api/v1/graph/events`
- **WHEN** the agent runs `fs_write`
- **THEN** the graph stream carries no `event: workspace` frame

### Requirement: Reconnection hint

The system SHALL write `retry: 3000` exactly once on a graph stream, right after the 200 response headers and before any event.

#### Scenario: Start of stream

- **WHEN** an authenticated client opens the graph stream
- **THEN** the first SSE field after the headers is `retry: 3000`

### Requirement: Milestones on the graph stream

The system SHALL send `event: milestones` with the same JSON body as `GET /api/v1/graph/milestones` once on connect and again whenever the milestone list changes, detected at the latest on the next stream wake-up (at most 15 seconds).

#### Scenario: On connect

- **WHEN** a client opens the graph stream
- **THEN** it receives one `event: milestones` frame whose data equals the body of `GET /api/v1/graph/milestones`

#### Scenario: New milestone

- **GIVEN** an open graph stream
- **WHEN** a milestone is saved and the stream wakes up
- **THEN** the client receives a new `event: milestones` frame including it

### Requirement: Graph stream event allowlist

The system SHALL emit only the event names `topology`, `ping` and `milestones` on the graph stream.

#### Scenario: Session with writes and milestones

- **WHEN** a client reads the graph stream during a session with file writes and milestones
- **THEN** every event name is one of `topology`, `ping`, `milestones`

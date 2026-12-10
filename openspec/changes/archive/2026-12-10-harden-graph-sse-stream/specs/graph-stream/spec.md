## MODIFIED Requirements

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

### Requirement: Subscriber limit

The system SHALL accept at most 4 concurrent graph subscribers and answer a fifth with 429, a `Retry-After: 3` header and the JSON body `{"error":"too_many_subscribers","message":<text>,"retry_after":3}`.

#### Scenario: Fifth subscriber

- **GIVEN** 4 open graph streams
- **WHEN** a fifth client connects
- **THEN** it receives `429 Too Many Requests`, `Retry-After: 3` and a JSON body with `error` `too_many_subscribers` and `retry_after` 3

## REMOVED Requirements

### Requirement: No reconnection hint and no milestone events
**Reason**: The 2D-lanes graph needs a server reconnection hint and milestone updates pushed on the stream so the client never polls (D-19, R-G7, R-G8).
**Migration**: Replaced by "Reconnection hint" and "Milestones on the graph stream". `GET /api/v1/graph/milestones` keeps working unchanged.

## ADDED Requirements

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

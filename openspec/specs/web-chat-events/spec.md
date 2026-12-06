# web-chat-events Specification

## Purpose

Describes the chat Server-Sent Events stream `GET /api/v1/events` of `openonyx serve`, which keeps the PWA chat in sync with the session. Baseline written from `open-onyx/src/web.rs` (`handle_sse_stream`) at add4345 (v0.2.0).

## Requirements

### Requirement: Authenticated chat event stream

The system SHALL serve `GET /api/v1/events` as `text/event-stream` only to authenticated clients (Bearer or session cookie).

#### Scenario: Unauthenticated request

- **WHEN** a client requests `/api/v1/events` without credentials
- **THEN** the server answers 401 and opens no stream

### Requirement: Full state on connect

The system SHALL send an `event: state` frame with the current `onyx.web.state.v1` snapshot as soon as a client connects.

#### Scenario: First frame is the state

- **WHEN** an authenticated client opens the stream
- **THEN** the first event is `event: state` with the full snapshot

### Requirement: State and stream updates

The system SHALL send `event: state` when the published snapshot changes and `event: stream` when only the streaming preview changes, waking within 500 ms of a change.

#### Scenario: Snapshot change

- **WHEN** the session publishes a different snapshot
- **THEN** connected clients receive a new `event: state` frame

### Requirement: Named keep-alive ping

The system SHALL send a named `event: ping` frame when no other frame was sent for 5 seconds.

#### Scenario: Idle stream

- **GIVEN** an open stream and an idle session
- **WHEN** 5 seconds pass without frames
- **THEN** the client receives `event: ping`

### Requirement: Event names on the chat stream

The system SHALL emit only the event names `state`, `stream` and `ping` on the chat stream.

#### Scenario: Event allowlist

- **WHEN** a client reads the chat stream during a session with tool calls
- **THEN** every frame's event name is one of `state`, `stream`, `ping`

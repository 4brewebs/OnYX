# graph-stream-client Specification

## Purpose
How the graph viewer keeps its live stream healthy without polling.

## Requirements

### Requirement: Event-driven liveness
The viewer SHALL treat the stream as dead after 45 s without a `ping` or `topology` event, using one single-shot timer re-armed by each event, and SHALL NOT use `setInterval` anywhere.

#### Scenario: Frozen test server
- **GIVEN** a test server that stops sending events after the first frame
- **WHEN** 46 s pass
- **THEN** the viewer closes the stream and reconnects
- **AND** `rg -n "setInterval" open-onyx/web/graph.js` finds nothing

### Requirement: Backoff with jitter
After an error the viewer SHALL retry with delays of 1, 2, 4, 8, 16 and then 30 s, each with ±20% jitter, and SHALL reconnect immediately on `online` and when the page becomes visible.

#### Scenario: Sixty seconds offline
- **WHEN** CDP sets the network offline for 60 s and then restores it
- **THEN** the observed retry delays are 1, 2, 4, 8, 16 and 30 s within ±20%
- **AND** after reconnecting the model equals the server state

### Requirement: Honest failure messages
After an error the viewer SHALL make one probe request; on 401 it SHALL show "Session locked — open the chat to sign in" with a link to `/` and SHALL stop retrying. If the probe succeeds but the stream fails three times within 2 s each, it SHALL show "Too many graph tabs open (max 4)".

#### Scenario: Signed-out probe
- **GIVEN** the session cookie is invalid
- **WHEN** the stream errors
- **THEN** the message and link are visible and no further retries are made

### Requirement: Quiet when hidden
The viewer SHALL close the stream on `pagehide` and when the page is hidden, and reopen it when visible.

#### Scenario: Hide and show
- **WHEN** the page visibility goes hidden and then visible
- **THEN** the `EventSource` closes and a new one opens on visible

### Requirement: Identical and bursty frames cost nothing
Frames equal to the previous one SHALL cause no render work, and bursts SHALL be coalesced so only the latest frame is processed per animation frame.

#### Scenario: Hundred identical frames
- **WHEN** 100 identical frames arrive
- **THEN** a `MutationObserver` on `#gb-grid` records 0 mutations

### Requirement: Milestones through the stream
The viewer SHALL use `event: milestones` from the stream and MUST NOT fetch milestones on every tick; if none has arrived after the first `topology` it SHALL fetch once and not repeat.

#### Scenario: Stream carries milestones
- **WHEN** the stream sends `milestones` on connect and the list later changes
- **THEN** the scrubber shows each list and the network log has no periodic milestones request

### Requirement: Validated and tolerant input
The viewer MUST accept only schema `onyx.graph.topology.v1`, keeping the previous model and showing "Unsupported server version" otherwise, and MUST ignore unknown event names such as `workspace`.

#### Scenario: Unknown event
- **WHEN** a `workspace` event is injected
- **THEN** it is ignored with no error and no announcement

### Requirement: Outage is announced once
After more than 30 s of lost stream the viewer SHALL announce "Graph stream lost — retrying." once through `#gb-sr-status`, and on recovery "Graph stream restored." once. Reconnecting and loading states MUST NOT be announced.

#### Scenario: Offline for 35 s
- **WHEN** the network is offline for 35 s and restored
- **THEN** `#gb-sr-status` receives exactly those two messages, once each

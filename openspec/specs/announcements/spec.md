# announcements Specification

## Purpose
How the PWA tells assistive technology about events the user cannot see, without spam and without losing messages behind modals.

## Requirements

### Requirement: Single polite and single assertive region
The chat page SHALL contain exactly one polite live region `#sr-status` and exactly one assertive live region `#sr-alert` (`aria-live="assertive"`, `aria-atomic="true"`, no `role="alert"`), both visually hidden and present from first paint. Each modal `<dialog>` SHALL contain its own polite `[data-sr]` region.

#### Scenario: Closed allowlist of live regions
- **GIVEN** the chat page is loaded on E (1440x900) and on M (360x740)
- **WHEN** a test lists every element with `aria-live`, `role="status"`, `role="alert"` or `role="log"`
- **THEN** each element is `#sr-status`, `#sr-alert`, a `[data-sr]` inside a `<dialog>`, `#login-error`, `#edit-mem-error` or `#llm-modal-status`
- **AND** `#composer-status`, `#tdb-error` and `#tdb-revert-warn` have no live attribute and no live role

### Requirement: Errors are announced when they appear
`reportError(message)` and `showTdbError(message)` MUST announce the message through `announce`, and the visible status elements MUST NOT be live regions.

#### Scenario: Composer error is announced once
- **GIVEN** the page is idle
- **WHEN** the app calls `reportError("x")`
- **THEN** `#sr-status` text becomes `x` exactly once
- **AND** the visible composer status also shows `x` as text

### Requirement: Announcements inside a modal are heard
The announcement target SHALL be resolved when the queue is flushed: the `[data-sr]` region of the open modal `<dialog>` if there is one, otherwise `#sr-status` (or `#sr-alert` for alerts).

#### Scenario: Approval arrives while a modal is open
- **GIVEN** `#llm-modal` is open (showModal)
- **WHEN** a new approval request arrives over SSE
- **THEN** the approval text appears in `#llm-modal [data-sr]` and `#sr-status` is unchanged
- **AND** the text is announced once per request key

#### Scenario: Modal opens while a message is queued
- **GIVEN** a message was queued 50 ms ago
- **WHEN** a modal opens before the 200 ms window ends
- **THEN** the message is written into that modal's `[data-sr]`

### Requirement: Two-level queue
There SHALL be one `announce(msg, { priority = 'normal', delayMs = 0, pinned = false })`. Messages are collected for 200 ms; the `high` bucket is written first; pending `normal` messages MUST NOT be dropped and are written at least 1000 ms after the `high` write. Distinct messages of one bucket are joined with a space up to 3; beyond that the oldest non-pinned collapse into "N more updates". A `pinned` message MUST NOT be collapsed or dropped.

#### Scenario: High then normal
- **WHEN** within one 200 ms window a test announces two `normal` messages and one `high` message
- **THEN** the `high` text is written first, and the `normal` texts are written no earlier than 1000 ms later, none lost

#### Scenario: Burst of messages
- **WHEN** six distinct `normal` messages, one of them `pinned`, arrive within 200 ms
- **THEN** the written text keeps the pinned message and ends with "N more updates" for the collapsed older ones

#### Scenario: Native notify
- **GIVEN** `document.ariaNotify` exists
- **WHEN** a message is announced
- **THEN** it is sent to `ariaNotify` and not also written to a region

### Requirement: Connection loss is announced once
When the SSE connection is down for more than 30 s the front SHALL announce "Connection lost — retrying." once through `#sr-alert`, and on recovery SHALL announce "Connection restored." once through `#sr-status`.

#### Scenario: Offline for 35 s
- **GIVEN** the chat is connected
- **WHEN** CDP `Network.emulateNetworkConditions` sets offline for 35 s and then restores the network
- **THEN** `#sr-alert` receives "Connection lost — retrying." exactly once
- **AND** `#sr-status` receives "Connection restored." exactly once

### Requirement: No transition or progress chatter
The front MUST NOT announce panel open or close, popover open or close, normal state refreshes, or "Loading", "Connecting" and "Reconnecting" states.

#### Scenario: Sixty quiet refreshes
- **GIVEN** a session with plan and telemetry
- **WHEN** 60 `state` events with no meaningful change arrive and the user toggles two panels
- **THEN** no region in the allowlist receives any text

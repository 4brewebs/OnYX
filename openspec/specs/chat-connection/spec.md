# chat-connection Specification

## Purpose
How the chat detects a dead event stream without polling.

## Requirements

### Requirement: Event-driven watchdog
The chat SHALL detect a silent stream with a single timer that is re-armed by every `ping` or event and fires after 20 s without any, and SHALL NOT use a recurring timer for this.

#### Scenario: Frozen server
- **GIVEN** a test server that stops sending `ping` and events after the first state
- **WHEN** 25 s pass on E (1440x900)
- **THEN** `#conn-pill` reads "Reconnecting" (a word, not only colour) and the page opens a new `EventSource`

#### Scenario: Static check
- **WHEN** `rg -n "setInterval" open-onyx/web/app.js` runs
- **THEN** it finds no watchdog use of `setInterval`

### Requirement: Zero polling while idle
With a healthy stream and no user action the page MUST NOT issue periodic network requests.

#### Scenario: One hundred twenty seconds idle
- **GIVEN** CDP `Network.enable` on E and on M (360x740)
- **WHEN** the page idles for 120 s
- **THEN** the log shows only the open `EventSource` and no periodic fetch or XHR

### Requirement: Outage is surfaced once
After more than 30 s of failed reconnects the front SHALL show "Offline" or "Reconnecting" in `#conn-pill` and announce the outage once, and on recovery show "Live" and announce restoration once.

#### Scenario: Offline for 35 s
- **WHEN** the network is offline for 35 s and then restored
- **THEN** `#conn-pill` goes Reconnecting/Offline then "Live", with one alert and one restore announcement

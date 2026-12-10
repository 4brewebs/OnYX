## ADDED Requirements

### Requirement: graph-layout.js asset

The system SHALL serve the embedded `/graph-layout.js` without authentication, with status 200, `Content-Type: application/javascript; charset=utf-8` and the same hardening headers as `/graph.js`.

#### Scenario: Request the module

- **WHEN** an unauthenticated client requests `GET /graph-layout.js`
- **THEN** the response is 200 with `Content-Type: application/javascript; charset=utf-8` and a non-empty body

#### Scenario: HEAD request

- **WHEN** a client sends `HEAD /graph-layout.js`
- **THEN** the response has the same status and headers and no body

### Requirement: graph-layout.js loaded by a static tag

The system SHALL serve `/graph` with a static `<script src="/graph-layout.js" defer></script>` tag, before `/graph-classic.js` and `/graph.js`, and no script element created at runtime.

#### Scenario: Page references the module

- **WHEN** a client requests `/graph`
- **THEN** the HTML contains `src="/graph-layout.js"` with `defer` before `/graph-classic.js` and `/graph.js`

### Requirement: graph-layout.js is DOM-safe under the strict CSP

The system SHALL serve a `graph-layout.js` that contains none of `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function` or `setAttribute('style'`.

#### Scenario: Forbidden sinks

- **WHEN** the embedded `graph-layout.js` is inspected
- **THEN** none of the forbidden sink strings is present

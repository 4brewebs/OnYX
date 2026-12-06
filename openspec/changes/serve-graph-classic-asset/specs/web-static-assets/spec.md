## ADDED Requirements

### Requirement: graph-classic.js asset

The system SHALL serve the embedded `/graph-classic.js` without authentication, with status 200, `Content-Type: application/javascript; charset=utf-8` and the same hardening headers as `/graph.js`.

#### Scenario: Request the module

- **WHEN** an unauthenticated client requests `GET /graph-classic.js`
- **THEN** the response is 200 with `Content-Type: application/javascript; charset=utf-8` and a non-empty body

#### Scenario: HEAD request

- **WHEN** a client sends `HEAD /graph-classic.js`
- **THEN** the response has the same status and headers and no body

### Requirement: graph-classic.js loaded by a static tag

The system SHALL serve `/graph` with a static `<script src="/graph-classic.js" defer></script>` tag, after `/graph-layout.js` (if present) and before `/graph.js`, and no script element created at runtime.

#### Scenario: Page references the module

- **WHEN** a client requests `/graph`
- **THEN** the HTML contains `src="/graph-classic.js"` with `defer` after `/graph-layout.js` (if present) and before `/graph.js`

### Requirement: graph-classic.js is DOM-safe under the strict CSP

The system SHALL serve a `graph-classic.js` that contains none of `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function` or `setAttribute('style'`.

#### Scenario: Forbidden sinks

- **WHEN** the embedded `graph-classic.js` is inspected
- **THEN** none of the forbidden sink strings is present

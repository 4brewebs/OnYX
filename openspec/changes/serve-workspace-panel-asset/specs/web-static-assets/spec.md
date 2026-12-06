## ADDED Requirements

### Requirement: workspace-panel.js asset

The system SHALL serve the embedded `/workspace-panel.js` without authentication, with status 200, `Content-Type: application/javascript; charset=utf-8` and the same hardening headers as `/graph.js`.

#### Scenario: Request the module

- **WHEN** an unauthenticated client requests `GET /workspace-panel.js`
- **THEN** the response is 200 with `Content-Type: application/javascript; charset=utf-8` and a non-empty body

#### Scenario: HEAD request

- **WHEN** a client sends `HEAD /workspace-panel.js`
- **THEN** the response has the same status and headers and no body

### Requirement: workspace-panel.js loaded by a static tag

The system SHALL serve `/` with a static `<script src="/workspace-panel.js" defer></script>` tag, before `/app.js`, and no script element created at runtime.

#### Scenario: Page references the module

- **WHEN** a client requests `/`
- **THEN** the HTML contains `src="/workspace-panel.js"` with `defer` before `/app.js`

### Requirement: workspace-panel.js is DOM-safe under the strict CSP

The system SHALL serve a `workspace-panel.js` that contains none of `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function` or `setAttribute('style'`.

#### Scenario: Forbidden sinks

- **WHEN** the embedded `workspace-panel.js` is inspected
- **THEN** none of the forbidden sink strings is present

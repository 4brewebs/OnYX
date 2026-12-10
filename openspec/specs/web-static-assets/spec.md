# web-static-assets Specification

## Purpose

Describes how `openonyx serve` serves the embedded PWA assets (chat and graph pages, scripts, styles, manifest, icons). Baseline written from `open-onyx/src/web.rs` at add4345 (v0.2.0).

## Requirements

### Requirement: Embedded assets

The system SHALL serve the PWA assets from bytes embedded in the binary at build time; no file is read from disk to serve them.

#### Scenario: Assets without a web directory

- **GIVEN** the `openonyx` binary run from a directory without `open-onyx/web/`
- **WHEN** a client requests `/app.js`
- **THEN** the server answers 200 with the embedded script

### Requirement: Exact content types for scripts

The system SHALL serve `/app.js` and `/graph.js` with `Content-Type: application/javascript; charset=utf-8`.

#### Scenario: Graph script content type

- **WHEN** a client requests `/graph.js`
- **THEN** the response has status 200 and `Content-Type: application/javascript; charset=utf-8`

### Requirement: Public static routes

The system SHALL serve `/`, `/index.html`, `/styles.css`, `/app.js`, `/graph`, `/graph.html`, `/graph.js`, `/graph.css`, `/manifest.webmanifest`, `/icon.svg`, `/logo.jpg`, `/favicon.ico` and `/api/v1/health` without authentication; any other path requires authentication.

#### Scenario: Unknown static path

- **WHEN** an unauthenticated client requests `/graph-unknown.js`
- **THEN** no embedded asset is returned

### Requirement: Strict CSP with Trusted Types

The system SHALL send on every page response a Content-Security-Policy with `script-src 'self'` and `require-trusted-types-for 'script'`.

#### Scenario: Graph page CSP

- **WHEN** a client requests `/graph`
- **THEN** the CSP header contains `script-src 'self'` and `require-trusted-types-for 'script'`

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

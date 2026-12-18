## Why

The chat's SSE watchdog (`app.js:433`) runs as a recurring `setInterval`, which the project rules and the `performance` guide advise against, and the owner's rule is that refresh is SSE-only with no polling.

## What Changes

- Replace the `setInterval` watchdog (5 s tick, 20 s limit, `app.js:431-445`) with a one-shot `setTimeout` (20 s) re-armed on every `ping` or event; when it fires, the connection is treated as lost and reconnected.
- The connection pill and announcements follow `add-announce-queue`.
- No periodic network requests are made while idle.

## Impact

- Capability: `chat-connection` (new).
- Files: `open-onyx/web/app.js`.
- Depends on: `add-announce-queue` (connection announcements).
- Blocks: none.
- Server contract: none to change. The chat stream already sends a named `event: ping` every 5 s when idle (`web.rs:3066-3075`, frame `:3086`; wait step 500 ms at `:3029`), so a 20 s window tolerates three missed pings.
- Source: SDD-P rev 4 §16 P-U9 (decision D-P5), P-AC-17, P-AC-26.
- Design mocks: none (non-visual); see [collapsed desktop mock](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) for the connection pill.

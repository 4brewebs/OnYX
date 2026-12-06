## Why

The graph stream reconnects badly today: it ignores the server's keepalive rhythm, hammers on failure, and reads the whole topology on every frame. A viewer that people leave open must recover quietly, tell the user the truth, and never poll.

## What Changes

- Event-driven lifecycle: one-shot `deadline` timer (45 s = 3 x the 15 s ping) re-armed by each `ping` or `topology`; no `setInterval`.
- Backoff 1, 2, 4 ... 30 s with ±20% jitter; one probe request after an error to detect 401; detection of the subscriber cap after three fast failures.
- Close on `pagehide` and when hidden; reconnect on visible and `online`.
- Frame coalescing and identical-frame skipping; milestones come from the stream (`event: milestones`) with a single fetch fallback.
- Validated frames only; unknown events ignored.
- Connection announcements via `#gb-sr-status`.

## Impact

- Capability: `graph-stream-client` (new; the baseline server capability `graph-stream` belongs to the server architect and is not modified here).
- Files: `open-onyx/web/graph.js`.
- Depends on (front): `add-graph-layout-model`, `add-graph-inspector-shared`.
- Depends on (server contracts, owned by `harden-graph-sse-stream`): R-G6 (no identical frames), R-G7 (`retry: 3000` after the 200 headers; the 429 body gets `retry_after`), R-G8 (`event: milestones` on connect and on change), R-G10 (the graph stream never emits `workspace`). `add-workspace-sse-event` asserts R-G10 too, but it is not a dependency of this change. Depends on `add-graph-topology-fields` for R-G9 (frame <= 512 KiB, report-only test).
- Facts at `add4345` (verified): keepalive every 15 s (`GRAPH_SSE_KEEPALIVE_SECS`, `web.rs:57`, wait at `:3149`); at most 4 subscribers; today's 429 already sends `Retry-After: 5` with a plain `{"error": msg}` body (`web.rs:3104-3117`), which R-G7 changes to `Retry-After: 3` plus a JSON body with `retry_after`. The chat stream is a different handler (`handle_sse_stream`, keepalive 5 s).
- Blocks: `add-graph-live-render-budget`.
- Source: SDD-G rev 4 §14 (G-AC-11 stream parts, 12, 13, 23). Unit G-U9.
- Design mocks: none (non-visual); see [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) for the header status.

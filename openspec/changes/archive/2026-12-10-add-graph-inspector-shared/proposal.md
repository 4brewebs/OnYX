## Why

Today the Inspector is rebuilt on every frame: selected text and scroll are lost, and a slow detail request can paint a stale answer. All three views need one Inspector with its own render state, cancellable requests, a mobile sheet, and an honest scrubber and rewind flow.

## What Changes

- One Inspector (`#gb-inspector` aside on wide containers, modal `#gb-insp-sheet` on narrow ones) with a signature that changes only on selection, detail arrival, host change or neighbour change; never by frame, scroll or zoom.
- Detail fetch with `AbortController` plus `AbortSignal.timeout(5000)` and a generation counter; paired events request both ids in parallel.
- A selection that disappears keeps its last detail with a "not in the current timeline" notice.
- Scrubber: historical mode via slider `change`, milestone header or "View at this tick"; "● LIVE" returns; Rewind and Fork use `#gb-confirm` (a `<dialog>`, Cancel autofocused) instead of `window.confirm`.
- A fixed note: "Viewing a milestone does not move the session cursor."

## Impact

- Capability: `graph-inspector` (new).
- Files: `open-onyx/web/graph.html`, `open-onyx/web/graph.js`, `open-onyx/web/graph.css`.
- Depends on: `add-graph-lanes-grid`, `add-graph-layout-model`.
- Blocks: `add-graph-inspector-neighbors`, `add-graph-list-view`, `add-graph-classic-module`, `add-graph-view-switcher`, `update-graph-sse-reconnect`.
- Server contract used (existing, unchanged): `GET /api/v1/graph/concept/{id}[?tick=N]`, `GET /api/v1/graph/tick/{n}`, `GET /api/v1/graph/milestones`, command tunnel `/api/v1/command`.
- Source: SDD-G rev 4 §11.1 to §11.5 (G-AC-06, 07, 14, 15). Units G-U6, G-U10.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) (Inspector side), [07 mobile graph](../../../design/add-graph-lanes-grid/07-movil-grafo.png) (sheet).

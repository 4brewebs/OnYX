Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [07](../../../design/add-graph-lanes-grid/07-movil-grafo.png).

## Decisions

- **Zone signatures.** Header `connected, viewedTick, mode, degraded`; shelf `modelVersion, filter`; grid `modelVersion, zoom, expandedRuns.version, filter, window`; Inspector `selKey, detailGen, inspectorHost, neighborSig`; scrubber `liveTick, viewedTick, milestones.length, cmdBusy, mode`.
- **Detail request.** `fetch('/api/v1/graph/concept/${id}'+(hist?`?tick=${viewedTick}`:''), { credentials:'same-origin', signal: AbortSignal.any([ctrl.signal, AbortSignal.timeout(5000)]) })`; fallback without `AbortSignal.any`: `ctrl.signal` plus a `setTimeout` abort at 5 s (guide `js`). `detailGen` (as `graph.js:641`) drops late answers. One retry on 503 with `Retry-After` (`:654-661`); 404 shows "Not found at this tick".
- **Host.** `@container gb-main`: >= 48rem a 22rem aside, always visible with a help message; < 48rem `#gb-insp-body` moves into a closed `<dialog id="gb-insp-sheet">` then `showModal()` (inert grid, focus to `#gb-sheet-close`, focus back to the selected cell). Host change via `matchMedia('(max-width: 47.99rem)')` `change`, never `resize`; the sheet is closed before the move (guide `persistent-top-layer-ui`). Mobile opens only on a user gesture.
- **Modes.** `live` from SSE; `historical` from `/graph/tick/{n}` (milestones only, exact). The stream keeps updating `liveTopology`/`liveTick` without touching the grid.
- **Rewind/Fork.** `#gb-confirm` with `<form method="dialog">`, Cancel `autofocus`; texts as today (`graph.js:773-795`); `409` shown as today. On success announce "Command queued: /rewind N."; on a rebuilding frame announce "Timeline changed: rewound to t{n}.", return to live, mark selection stale if gone.
- **No On disk content** in the Inspector (it lives in the chat).
- **Guides.** `dialog`, `navigation-drawer`, `prevent-page-scroll-under-modal-dialog`, `js`, `accessibility`.

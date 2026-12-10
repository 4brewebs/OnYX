## Why

Sessions can reach thousands of memories. The Lanes view must stay responsive on a phone with a throttled CPU, keep the DOM small, never lose keyboard focus when cells unmount, and never freeze the page during a rebuild.

## What Changes

- Horizontal render window (active when columns > 200 or cells > 1200) with overscan of one viewport, focused and selected cells always mounted, correct `aria-colindex`/`aria-colcount`.
- Budgets measured in Chrome: frame processing, full rebuild, event duration (INP-like), long animation frames while scrolling, DOM size.
- Long rebuilds are sliced with `scheduler.yield()` (fallback `setTimeout(0)`) and shown with `aria-busy="true"`.
- No `content-visibility` on the rows; layout reads before writes.

## Impact

- Capability: `graph-performance` (new).
- Files: `open-onyx/web/graph.js`, `open-onyx/web/graph.css`.
- Depends on: `add-graph-lanes-grid`, `update-graph-sse-reconnect`, `add-graph-layout-model`.
- Depends on (server contract, `add-graph-topology-fields`): R-G9 (report-only test of a 2000-memory frame, fails only above 512 KiB). If it fails, the server architect opens a decision (cap or deltas) before this change is merged.
- Blocks: none.
- Source: SDD-G rev 4 §13 (G-AC-09, 20). Unit G-U8.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

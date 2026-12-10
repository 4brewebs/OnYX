## Why

Sessions range from a dozen events to thousands. One density does not fit all. Three discrete semantic zoom levels keep the timeline readable on a phone and detailed on a desk, without scaling pixels.

## What Changes

- Three levels: Z1 "Overview", Z2 "Runs" (default on desktop), Z3 "Detail"; Z1 is the default on mobile when no preference is stored (decision D-G2 = A).
- Toolbar buttons `#gb-zoom-out`, `#gb-zoom-level` (text, not live), `#gb-zoom-in`; Ctrl/Cmd+wheel and two-pointer pinch change level; plain wheel scrolls natively.
- Anchor column stays under the pointer or focused cell; no layout animation.
- The level persists in `onyx.graph.v1.zoom`.

## Impact

- Capability: `graph-zoom` (new).
- Files: `open-onyx/web/graph.js`, `open-onyx/web/graph.css`, `open-onyx/web/graph.html`.
- Depends on: `add-graph-lanes-grid`, `add-graph-run-grouping`.
- Blocks: `add-graph-view-switcher` (the switcher disables zoom in List and Classic).
- Server contract: none.
- Source: SDD-G rev 4 §7, §12, §16 (G-AC-05, 16). Unit G-U7.
- Design mocks: [04 lanes (Z2)](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [07 mobile graph (Z1)](../../../design/add-graph-lanes-grid/07-movil-grafo.png).

## Why

The current graph is one SVG column-flow that is hard to read once a session has hundreds of memories. The owner wants a 2D timeline like a DAW or video editor, as the default view, readable without colour and fully operable by keyboard and screen reader.

## What Changes

- Lanes view (default): a `role="grid"` timeline with lanes `llm`, `calls` and `unplaced` (sub-lanes per agent), cell states told apart by border shape, glyph and text.
- A concept shelf (agents, tools, files, other) with `<details>` closed by default and toggle-button filters.
- Roving-focus keyboard model, one Tab stop, screen-reader semantics with `aria-rowcount`/`aria-colcount`.
- Mobile 360x740 layout with horizontal finger scroll.
- Separate render state per zone (no repaint of the whole graph per frame).
- No SVG in this mode.

## Impact

- Capability: `graph-lanes` (new).
- Files: `open-onyx/web/graph.html`, `open-onyx/web/graph.js`, `open-onyx/web/graph.css`.
- Depends on (front): `add-graph-layout-model`, `add-ui-state-storage`, `add-front-test-fixtures`.
- Depends on (server contracts): R-G1..R-G5 (model fields) from `add-graph-topology-fields`; R-G10 (the graph stream never emits `workspace`) from `harden-graph-sse-stream` and `add-workspace-sse-event`.
- Blocks: `add-graph-run-grouping`, `add-graph-zoom-levels`, `add-graph-inspector-shared`, `add-graph-live-render-budget`, `add-graph-view-switcher`, `add-graph-list-view`.
- Replaces skeleton: `graph-lanes` (together with `add-graph-run-grouping`, `add-graph-zoom-levels`, `add-graph-inspector-shared`, `add-graph-inspector-neighbors`, `update-graph-sse-reconnect`, `add-graph-live-render-budget`, `add-graph-layout-model`).
- Source: SDD-G rev 4 §4, §8, §9.1 to 9.3, §10, §12 (G-AC-01, 02, 04, 08, 10, 11, 16, 17, 18, 19, 21). Units G-U4, G-U5, G-U11.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [07 mobile graph](../../../design/add-graph-lanes-grid/07-movil-grafo.png), [08 protanopia](../../../design/add-graph-lanes-grid/08-grafo-protanopia.png) (design mocks, not the final UI).

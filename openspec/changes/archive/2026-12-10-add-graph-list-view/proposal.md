## Why

Some users read better with a plain, linear list than a 2D grid, and screen-reader users get the most direct structure from native lists. The list is a second presentation of the same model, not a replacement of the grid.

## What Changes

- List view: `<section>` plus `<h3>` per (lane, agent), `<ol>` of events by tick and sequence, runs as native `<details>`, the selected item with `aria-current="true"`.
- A keyboard model with one Tab stop and roving focus (arrows, Home/End, PageUp/PageDown, Left/Right for runs, Escape).
- Render window from 200 visible items.
- Zoom buttons are disabled (not hidden) in this view; detail is always Z3.

## Impact

- Capability: `graph-list` (new).
- Files: `open-onyx/web/graph.js`, `open-onyx/web/graph.css`, `open-onyx/web/graph-layout.js` (`listModel`), `open-onyx/web/graph.html`.
- Depends on: `add-graph-layout-model`, `add-graph-lanes-grid`, `add-graph-run-grouping`, `add-graph-inspector-shared`.
- Blocks: `add-graph-view-switcher` (activates the mode).
- Server contract: none beyond R-G1..R-G5 (via the model; `add-graph-topology-fields`).
- Replaces skeleton: `graph-list-view`.
- Source: SDD-G rev 4 §8.4.2, §9.4 (G-AC-22). Part of unit G-U13.
- Design mocks: [09 list view](../../../design/add-graph-list-view/09-grafo-lista.png) (design mock, not the final UI).

## Why

Selecting a node tells you what it is, not what it connects to. The owner asked for a neighbour view (distance 1) in the Inspector in 0.2.1, as an accessible grouped list rather than a mini diagram.

## What Changes

- `#gb-neighbors` in the Inspector: groups by direction and relation (`agent.has_memory · outgoing`, `agent.has_memory · incoming`, `paired`, ...), each item a button; the first 8 items per group with a "Show N more" button.
- Activating a neighbour selects it in every view, scrolls to it, moves focus to `#gb-neighbors-center` and announces "Selected: {name}".
- Computed on the client from `edges[]` of topology v1; no new server field.

## Impact

- Capability: `graph-neighbors` (new).
- Files: `open-onyx/web/graph.js`, `open-onyx/web/graph.css`, `open-onyx/web/graph-layout.js` (`neighbors`, from `add-graph-layout-model`).
- Depends on: `add-graph-inspector-shared`, `add-graph-layout-model`.
- Depends on (server contract; baseline capability `graph-topology`, extended by `add-graph-topology-fields`): the `edges[]` array of `onyx.graph.topology.v1` (complete, deduplicated, sorted; `graph_proj.rs:69-70`, `:105-110`, `:150-178`), and R-G4 (`mem_agent`) for owners. No R-G11 is needed.
- Blocks: none.
- Decision: D-G5 = B (radius 1 in 0.2.1), owner-confirmed.
- Source: SDD-G rev 4 §11.6 (G-AC-24). Unit G-U14.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) (Inspector area).

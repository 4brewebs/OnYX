## Why

The new graph views (lanes, list, classic frame) need one shared, testable data model derived from the topology frame: events per lane and agent, call-to-reply pairing, an ordinal time axis, and a neighbour query. As pure functions in their own file they can be verified without a DOM, in Chrome headless level H.

## What Changes

- New asset `open-onyx/web/graph-layout.js` (classic script, pure functions on `globalThis.OnyxGraphLayout`): `buildModel`, `pairCalls`, `axis`, `listModel`, `neighbors`.
- Incremental append when a frame is a superset of the previous one; full rebuild otherwise (rewind, fork, pruning, history).
- Reads the additive topology fields as defined by the server contracts; no fallbacks for older servers (client and server ship in one binary).
- Defensive validation of `schema === onyx.graph.topology.v1`; sanitising of labels (control and bidi characters).

## Impact

- Capability: `graph-model` (new).
- Files: `open-onyx/web/graph-layout.js` (stub created by `serve-graph-layout-asset`; filled here).
- Depends on (server contracts, owned by `add-graph-topology-fields`): R-G1 (`mem_kind`), R-G2 (`mem_seq`, `mem_tick` on all memories), R-G3 (`mem_tool`), R-G4 (`mem_agent`), R-G5 (`is_root`). Topology `edges[]` of `onyx.graph.topology.v1` (`graph_proj.rs:55-124`, `:150-178`).
- Depends on (server, route): **`serve-graph-layout-asset`** creates the stub `open-onyx/web/graph-layout.js`, the embed, the route, the MIME and the static `<script>` tag in `graph.html`, with its tests. This change only fills the stub and does not touch `web.rs`.
- Depends on (front): `add-front-test-fixtures`.
- Blocks: `add-graph-lanes-grid`, `add-graph-run-grouping`, `add-graph-list-view`, `add-graph-inspector-neighbors`, `update-graph-sse-reconnect`.
- Source: SDD-G rev 4 §5, §8.4.2 (`listModel`), §11.6 (`neighbors`), §15. Unit G-U3, part of G-U14.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) (the model feeds this view).

## Why

Agents repeat the same tool dozens of times. Drawing every call hides the interesting events (errors, denials, approvals). Long uniform runs must collapse into one readable cell without ever hiding something that needs attention or a rewind target.

## What Changes

- Runs of K = 5 or more consecutive events in the same row with the same run key collapse into one group cell ("12 × fs_read", "5 messages" with a tick range).
- `error`, `denied`, `waiting`, `running` and `orphan` cells never group and always break a run; a milestone inside the span breaks the run; the selected cell is never hidden.
- Expand and collapse with scroll anchoring and defined focus rules; expansion state is in memory only.

## Impact

- Capability: `graph-grouping` (new).
- Files: `open-onyx/web/graph-layout.js` (grouping function), `open-onyx/web/graph.js`, `open-onyx/web/graph.css`.
- Depends on: `add-graph-layout-model`, `add-graph-lanes-grid`.
- Depends on (server contracts, `add-graph-topology-fields`): R-G3 (`mem_tool`, for the run key), R-G1, R-G2.
- Blocks: `add-graph-zoom-levels`, `add-graph-list-view`.
- Decision: D-G1 = C (K = 5), owner-confirmed.
- Source: SDD-G rev 4 §6 (G-AC-03). Part of units G-U3 and G-U4.
- Design mocks: [04 lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

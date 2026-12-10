## Why

The PWA keeps no durable record of which panels the user opened, and the graph viewer will need to remember its view mode. Both need one shared `localStorage` record that neither page can corrupt when it writes its own part. Without a read-modify-write rule, the chat saving a panel would erase the graph's `graphView`, and a corrupt value would break first paint.

## What Changes

- Add the `onyx.ui.v1` record (`{v, sidebar, panels{...}, graphView?}`) with defaults, validation, and read-modify-write semantics.
- Define a single reader at startup (before the first render) and writers that run only on user decisions.
- Preserve unknown keys and a valid `graphView` on every write. Never touch `onyx_theme`, `onyx_trace_mode`, `onyx_motion_paused`.
- No server change.

## Impact

- Capability: `ui-state` (new).
- Files: `open-onyx/web/app.js` (storage helpers), `open-onyx/web/graph.js` (reads/writes `graphView` only).
- Depends on: nothing.
- Blocks: `add-collapsible-side-panels`, `add-mobile-panels-drawer`, `add-graph-view-switcher`.
- Source: SDD-P rev 4 §5 (P-AC-06, P-AC-07), SDD-G rev 4 §16. Unit P-U3 (storage part).
- Design mocks: none specific to storage; see [add-collapsible-side-panels mocks](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png).

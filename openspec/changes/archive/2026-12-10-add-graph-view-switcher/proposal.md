## Why

The owner does not want the current graph destroyed. His words: "no destruimos el actual, solo lo dejamos en otro lugar y por defecto usamos este 2D tipo DAW o Video editor". The viewer needs a control to switch among three presentations of the same graph: Lanes (default), List and Classic (the v0.2.0 SVG).

## What Changes

- A group of three toggle buttons `#gb-view-lanes`, `#gb-view-list`, `#gb-view-classic` with mutually exclusive `aria-pressed` (not a `tablist`).
- The mode is stored in `onyx.ui.v1.graphView`; first visit is `lanes` at every width.
- Only the active mode is in the DOM (the others are destroyed, not hidden). The shared model, selection, viewed tick, stream, Inspector and scrubber are not touched by a switch.
- Focus and announcements on switch ("Lanes view", "List view", "Classic view").

## Impact

- Capability: `graph-views` (new).
- Files: `open-onyx/web/graph.html`, `open-onyx/web/graph.js`, `open-onyx/web/graph.css`.
- Depends on: `add-ui-state-storage`, `add-graph-lanes-grid`, `add-graph-list-view`, `add-graph-classic-module`, `add-graph-zoom-levels`, `add-graph-inspector-shared`.
- Blocks: none.
- Replaces skeletons: `graph-classic-mode` (switcher part) and `graph-list-view` (switcher part).
- Source: SDD-G rev 4 §8.4, §9.3 (switch announcements), §16 (G-AC-22, 25). Unit G-U13.
- Design mocks: [05 before and after](../../../design/add-graph-view-switcher/05-grafo-antes-despues.png) (v0.2.0 capture versus the design mock of Lanes; not the final UI).

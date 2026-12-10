## Why

The v0.2.0 SVG graph must survive, as the owner asked, but its layout and drawing code must not be mixed with the new grid code. Moving it into its own module keeps every feature of the old view while letting the shared chrome (Inspector, scrubber, stream) be written once.

## What Changes

- The v0.2.0 SVG code (`layoutDesktop`, `layoutMobile`, `groupTurns`, `drawCard`, `edgeGeometry`, pan, wheel/pinch zoom, HUD, fit; `graph.js:95-371` and `:682-751` at `add4345`) moves to `open-onyx/web/graph-classic.js` without behaviour change. Nothing is deleted.
- API on `globalThis.OnyxGraphClassic`: `mount(stageEl, api)` and `unmount()`; `api` gives `getTopology()`, `getSelection()`, `setSelection(id)`, `subscribe(fn)`.
- Loaded by the static script tag that `serve-graph-classic-asset` adds (no dynamic injection from the front).
- Classic stops owning an Inspector, scrubber and stream: it uses the shared ones and no longer repaints the Inspector per frame.
- SVG rules in `graph.css` stay.

## Impact

- Capability: `graph-classic` (new).
- Files: `open-onyx/web/graph-classic.js` (stub created by `serve-graph-classic-asset`; filled here), `open-onyx/web/graph.js`, `open-onyx/web/graph.html` (stage host only), `open-onyx/web/graph.css` (kept).
- Depends on (front): `add-graph-inspector-shared`, `add-graph-lanes-grid` (shared chrome), `add-front-test-fixtures`.
- Depends on (server, owned by the server architect; contract name: route `/graph-classic.js`): **`serve-graph-classic-asset`**. It creates the stub `open-onyx/web/graph-classic.js`, the `include_str!`, the route (both route lists of `web.rs`), the `Content-Type` (`application/javascript; charset=utf-8`, same as `/graph.js`), the static `<script src="/graph-classic.js" defer>` tag in `graph.html` and the server tests. This change only fills the stub with behaviour and does not touch `web.rs`, route lists, MIME or server tests.
- Depends on (server, other): none.
- Blocks: `add-graph-view-switcher`.
- Replaces skeleton: `graph-classic-mode` (module part).
- Source: SDD-G rev 4 §8.4.3, G-U12, G-U15 (G-AC-25), SDD-G revision 5.
- Design mocks: [05 before and after](../../../design/add-graph-view-switcher/05-grafo-antes-despues.png) (the "before" half is a real v0.2.0 capture).

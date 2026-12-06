## 1. Move

- [ ] 1.1 `open-onyx/web/graph-classic.js` (stub created by `serve-graph-classic-asset`): move `layoutDesktop`, `layoutMobile`, `groupTurns`, `drawCard`, `edgeGeometry`, pointer handlers (`graph.js:95-371`, `:682-751`) behind `OnyxGraphClassic.mount/unmount`; keep the viewport `{x,y,scale}` and `fitted` inside the module.
- [ ] 1.2 `open-onyx/web/graph.js`: remove the moved code, keep shared chrome; `setState` no longer calls `renderInspector`/`renderSvgCanvas` per frame.
- [ ] 1.3 `open-onyx/web/graph.html`: `#gb-stage` host element for the SVG (the script tag and the route belong to `serve-graph-classic-asset`).
- [ ] 1.4 `open-onyx/web/graph.css`: keep every SVG rule (`.gb-svg`, `.gb-edge`, cards, HUD); delete none.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level H: golden test of `layoutDesktop`/`layoutMobile` against fixture F-classic versus values recorded from `graph.js` at `add4345`.
- [ ] 2.2 Level C: G-AC-25 on E (1440x900) and M (360x740, Classic breakpoint 767 px): columns and labels, pan and wheel, fit once, selection and Inspector, switch continuity.

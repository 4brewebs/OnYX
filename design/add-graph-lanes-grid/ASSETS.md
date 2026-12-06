# Assets of `add-graph-lanes-grid`

OpenSpec change: `openspec/changes/add-graph-lanes-grid/` (repo root). Base commit of the code the mocks were designed against: `add4345`. Date: 2026-12-06.

These images are **design mocks** (except where a row says REAL): they show the intended UI, not the final implementation. Source and regeneration: [`_mock-src/pwa-0.2.1/`](../_mock-src/pwa-0.2.1/ASSETS.md) (`shoot.js`).

| File | Shows | Mock or real | Source (in `_mock-src/pwa-0.2.1/`) | Requirements | Serves OpenSpec changes | Base | Date | Size | sha256 |
|---|---|---|---|---|---|---|---|---|---|
| `04-grafo-carriles.png` | Graph Lanes view on desktop: lanes llm and calls per agent, run groups, state shapes, shelf, Inspector. | mock | `graph.html, 1440x900 @2x` | G-U3, G-U4, G-U5, G-U6, G-U7; G-AC-01, 02, 03, 04, 10 | add-graph-lanes-grid (also referenced by add-graph-layout-model, add-graph-run-grouping, add-graph-zoom-levels, add-graph-inspector-shared, add-graph-inspector-neighbors, add-graph-live-render-budget, update-graph-sse-reconnect, add-front-test-fixtures) | `add4345` | 2026-12-06 | 381102 B (372.2 KiB) | `c2d959f1a29b1ed905ec3c5ba6f35853d8b481300cd4f173f0f82a56492c57f0` |
| `07-movil-grafo.png` | Graph Lanes view on a phone at zoom Z1 (Overview) with the finger-scroll grid. | mock | `graph.html?mobile=1, 360x740 @3x touch` | G-U4, G-U7; G-AC-05, 16 | add-graph-lanes-grid (also referenced by add-graph-zoom-levels and add-graph-inspector-shared) | `add4345` | 2026-12-06 | 185226 B (180.9 KiB) | `df1b55c53a01370fb16ef035821c0ee2a1e1ab1b04ca1e62793677eeee305410` |
| `08-grafo-protanopia.png` | The seven call-cell states as seen with protanopia, told apart by border shape, glyph and text. | mock (protanopia simulated by an SVG feColorMatrix filter, Machado 2009 severity 1.0; not a Chrome emulation capture) | `graph.html?protan=1, 1440x900 @2x` | G-U4; G-AC-17 | add-graph-lanes-grid | `add4345` | 2026-12-06 | 387525 B (378.4 KiB) | `b82aab53f9fd7d947f5602e499558442397938e16bd04b190b4c1d1d324978f6` |

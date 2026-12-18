# Assets of `add-graph-lanes-grid`

OpenSpec change: `openspec/changes/add-graph-lanes-grid/` (repo root). Base commit of the code the mocks were designed against: `add4345`. Date: 2026-12-06.

These images are **design mocks** (except where a row says REAL): they show the intended UI, not the final implementation. Source and regeneration: [`_mock-src/pwa-0.2.1/`](../_mock-src/pwa-0.2.1/ASSETS.md) (`shoot.js`).

| File | Shows | Mock or real | Source (in `_mock-src/pwa-0.2.1/`) | Requirements | Serves OpenSpec changes | Base | Date | Size | sha256 |
|---|---|---|---|---|---|---|---|---|---|
| `04-grafo-carriles.png` | Graph Lanes view on desktop: lanes llm and calls per agent, run groups, state shapes, shelf, Inspector. | mock | `graph.html, 1440x900 @2x` | G-U3, G-U4, G-U5, G-U6, G-U7; G-AC-01, 02, 03, 04, 10; visual-polish | add-graph-lanes-grid, polish-pwa-visual-design (also referenced by add-graph-layout-model, add-graph-run-grouping, add-graph-zoom-levels, add-graph-inspector-shared, add-graph-inspector-neighbors, add-graph-live-render-budget, update-graph-sse-reconnect, add-front-test-fixtures) | `add4345` | 2026-12-08 | 360399 B (352.0 KiB) | `8d47086e7e0ae19a719147bc931ec2907f6ece0bf6b0667ba6807357483ca486` |
| `07-movil-grafo.png` | Graph Lanes view on a phone at zoom Z1 (Overview) with the finger-scroll grid. | mock | `graph.html?mobile=1, 360x740 @3x touch` | G-U4, G-U7; G-AC-05, 16 | add-graph-lanes-grid (also referenced by add-graph-zoom-levels and add-graph-inspector-shared) | `add4345` | 2026-12-08 | 194009 B (189.5 KiB) | `0d7172caab31eb871ee02116d1b535f5300e346473ce6312da573b5d4279ae02` |
| `08-grafo-protanopia.png` | The seven call-cell states as seen with protanopia, told apart by border shape, glyph and text. | mock (protanopia simulated by an SVG feColorMatrix filter, Machado 2009 severity 1.0; not a Chrome emulation capture) | `graph.html?protan=1, 1440x900 @2x` | G-U4; G-AC-17; visual-polish | add-graph-lanes-grid, polish-pwa-visual-design | `add4345` | 2026-12-08 | 388168 B (379.1 KiB) | `ae58e745caabf2b85277872b62805468d38c3301c08c97edb64d01ad8152c79e` |

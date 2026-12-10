## 1. Logic and style

- [x] 1.1 `open-onyx/web/graph.html`: `#gb-zoom-out`, `#gb-zoom-level`, `#gb-zoom-in` inside the toolbar group.
- [x] 1.2 `open-onyx/web/graph.css`: `--col-w` per level, cell detail rules per level.
- [x] 1.3 `open-onyx/web/graph.js`: level state, wheel/pinch accumulation, anchor correction, persistence in `onyx.graph.v1.zoom` with validation, remove the unconditional `preventDefault` in Lanes only.
- [x] 1.4 `open-onyx/web/graph.js`: default level by viewport when no preference: Z2 for >= 60rem, Z1 below.

## 2. Tests (Chrome headless)

- [x] 2.1 Level C: G-AC-05 (levels, anchor within 2 px, reload persistence) on E; G-AC-16 pinch on M (360x740) with touch emulation.

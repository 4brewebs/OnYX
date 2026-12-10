## 1. Markup and logic

- [x] 1.1 `open-onyx/web/graph.html`: the three toggle buttons inside `role="group" aria-label="View"` in the toolbar.
- [x] 1.2 `open-onyx/web/graph.js`: `view` state, read/write `onyx.ui.v1.graphView` through read-modify-write, validation (invalid means `lanes`).
- [x] 1.3 `open-onyx/web/graph.js`: mount/unmount per mode (`#gb-grid`, `#gb-list`, `OnyxGraphClassic`); exactly one of `#gb-grid`, `#gb-list`, `#gb-svg` in the DOM.
- [x] 1.4 `open-onyx/web/graph.js`: focus rules and announcements per switch; disable zoom controls in List and Classic; hide the shelf in Classic.
- [x] 1.5 `open-onyx/web/graph.css`: toggle button states with border and text (not colour only).

## 2. Tests (Chrome headless)

- [x] 2.1 Level C: G-AC-22 (switch parts), G-AC-25 (switch parts) on E and M (360x740); selection and `viewedTick` continuity.

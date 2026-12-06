## 1. Markup and style

- [ ] 1.1 `open-onyx/web/graph.html`: header (no `aria-live`), `#gb-sr-status`, `#gb-degraded-warn`, shelf section with four `<details class="gb-shelf-cat">`, toolbar, `#gb-grid`.
- [ ] 1.2 `open-onyx/web/graph.css`: grid layout with CSS custom properties, state borders, glyph spacing, contrast tokens, forced-colors rules, `prefers-reduced-motion` rules, 360 px layout.

## 2. Logic

- [ ] 2.1 `open-onyx/web/graph.js`: render lanes from `OnyxGraphLayout` model; per-zone signatures; no per-frame inspector repaint.
- [ ] 2.2 `open-onyx/web/graph.js`: shelf chips as `<button aria-pressed>`, single active filter, "Filter: tool ✕" summary text, `data-dim` plus "(filtered)" in the region's accessible name.
- [ ] 2.3 `open-onyx/web/graph.js`: roving-focus keyboard model, `aria-*` semantics, announcements via `#gb-sr-status` with the event table and literals of `openspec/changes/add-graph-lanes-grid/announcements.md`.
- [ ] 2.4 `open-onyx/web/graph.js`: mobile touch scroll; initial scroll to the most recent column only on the first frame.

## 3. Tests (Chrome headless)

- [ ] 3.1 Level C: G-AC-01, 02, 04, 08, 10, 11, 16, 17, 18, 19, 21 on E (1440x900) and M (360x740); AX tree via `Accessibility.getFullAXTree`; protanopia, achromatopsia and forced-colors captures.

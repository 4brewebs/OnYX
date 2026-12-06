## 1. Logic

- [ ] 1.1 `open-onyx/web/graph-layout.js`: `runs()` with K = 5, break states, milestone cut, selected-cell exclusion; `runKey()`.
- [ ] 1.2 `open-onyx/web/graph.js`: group cell render, expand/collapse with scroll anchor, `expandedRuns` map, focus rules, announcements.
- [ ] 1.3 `open-onyx/web/graph.css`: stacked-tab border, "×N" suffix style, forced-colors border.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level H: table test of G-AC-03 (4 stays loose, 5 groups, 12 groups, 7+error+4, milestone cut).
- [ ] 2.2 Level C: expand/collapse keeps the first cell's x within 2 px; focus and announcements; E and M (360x740).

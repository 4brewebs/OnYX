## 1. Logic and style

- [ ] 1.1 `open-onyx/web/graph.js`: render `#gb-neighbors` below the detail; groups, 8-item cap, "Show M more" per group, expanded-group set in memory.
- [ ] 1.2 `open-onyx/web/graph.js`: activation sets shared `selectedKey`, scrolls (`scrollIntoView({block:'nearest',inline:'nearest'})`), updates roving tabindex, focuses `#gb-neighbors-center`, announces "Selected: {name}".
- [ ] 1.3 `open-onyx/web/graph.css`: group and item layout; direction in text; forced-colors borders; 44 px targets on M.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level H: `neighbors()` tables on F2 (root agent, memory, paired call, 20-neighbour group).
- [ ] 2.2 Level C: G-AC-24 on E (1440x900) and M (360x740): grouping, "Show 12 more", cross-view selection, 0 mutations over 30 frames, protanopia and forced colors.

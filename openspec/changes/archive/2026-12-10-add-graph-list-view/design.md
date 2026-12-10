Design mocks: [09](../../../design/add-graph-list-view/09-grafo-lista.png).

## Decisions

- **Semantics: list, not table or second grid** (guide `html`: native list elements). Structure: `section#gb-list > h2.sr-only` then `section.gb-list-lane > h3 + ol > li > button[data-key]` or `li > details.gb-list-run > summary + ol`.
- **Selected item** has `aria-current="true"` on the button (not `aria-selected`, which belongs to grid, tabs and tables).
- **Runs** are non-exclusive `<details>` (guide `accordion`), summary without headings or controls; toggling updates `expandedRuns`.
- **Keyboard.** The model, including the key table, is in `openspec/changes/add-graph-list-view/keyboard.md`. Geometry is read on each key press (guide `spatial-navigation`: "Do not cache these rects globally"). No single-letter shortcuts; modifier and form-control keys are not intercepted.
- **Window.** From 200 visible items mount ±80 around the focused or selected item; `ol[start]` is set accordingly; find-in-page sees only the mounted items (decision D-G6; "Filter by text" is 0.2.2).
- **Same source** as Lanes: `listModel(...)` in `graph-layout.js`. Shared state: `selectedKey`, `viewedTick`, `mode`, `expandedRuns`, shelf filter.
- **Guides.** `html`, `accordion`, `accessibility`, `spatial-navigation`, `defer-rendering-heavy-content`.

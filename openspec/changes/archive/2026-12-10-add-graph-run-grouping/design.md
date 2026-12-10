Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

## Decisions

- **Run key.** `calls`: `mem_tool` if present else `'call'`; `llm`: `'say'`.
- **Pure function** `runs(rowEvents, milestoneTicks)` in `graph-layout.js`, unit-tested at level H with the table of G-AC-03.
- **Group cell.** Text "12 × fs_read" / "12 tool calls" / "5 messages", second line "t{first}–t{last}", shape: rectangle with a stack tab (`border-inline-end: 4px double`) plus the text suffix "×12". `aria-expanded="false"`; accessible name "12 tool calls fs_read, ticks 301 to 377, collapsed".
- **Columns.** A collapsed group spans from its first to its last anchor column (`grid-column: a / b+1`); intermediate ticks produce no columns. Expanded: all member ticks.
- **Anchoring.** Before mutating, measure `cell.getBoundingClientRect().left` against the scroller, then correct `scrollLeft` so the first cell keeps its x.
- **Focus.** On expand, focus the first member cell. On collapse (Inspector "Collapse group" or Escape on a member), focus returns to the group cell. Announce "Expanded: 12 tool calls." / "Collapsed." through `#gb-sr-status`.
- **State.** `expandedRuns` is a `Map` keyed `${row}:${firstKey}`, in memory, not persisted.
- **Guides.** `accessibility`, `spatial-navigation`, `color`.

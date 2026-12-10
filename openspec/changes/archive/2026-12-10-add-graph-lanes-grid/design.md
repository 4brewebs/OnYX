Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [07](../../../design/add-graph-lanes-grid/07-movil-grafo.png), [08](../../../design/add-graph-lanes-grid/08-grafo-protanopia.png).

## Decisions

- **DOM, not SVG/canvas** for Lanes and List: native buttons, text and focus; guide `accessibility` ("Don't attach keyboard handlers to native interactive elements"). `2d-panning` and `expose-canvas-content-to-browser-features` are volatile guides, not unlocked, their APIs not used.
- **Shapes (no colour dependence).** `llm` capsule (`border-radius: 999px`, solid 1.5px, glyph `❝`); `calls` rectangle (glyph `▶`); `unplaced` dotted rectangle (`?`). Call states: `ok` solid `✓ ok`; `dedup` solid plus dashed 3px bottom strip `≡ dedup t{n}`; `error` double 4px `✖ error`; `denied` dashed 2px `⊘ denied`; `running` dotted 2px `… running`; `waiting` solid 3px `‖ approval`; `orphan` dotted 1px `· no reply`. Fill colours (`*-soft`) are reinforcement; text uses `--gb-card-ink`.
- **Grid semantics.** `role="grid"` with `aria-rowcount` = rows + header, `aria-colcount` = columns + 1, `aria-colindex`/`aria-rowindex` everywhere (so "column 37 of 120" works under windowing). `rowheader` "Tool calls · #3 root", `columnheader` "t3077" or "milestone t3077, tag …". `aria-selected="true"` only on the selected gridcell.
- **Keyboard.** Roving tabindex, one Tab stop. Arrows move within a row or to the adjacent row (horizontal overlap first, then spatial-navigation distance); Home/End row ends; Ctrl+Home/End grid ends; PageUp/PageDown one viewport; Enter/Space native click; Escape collapses a group or clears selection. When there is no target the key is not `preventDefault`ed (native scroll). Rects are read on every key press, never cached (guide `spatial-navigation`). No single-letter shortcuts; modifier and form-control keys are not intercepted.
- **Zone signatures.** `setState` does not repaint everything. Each zone has a signature and is touched only when it changes:

  | Zone | Signature | Repaints on |
  |---|---|---|
  | Header | `connected, viewedTick, mode, degraded` | frame, connection or mode |
  | Shelf | `modelVersion, filter` | new model or filter change |
  | Grid | `modelVersion, zoom, expandedRuns.version, filter, window[a,b]` | model, zoom, expand, filter or scroll (only the cells that enter or leave the window) |
  | Inspector | `selKey, detailGen, inspectorHost, neighborSig` | only on selection change, detail arrival, host change, or when the selected item's neighbour list changes. Never on frame, scroll or zoom |
  | Scrubber | `liveTick, viewedTick, milestones.length, cmdBusy, mode` | those fields |

  If the selection ceases to exist (rewind or prune), the Inspector keeps the last detail with the notice "This item is not in the current timeline (t{tick})." The selection becomes "stale". Focus does not move.
- **Contrast.** Every required pair in `openspec/changes/add-graph-lanes-grid/contrast.md` holds in both themes; `--gb-ink-3` is never used as text on the dark card (`#18161c`).
- **Guides.** `spatial-navigation`, `accessibility`, `color`, `motion`, `toolbar`, `html`, `responsive-design`, `size-aware-styling`.

Design mocks: [05](../../../design/add-graph-view-switcher/05-grafo-antes-despues.png).

## Decisions

- **Not tabs.** Guide `tabs` reserves `tablist` for panels of different content; these are three presentations of one graph, so the control is a `role="group"` of toggle buttons inside the toolbar (guide `toolbar`).
- **Shared:** `selectedId/selectedKey`, `viewedTick`, `mode` (live/historical), SSE stream and reconnect, the single Inspector, scrubber (slider, LIVE, milestones, Rewind/Fork, `#gb-confirm`). **Not shared:** Lanes zoom versus Classic camera (`viewport {x,y,scale}`, HUD), `expandedRuns`, shelf filter, shelf visibility (hidden in Classic, which never had it).
- **Only the active mode is mounted** (saves cost; avoids duplicate Ctrl+F hits).
- **Focus.** Lanes/List: the selected item or the first; Classic: `#gb-svg` (`tabindex="0"`).
- **First visit** (no valid `graphView`): `lanes` at all widths; zoom default by viewport belongs to `add-graph-zoom-levels`. A viewport change never overrides a stored value.
- **Classic camera** is restored within the same session; not persisted.

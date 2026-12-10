Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

## Decisions

- **Window.** Render columns `[first − overscan, last + overscan]`, recalculated on a passive `scroll` once per `requestAnimationFrame`. Total width from `--cols` so the scrollbar is the real one. Focus rule: the focused and the selected cell always render, even when they are outside the window (same rule as the grid keyboard model in `add-graph-lanes-grid`). Below the thresholds everything renders, so Ctrl+F finds all (decision D-G6; text filter is 0.2.2).
- **Slicing.** Rebuild by rows with `scheduler.yield()` when it exceeds 50 ms (guides `break-up-long-tasks`, `performance`: "50ms - 250ms: Slice tasks and yield"), keeping the previous model visible with `aria-busy="true"`.
- **No `content-visibility` on rows**: vertically they fit above the fold (guide `defer-rendering-heavy-content`), horizontally the window limits them, and it would remove nodes from the focus tree.
- **Layout thrash.** On scroll, read `scrollLeft` and `clientWidth` first, then write (guide `performance`).
- **Budgets.** Frame append (500 concepts) <= 8 ms on E; rebuild (2000) <= 50 ms; event duration <= 100 ms on E and <= 200 ms on M with CPU x4; 0 long animation frames over 50 ms in 5 s of scrolling on M x4; grid DOM <= 2500 elements. Measured with `performance.measure`, `PerformanceObserver` (`event`, `long-animation-frame`) as in guide `identify-inp-causes`. `large-scene-rendering` and `interaction-paint-timing` were consulted.

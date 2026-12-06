## 1. Logic

- [ ] 1.1 `open-onyx/web/graph.js`: window computation and mount/unmount of columns; always mount focused and selected cell; `aria-colindex`/`aria-colcount` from the full model.
- [ ] 1.2 `open-onyx/web/graph.js`: sliced rebuild with `scheduler.yield()` and `setTimeout(0)` fallback; `aria-busy` on the grid during it.
- [ ] 1.3 `open-onyx/web/graph.js`: read-then-write scroll handler; no layout reads after writes.
- [ ] 1.4 `open-onyx/web/graph.css`: `--cols` total width; no `content-visibility` on rows.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level C: G-AC-09 with F3 (2000 concepts, 600+ columns) and G-AC-20 budgets: F2 on E, F3 on M (360x740) with `Emulation.setCPUThrottlingRate({rate: 4})`.

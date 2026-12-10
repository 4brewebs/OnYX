## 1. Markup and style

- [x] 1.1 `open-onyx/web/graph.html`: `#gb-inspector` aside, `#gb-insp-body`, `<dialog id="gb-insp-sheet">` with `#gb-sheet-host` and `#gb-sheet-close`, `<dialog id="gb-confirm">` (`form method="dialog"`, Cancel `autofocus`), `#gb-mode-pill`, scrubber controls, the fixed note.
- [x] 1.2 `open-onyx/web/graph.css`: container query `gb-main` at 48rem, sheet layout, forced-colors borders, `◆ viewing` dashed 2px column marker.

## 2. Logic

- [x] 2.1 `open-onyx/web/graph.js`: zone signatures; remove per-frame `renderInspector()` (`:56-68`).
- [x] 2.2 `open-onyx/web/graph.js`: detail fetch with abort and generation; paired fetch; truncation notice; stale-selection notice.
- [x] 2.3 `open-onyx/web/graph.js`: host switching via `matchMedia` `change`; sheet focus rules.
- [x] 2.4 `open-onyx/web/graph.js`: historical mode entries, LIVE return, `#gb-confirm` for Rewind and Fork, announcements.

## 3. Tests (Chrome headless)

- [x] 3.1 Level C: G-AC-06, 07, 14, 15 on E (1440x900) and the sheet on M (360x740); `rg -n "window.confirm" open-onyx/web/graph.js` returns 0.

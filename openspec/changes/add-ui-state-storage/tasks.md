## 1. Storage helpers

- [ ] 1.1 `open-onyx/web/app.js`: add `readUiState()` and `writeUiState(patch)` implementing defaults, per-field validation, read-modify-write, `try/catch` on read and write.
- [ ] 1.2 `open-onyx/web/app.js`: call `readUiState()` once before the first `renderState`; keep the result in a module-level object.
- [ ] 1.3 `open-onyx/web/graph.js`: read/write only `graphView` through the same read-modify-write pattern (shared code is duplicated, not imported: no build step).
- [ ] 1.4 Confirm `onyx_theme`, `onyx_trace_mode`, `onyx_motion_paused` reads/writes are unchanged.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level H page `open-onyx/web/tests/ui-state.html`: table-driven cases for defaults, corrupt JSON, `{"v":2}`, wrong field types, unknown key preserved, `graphView` preserved.
- [ ] 2.2 Level C in `open-onyx/tests/web_browser.rs`: reload cycle on E and M (T4 of SDD-P §15).

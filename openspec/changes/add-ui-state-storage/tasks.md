## 1. Storage helpers

- [ ] 1.1 `open-onyx/web/app.js`: add `readUiState()` and `writeUiState(patch)` implementing defaults, per-field validation, read-modify-write, `try/catch` on read and write.
- [ ] 1.2 `open-onyx/web/app.js`: call `readUiState()` once before the first `renderState`; keep the result in a module-level object.
- [ ] 1.3 `open-onyx/web/graph.js`: read/write only `graphView` through the same read-modify-write pattern (shared code is duplicated, not imported: no build step).
- [ ] 1.4 Confirm `onyx_theme`, `onyx_trace_mode`, `onyx_motion_paused` reads/writes are unchanged.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level H page `open-onyx/web/tests/ui-state.html`: table-driven cases for defaults, corrupt JSON, `{"v":2}`, wrong field types, unknown key preserved, `graphView` preserved.
- [ ] 2.2 Level C in `open-onyx/tests/web_browser.rs`, on E and on M: toggle panels and the sidebar (`#panels-btn`) with click and with Enter, reload, and read `onyx.ui.v1` (`sidebar` and `panels`); then corrupt the key and reload. Pass when: on first load with the key absent, on E, `sidebar === false` and every `panels` value is `false`; opening the sidebar with `#panels-btn`, opening Plan with a click, and reloading leaves Plan open and `sidebar: true`; closing Plan and reloading leaves Plan closed and `sidebar: true`; closing the sidebar with `#panels-btn` and reloading on E leaves `sidebar: false` and the panels as they were; the stored record has `v: 1`, a boolean `sidebar` (default `false`) and boolean `panels` for `plan`, `services`, `subagents`, `telemetry`, `tdb-bench` and `tdb-nongoal`; a valid `graphView` already present is still there after saving a panel; with a corrupt key (`"{"` or `{"v":2}`) the page starts from those defaults and rewrites the key.

Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) (nearest reference; this change has no screen of its own).

## Context

`localStorage` is synchronous and may throw (private mode, quota). Two pages (`/` and `/graph`) share the origin and therefore the key. Theme (`onyx_theme`) is already read by `graph.js:70-76`; migrating legacy keys is out of scope (decision D-P3).

## Decisions

- **One key, versioned.** `onyx.ui.v1` holds `{ "v": 1, "sidebar": false, "panels": { "plan": false, "services": false, "subagents": false, "telemetry": false, "tdb-bench": false, "tdb-nongoal": false }, "graphView": "lanes" }`. `graphView` is optional and owned by the graph viewer; the chat never interprets it.
- **Read once** before the first `renderState`, inside `try/catch`.
- **Write = read-modify-write.** Parse the current JSON, change only the fields the caller owns, write it back synchronously inside `try/catch`.
- **Validation is per field.** A wrong type resets that field to its default. A wrong `v` or invalid JSON resets `sidebar` and `panels` only and keeps a valid `graphView`.
- **What is not persisted:** forced opens, `beforematch` opens, freeze auto-open, the mobile drawer, tool-card open state (in-memory `traceOpenOverrides`), `diskOpen`/`diskBlocks`.
- Tool cards keep their in-memory map (`app.js:162`, `:1993-2000`).

## Risks

- A second tab writing between read and write can lose one field. Accepted: last user decision wins, no cross-tab sync (no `storage` listener, no polling).

## Modern web guidance

- `security` (no sensitive data in storage; values are booleans and an enum).
- `performance` (one synchronous read at startup, no timers).

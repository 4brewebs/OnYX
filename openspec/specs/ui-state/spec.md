# ui-state Specification

## Purpose
Durable, versioned UI preferences shared by the chat and the graph viewer through one `localStorage` record.

## Requirements

### Requirement: Versioned UI state record
The front SHALL store user-chosen UI state in `localStorage` under the key `onyx.ui.v1` as JSON with `v: 1`, a boolean `sidebar` (default `false`), a `panels` object of booleans for `plan`, `services`, `subagents`, `telemetry`, `tdb-bench` and `tdb-nongoal` (default `false`), and an optional `graphView` of `"lanes"`, `"list"` or `"classic"`.

#### Scenario: First load with an empty store
- **GIVEN** `localStorage` has no `onyx.ui.v1` key
- **WHEN** the chat page loads on E (1440x900)
- **THEN** the in-page state is `sidebar === false` and every `panels` value is `false`
- **AND** no storage write happens until the user toggles something

#### Scenario: Corrupt or foreign-version record
- **GIVEN** `onyx.ui.v1` is `"{"` or `{"v":2}`
- **WHEN** the chat page loads on E and on M (360x740)
- **THEN** the page starts with `sidebar === false` and all panels closed
- **AND** the first user toggle rewrites the key with the version 1 shape

#### Scenario: Wrong field type resets only that field
- **GIVEN** `onyx.ui.v1` is `{"v":1,"sidebar":"yes","panels":{"plan":true,"services":1}}`
- **WHEN** the page loads
- **THEN** `sidebar` is `false`, `plan` is `true`, `services` is `false`

### Requirement: Read-modify-write preserves foreign fields
Every write to `onyx.ui.v1` SHALL start from the current stored JSON and change only the fields owned by the writer. It MUST keep a valid `graphView` and every unknown key.

#### Scenario: Saving a panel keeps the graph view
- **GIVEN** `onyx.ui.v1` contains `"graphView":"classic"` and an unknown key `"x-test":1`
- **WHEN** the user opens the Plan panel
- **THEN** the stored record has `panels.plan === true`, `graphView === "classic"` and `x-test === 1`

#### Scenario: Invalid graphView is ignored, not fatal
- **GIVEN** `onyx.ui.v1` contains `"graphView":"grid"`
- **WHEN** the graph page loads
- **THEN** the viewer uses `lanes` and the record is left otherwise intact

### Requirement: Only user decisions are persisted
The front SHALL write `onyx.ui.v1` only when the user toggles a panel or the sidebar. It MUST NOT persist forced opens, search-driven opens (`beforematch`), freeze auto-open, the mobile drawer state, tool-card state, or the On disk open maps.

#### Scenario: Forced open does not persist
- **GIVEN** a stored record with all panels closed
- **WHEN** a background subagent fails and the Subagents panel opens by itself, then the page reloads
- **THEN** the Subagents panel is closed after the reload

#### Scenario: Storage failure is silent
- **GIVEN** `localStorage.setItem` throws
- **WHEN** the user toggles a panel
- **THEN** the panel still toggles and no uncaught exception or CSP violation is logged

### Requirement: Legacy keys are untouched
The front SHALL NOT read, rewrite or delete `onyx_theme`, `onyx_trace_mode` or `onyx_motion_paused` as part of this record.

#### Scenario: Theme key survives a panel toggle
- **GIVEN** `onyx_theme` is `dark`
- **WHEN** the user toggles a panel
- **THEN** `onyx_theme` is still `dark`

# graph-list Specification

## Purpose
A linear, natively structured list view of the same graph events.

## Requirements

### Requirement: Native list semantics
The List view SHALL render one section with a heading per (lane, agent) in the same order as the grid rows, each containing an ordered list of events by tick and sequence. Individual events SHALL be `<li><button>`; runs of K or more SHALL be `<li><details>` with a `<summary>` that contains no headings or controls. It MUST NOT use `<table>` or `role="grid"`.

#### Scenario: Accessibility tree
- **GIVEN** fixture F2 in List view on E (1440x900)
- **WHEN** a test reads `Accessibility.getFullAXTree` for `#gb-list`
- **THEN** it finds `region` → `heading` → `list` → `listitem` → `button` (or `details`/`summary` for runs) and no `grid` or `table`
- _Reference mock: [09-grafo-lista.png](../../../../../design/add-graph-list-view/09-grafo-lista.png)_

### Requirement: Item text carries state without colour
Each item button SHALL have the same accessible name as the matching grid cell ("fs_read, ok, call 41, tick 3077, agent 3") and show a visible glyph and a state word. The selected item SHALL have `aria-current="true"` on its button.

#### Scenario: Protanopia
- **WHEN** a capture is taken with protanopia emulation
- **THEN** every item shows glyph and state word and the selected item shows a non-colour marker (outline plus `aria-current`)

### Requirement: List movement keys
The list SHALL be one Tab stop with roving focus among visible buttons and run summaries. Keys, entry, geometry, interception and the render-window rule SHALL follow `openspec/changes/add-graph-list-view/keyboard.md`. When a key has no destination the viewer MUST NOT call `preventDefault`.

#### Scenario: Enter the list
- **GIVEN** no selection
- **WHEN** Tab reaches the list
- **THEN** focus lands on the last item of the first lane (the most recent)

#### Scenario: Edge of the list
- **GIVEN** focus on the last item
- **WHEN** ArrowDown is sent
- **THEN** the event is not `defaultPrevented`

### Requirement: List run keys and interception limits
ArrowRight, ArrowLeft and Escape SHALL follow `openspec/changes/add-graph-list-view/keyboard.md`. Keys with modifiers and keys from form controls MUST NOT be intercepted.

#### Scenario: Run navigation
- **GIVEN** focus on a closed run summary
- **WHEN** ArrowRight, then ArrowLeft, then ArrowRight, then Escape are sent
- **THEN** the run opens with focus on its first member, focus returns to the summary, the run opens again, and Escape closes it with focus on the summary

#### Scenario: Modifier keys pass through
- **WHEN** Ctrl+ArrowDown is sent with focus in the list
- **THEN** the event is not `defaultPrevented`

### Requirement: Render window
When more than 200 items are visible the view SHALL mount a window of about ±80 items around the focused or selected item, with `ol[start]` set so numbering stays right. The focused and selected items MUST always be mounted.

#### Scenario: Large list
- **GIVEN** fixture F3 (2000 concepts)
- **WHEN** the user presses End
- **THEN** the last item is mounted and focused, and the number of `li` elements stays below 400

### Requirement: Zoom is disabled, not hidden
In List view `#gb-zoom-out`, `#gb-zoom-level` and `#gb-zoom-in` SHALL be `disabled` but present, and item detail SHALL be the detail of Z3.

#### Scenario: Zoom buttons
- **WHEN** the user switches to List
- **THEN** the three zoom controls exist with `disabled` set

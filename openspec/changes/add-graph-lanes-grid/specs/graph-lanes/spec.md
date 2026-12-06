## Purpose

The default graph view: a keyboard- and screen-reader-operable 2D timeline of what each agent said and called.

## ADDED Requirements

### Requirement: Lanes timeline
The graph viewer SHALL render a `role="grid"` timeline with a lane for LLM messages (`llm`), a lane for tool calls paired with their results (`calls`) and, only when it has content, a lane `unplaced` for memories without a tick. With two or more agents having memories of a kind, that lane SHALL split into one row per agent, ordered root first and then by id. The mode MUST NOT contain SVG elements inside `#gb-grid`.

#### Scenario: Two agents, fixture F2
- **GIVEN** fixture F2 (500 concepts, 2 agents) served with the additive topology fields
- **WHEN** the graph page loads on E (1440x900)
- **THEN** there are `llm` and `calls` rows per agent, the shelf has 4 closed categories, and `#gb-grid` has no `svg` descendant
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

### Requirement: Cell states differ by shape and text
Each `calls` cell SHALL show its state with a distinct border style, a glyph and a word: `ok` (`✓ ok`, solid), `dedup` (`≡ dedup t{n}`, solid with dashed bottom strip), `error` (`✖ error`, double 4px), `denied` (`⊘ denied`, dashed 2px), `running` (`… running`, dotted 2px), `waiting` (`‖ approval`, solid 3px), `orphan` (`· no reply`, dotted 1px). Colour MAY reinforce but MUST NOT be the only cue.

#### Scenario: Seven states under colour-vision emulation
- **GIVEN** a fixture containing one cell per state
- **WHEN** captures are taken with `Emulation.setEmulatedVisionDeficiency('protanopia')` and `'achromatopsia'`
- **THEN** all seven cells are distinguishable by border and text, and the owner reviews the captures
- _Reference mock: [08-grafo-protanopia.png](../../../../../design/add-graph-lanes-grid/08-grafo-protanopia.png)_

#### Scenario: Forced colors
- **WHEN** forced-colors is active
- **THEN** state borders, selection outline and focus outline are visible

### Requirement: Concept shelf with filters
Above the timeline the viewer SHALL show a shelf with categories Agents, Tools, Files and Other as `<details>` closed by default. Each chip SHALL be a `<button aria-pressed>`; activating an agent or tool chip filters the timeline so unrelated cells carry `data-dim` and the region name includes "(filtered)"; only one filter is active; the summary shows "Filter: {name} ✕"; releasing the filter keeps focus on the chip. File and Other chips only open the Inspector.

#### Scenario: Filter by tool
- **GIVEN** F2 with calls to `fs_read` and `fs_write`
- **WHEN** the user presses the `fs_read` chip
- **THEN** `fs_write` cells have `data-dim`, the summary reads "Filter: fs_read ✕", and pressing the chip again clears it with focus still on the chip

### Requirement: Grid keyboard model
The grid SHALL be a single Tab stop with roving `tabindex`. Arrow keys, Home, End, Ctrl+Home, Ctrl+End, PageUp and PageDown SHALL move focus as in SDD-G §9.1; Enter or Space SHALL activate the cell; Escape SHALL collapse the current group or clear the selection. When a key has no destination the viewer MUST NOT call `preventDefault`. Keys with modifiers (except Ctrl+Home/End) and keys typed in form controls MUST NOT be intercepted, and there SHALL be no single-letter shortcuts.

#### Scenario: Edge of the grid
- **GIVEN** focus on the last cell of the last row
- **WHEN** CDP `Input.dispatchKeyEvent` sends ArrowDown
- **THEN** the event is not `defaultPrevented` and the page scrolls natively

#### Scenario: One Tab stop
- **WHEN** Tab is pressed from the toolbar
- **THEN** focus enters the grid at the last focused cell (or the last cell of the first lane) and the next Tab leaves the grid

### Requirement: Grid semantics for assistive technology
The grid SHALL expose `aria-rowcount` (rows plus header), `aria-colcount` (columns plus one), `aria-rowindex` and `aria-colindex`, a `rowheader` per row ("Tool calls · #3 root"), a `columnheader` per column ("t3077", or "milestone t3077, tag …"), buttons inside gridcells with accessible names such as "fs_read, ok, call 41, tick 3077, agent 3", and `aria-selected="true"` only on the selected cell. No `img` role may wrap the view.

#### Scenario: Accessibility tree
- **WHEN** a test reads `Accessibility.getFullAXTree`
- **THEN** it finds `grid` → `row` → `rowheader`/`gridcell` → `button`, and no `img` ancestor around the view

### Requirement: Targeted announcements
`#gb-sr-status` SHALL be the only live region of the graph page, SHALL announce exactly the events of SDD-G §9.3 (stream lost and restored, new approval, new tool error with a 2 s rate limit and "N new tool errors" summary, enter and leave historical mode, command queued, timeline rebuilt, group expanded or collapsed), and MUST NOT announce normal tick advance or new `ok` cells. The header MUST NOT be `aria-live`.

#### Scenario: Quiet stream
- **WHEN** 60 normal frames arrive
- **THEN** `#gb-sr-status` receives no text, and the header element has no `aria-live`

#### Scenario: New approval
- **WHEN** an agent gains the `approval_pending` badge
- **THEN** `#gb-sr-status` says "Agent #3 waiting for approval: {tool}." once

### Requirement: Mobile lanes
At 360x740 touch the viewer SHALL open on Lanes with horizontal finger scroll and no horizontal page scroll, with targets at least 44x44 px for toolbar buttons.

#### Scenario: Phone first paint
- **GIVEN** M (360x740, mobile, touch) with no stored preference
- **WHEN** the graph page loads
- **THEN** the view is Lanes, `document.documentElement.scrollWidth <= innerWidth`, and the grid scrolls horizontally
- _Reference mock: [07-movil-grafo.png](../../../../../design/add-graph-lanes-grid/07-movil-grafo.png)_

### Requirement: Contrast, motion and security
Text in cells SHALL use `--ink-primary` at >= 4.5:1 on its background and borders and focus >= 3:1 in both themes; `--gb-ink-3` MUST NOT be used as text on the dark card. With `prefers-reduced-motion: reduce` no transition or animation runs. Labels are text only.

#### Scenario: Token contrast test
- **WHEN** a test reads computed tokens in both themes and applies the WCAG formula to each pair of SDD-G §10.3
- **THEN** every pair marked allowed meets its ratio

#### Scenario: Reduced motion
- **WHEN** reduced motion is emulated and the view changes
- **THEN** `getAnimations()` is `[]`

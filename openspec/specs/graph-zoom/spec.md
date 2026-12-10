# graph-zoom Specification

## Purpose
Discrete semantic zoom levels (Overview, Runs, Detail) with anchor preservation and persistence for the Lanes view.

## Requirements

### Requirement: Three discrete zoom levels
The Lanes view SHALL offer Z1 "Overview" (column width 3.25rem, all runs collapsed), Z2 "Runs" (7.5rem, runs collapsed except those the user expanded) and Z3 "Detail" (12rem, all runs expanded, cells with a second line "#{seq} · t{tick}"). Zoom MUST change column width and cell detail only and MUST NOT scale the page with CSS transforms.

#### Scenario: Z1 to Z3
- **GIVEN** fixture F2 in Lanes on E (1440x900)
- **WHEN** the user presses `#gb-zoom-in` twice
- **THEN** `--col-w` goes 3.25rem, 7.5rem, 12rem and `#gb-zoom-level` text goes "Overview", "Runs", "Detail"
- **AND** at Z3 every group is expanded and returning to Z2 restores the previous `expandedRuns`
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

### Requirement: Defaults by viewport
With no stored preference the level SHALL be Z2 at viewport width >= 60rem and Z1 below it. A stored valid level MUST NOT be overridden by a viewport change.

#### Scenario: Phone default
- **GIVEN** M (360x740) and no `onyx.graph.v1`
- **WHEN** the graph page loads
- **THEN** the level is Z1 "Overview"
- _Reference mock: [07-movil-grafo.png](../../../../../design/add-graph-lanes-grid/07-movil-grafo.png)_

### Requirement: Controls and gestures
The toolbar SHALL contain `#gb-zoom-out`, `#gb-zoom-level` and `#gb-zoom-in` with accessible labels; `#gb-zoom-level` MUST NOT be a live region. Ctrl/Cmd+wheel and a two-pointer pinch SHALL change one level for every 240 accumulated units; a plain wheel MUST scroll natively in Lanes.

#### Scenario: Plain wheel scrolls
- **WHEN** CDP dispatches a wheel event without modifiers over the grid
- **THEN** the event is not `defaultPrevented` and the grid scrolls

#### Scenario: Pinch on a phone
- **GIVEN** M (360x740) with touch emulation
- **WHEN** a two-pointer pinch accumulates +240 units
- **THEN** the level goes up by one

### Requirement: Anchor stays put
On a level change the column under the pointer (wheel) or under the focused cell (buttons) SHALL stay within 2 px of its x position.

#### Scenario: Anchor with keyboard focus
- **GIVEN** a focused cell at x = 600 px
- **WHEN** the user presses `#gb-zoom-in`
- **THEN** the focused cell's left edge is within 2 px of 600 px

### Requirement: Level persists
The chosen level SHALL be stored in `onyx.graph.v1.zoom` (`"overview"`, `"runs"` or `"detail"`) and an invalid stored value MUST fall back to the viewport default.

#### Scenario: Reload keeps level
- **WHEN** the user selects Z3 and reloads
- **THEN** the page opens at Z3

### Requirement: No motion beyond a short fade
Level changes SHALL NOT animate layout; a 120 ms opacity fade is allowed only under `prefers-reduced-motion: no-preference`.

#### Scenario: Reduced motion
- **WHEN** reduced motion is emulated and the level changes
- **THEN** `getAnimations()` is `[]`

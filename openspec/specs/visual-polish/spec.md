# visual-polish Specification

## Purpose
Editorial visual refinement for the chat PWA and Glass-Box Graph (`0.2.1`) that reduces box/border noise while preserving the established color palette, non-colour protanopia cues, strict CSP, and reduced-motion guarantees.

## Requirements

### Requirement: Existing color palette tokens are preserved
The stylesheets `open-onyx/web/styles.css` and `open-onyx/web/graph.css` SHALL preserve all existing dark and light color tokens (`--bg-*`, `--ink-*`, `--accent*`, `--emerald*`, `--amber*`, `--crimson*`, `--gb-*`) and `.btn-approve` colors unchanged, and SHALL keep computed text contrast >= 4.5:1 and interactive boundary/focus contrast >= 3:1 in both themes.

#### Scenario: Contrast and palette tokens remain intact across themes
- **GIVEN** both light and dark themes loaded in Chrome headless (Level H)
- **WHEN** computed token colors and control contrasts are measured on `#approval-dock`, `.btn-approve`, `.composer-form`, `.menu-popover`, and `.gb-node`
- **THEN** all `--bg-*`, `--ink-*`, `--accent*`, `--emerald*`, `--amber*`, `--crimson*`, `--gb-*`, and `.btn-approve` values match the v0.2.0 palette
- **AND** all text pairs meet >= 4.5:1 and interactive focus/control borders meet >= 3:1

### Requirement: Frameless assistant stream and centered reading measure
On desktop (`>= 60rem`) with `#workspace-shell[data-sidebar="closed"]`, the chat transcript, `#approval-dock`, and `.composer-form` SHALL center within an editorial reading column of at most `52rem` (`~72ch`), and `.msg-assistant` SHALL render directly on the canvas without an outer border or card box. On narrow viewports (`< 60rem`), the column SHALL fill the available width cleanly with safe-area padding and no horizontal overflow.

#### Scenario: Centered frameless assistant messages on closed desktop
- **GIVEN** E (1440x900) with default closed sidebar (`data-sidebar="closed"`) and a populated transcript
- **WHEN** layout geometry and computed styles of `.msg-assistant`, `.msg-user`, and `.composer-form` are inspected
- **THEN** `.msg-assistant` has `border-top-width: 0px` and `background-color: rgba(0, 0, 0, 0)`
- **AND** `#messages`, `#approval-dock`, and `#composer-form` each have width <= `52rem` (832px) and symmetric horizontal margins
- **AND** on M (360x740) there is no horizontal scroll (`document.documentElement.scrollWidth <= 360`) and the placeholder in `#prompt-input` is unclipped

### Requirement: Flattened approval card without hiding fields
When an approval is pending, `.approval-card` SHALL keep tool name, agent pill, Scent impact banner, JSON arguments, proposed diff, and Approve/Deny actions visible and expanded, while `.impact-banner` SHALL use a left accent indicator (`border-inline-start`) without a full surrounding box border.

#### Scenario: Pending approval stays expanded with flattened chrome
- **GIVEN** scenario S2 (pending `fs_edit` approval with diff) on E (1440x900) and M (360x740)
- **WHEN** `.approval-card` and `.impact-banner` are inspected
- **THEN** tool, agent, impact banner, arguments, scrollable diff, Approve, and Deny are all visible
- **AND** `.impact-banner` has `border-top-width: 0px` and `border-inline-start-width >= 3px`

### Requirement: Orbital brand emblem preserved with pause control
`#brand-logo` and `.agent-emblem` SHALL preserve `/logo.jpg`, rendered inside borderless circular clips (`.brand-orbit-btn`, `.agent-emblem-wrap`) scaled so the orbital ring fills the perimeter without black margin, while keeping `#brand-orbit-btn` keyboard-focusable and able to pause rotation (WCAG 2.2.2).

#### Scenario: Brand emblem loads unchanged without CSP violations
- **GIVEN** the chat page served with strict CSP (`script-src 'self'; style-src 'self'; img-src 'self' data:; require-trusted-types-for 'script'`)
- **WHEN** the page loads on E (1440x900)
- **THEN** `#brand-logo` completes loading `/logo.jpg` with zero CSP errors
- **AND** `.brand-orbit-btn` has `border-top-width: 0px`, `padding-top: 0px`, and `overflow: hidden`, with `#brand-logo` scaled (`scale > 1.25`) inside the circular clip
- **AND** activating `#brand-orbit-btn` toggles rotation pause state cleanly

### Requirement: Tabular numerals on live counters and ticks
Numeric telemetry, tick indicators, context percentages, and graph column tick headers SHALL compute `font-variant-numeric: tabular-nums` so live updates cause zero horizontal layout jitter.

#### Scenario: Live ticks and telemetry use tabular figures
- **GIVEN** the chat page and `/graph` loaded on E (1440x900)
- **WHEN** `getComputedStyle(...).fontVariantNumeric` is read on `#ctx-chip`, `.tool-tick`, `.panel-status`, `.telemetry-grid dd`, `.gb-tick-label`, and `.gb-colheads [role="columnheader"]`
- **THEN** each element reports `tabular-nums`

### Requirement: Reduced-motion-safe top-layer transitions
Entry transitions using `@starting-style` and `transition-behavior: allow-discrete` on popovers and drawers SHALL be wrapped inside `@media (prefers-reduced-motion: no-preference)`. When `prefers-reduced-motion: reduce` is emulated, toggling popovers or drawers SHALL produce zero active Web Animations and zero errors.

#### Scenario: Toggling popovers and drawers under reduced motion
- **GIVEN** `prefers-reduced-motion: reduce` emulated in Chrome headless
- **WHEN** `#session-btn` opens `#session-menu` or `#panels-btn` opens `#panels-drawer` on M (360x740)
- **THEN** `document.getAnimations({ subtree: true })` returns `[]`
- **AND** zero console or Trusted Types errors are emitted

### Requirement: Quiet graph chrome with intact non-colour cues
In `open-onyx/web/graph.css`, structural gridlines and header separators MAY use softer hairlines, and the selected `[role="gridcell"][aria-selected="true"] > .gb-node` MAY display a `--gb-accent` halo, while every call-cell state (`ok`, `dedup`, `error`, `denied`, `running`, `waiting`, `orphan`, `unplaced`) SHALL keep its distinct border geometry, glyph, and word label in both default and protanopia views as well as in `forced-colors: active`.

#### Scenario: Protanopia and forced-colors preserve all seven graph states
- **GIVEN** `/graph` loaded with `Emulation.setEmulatedVisionDeficiency('protanopia')` and separately with `forced-colors: active`
- **WHEN** all seven call-cell states and a selected cell are inspected
- **THEN** every cell retains its distinct border style (`double`, `dashed`, `dotted`, `solid`), glyph, and text state label
- **AND** the selected cell displays a visible `3px` accent outline and `Highlight` ring in forced colors
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [08-grafo-protanopia.png](../../../../../design/add-graph-lanes-grid/08-grafo-protanopia.png)_

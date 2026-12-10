# topbar-chips Specification

## Purpose
Conditional status chips in the top bar and the limits of the top bar itself.

## Requirements

### Requirement: Chips appear only in their state
`#trust-pill` SHALL be visible only when `untrusted` is true; `#freeze-chip` only when time debug is on and (`frozen` or `cursor_tick < present_tick`); `#ctx-chip` only when `context_fill_pct >= 80` until it falls below 75; `#stop-btn` only while agents are active.

#### Scenario: Context hysteresis
- **GIVEN** a scripted session whose context fill goes 79, 81, 77, 74
- **WHEN** each value arrives over SSE
- **THEN** `#ctx-chip` is hidden, visible, visible, hidden

#### Scenario: Freeze chip text
- **GIVEN** the time debugger is frozen at cursor 12 of present 40
- **WHEN** the state arrives
- **THEN** `#freeze-chip` is visible and reads "⏸ t12/40"
- **AND** with the cursor pinned but not frozen it reads "◀ t12/40"
- _Reference mock: [01-escritorio-plegado.png](../../../../../design/add-collapsible-side-panels/01-escritorio-plegado.png)_

### Requirement: Chips never rely on colour
Each chip SHALL show a glyph and a word, use `--ink-primary` text, and have a border; the context chip SHALL add `▲` at >= 90%. In forced-colors mode each chip MUST have a visible border.

#### Scenario: Achromatopsia capture
- **WHEN** a capture is taken with `Emulation.setEmulatedVisionDeficiency('achromatopsia')` and all four chips visible
- **THEN** each chip is still identifiable by its glyph and word

### Requirement: Slim single-row top bar
The top bar SHALL contain only the brand button, the title, `#conn-pill`, `#panels-btn`, `#session-btn` and the chips in their state, SHALL be one row, and MUST measure under 12% of `innerHeight` even with three chips visible. No second fixed bar SHALL be stacked except `#time-debug-bar` when the user opened it or a freeze opened it.

#### Scenario: Worst case on a phone
- **GIVEN** M (360x740) with `#trust-pill`, `#freeze-chip` and `#ctx-chip` visible
- **WHEN** the top bar height is measured
- **THEN** it is below 88.8 px (12% of 740)
- **AND** the bar has exactly one row of items
- _Reference mock: [06b-movil-plegado.png](../../../../../design/add-mobile-panels-drawer/06b-movil-plegado.png)_

#### Scenario: Chip actions
- **WHEN** the user activates `#trust-pill`, `#freeze-chip`, `#ctx-chip`
- **THEN** `#trust-dialog` opens, `#time-debug-bar` toggles with `aria-expanded`, and `#session-menu` opens respectively

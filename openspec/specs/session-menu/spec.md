# session-menu Specification

## Purpose
A single "Session" menu that holds the secondary session controls so the top bar stays minimal.

## Requirements

### Requirement: Session menu holds secondary controls
The top bar SHALL show a `#session-btn` labelled "Session" that opens `#session-menu`, which MUST contain the LLM configuration, agent selector, time-debugger toggle, sandbox and vault info, context meter, Glass-Box Graph link, theme toggle and Sign out, each keeping its existing element id.

#### Scenario: Controls moved, not lost
- **GIVEN** the chat on E (1440x900) and on M (360x740)
- **WHEN** the user activates `#session-btn`
- **THEN** `#llm-config-btn`, `#agents-btn`, `#tick-pill`, `#sandbox-pill`, `#ctx-label`, `#open-graph-btn`, `#theme-btn` and `#logout-btn` are visible inside `#session-menu`
- **AND** the top bar itself no longer contains any of them
- _Reference mock: [01-escritorio-plegado.png](../../../../../design/add-collapsible-side-panels/01-escritorio-plegado.png)_

#### Scenario: Theme state is text
- **WHEN** the theme is Auto, then Dark, then Light
- **THEN** `#theme-btn` reads "Theme: Auto", "Theme: Dark", "Theme: Light" respectively

### Requirement: Menu dismissal and focus return
The menu SHALL open with Enter or Space on the trigger, close with Escape or an outside click, and return focus to the trigger. After a modal opened from the menu closes, focus MUST land on `#session-btn`.

#### Scenario: Open the LLM modal from the menu
- **GIVEN** `#session-menu` is open
- **WHEN** the user activates `#llm-config-btn` and then closes the modal with Escape
- **THEN** `document.activeElement` is `#session-btn`

### Requirement: Popover fallback
If `HTMLElement.prototype.popover` is absent, the same open, close and focus behaviour SHALL work through a manual fallback, and no closed `[popover]` element SHALL be visible. No polyfill SHALL be downloaded.

#### Scenario: Popover API removed
- **GIVEN** `HTMLElement.prototype.popover` is deleted before `app.js` loads
- **WHEN** the previous two scenarios are replayed
- **THEN** they pass and `checkVisibility()` is false for every closed `[popover]`
- **AND** the network log shows no script other than the embedded assets

### Requirement: Closed containers are not focusable
Elements inside a closed popover MUST NOT be reachable with Tab.

#### Scenario: Two hundred Tabs
- **WHEN** a test presses Tab 200 times from the top of the page on E and M with every popover closed
- **THEN** each `document.activeElement` satisfies `checkVisibility()`

### Requirement: Menu is readable without colour
Menu items SHALL use `--ink-primary` text at >= 4.5:1 contrast on the popover background in both themes, show a visible focus outline at >= 3:1, and have a border in forced-colors mode.

#### Scenario: Forced colors
- **WHEN** forced-colors is active and the menu is open
- **THEN** the popover has a visible border and the focused item uses a `Highlight` outline

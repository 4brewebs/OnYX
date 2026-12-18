# forced-open Specification

## Purpose
How important background events surface when panels are folded.

## Requirements

### Requirement: Approvals are never folded
When an approval is pending, `#approval-dock` SHALL be visible with the tool, impact, arguments and diff expanded, the diff region SHALL be keyboard-scrollable (`tabindex="0"`), and the request SHALL be announced once per request key.

#### Scenario: Approval with diff
- **GIVEN** scenario S2 (an `fs_edit` approval with a diff) on E (1440x900) and on M (360x740)
- **WHEN** the approval arrives
- **THEN** `#approval-dock` is visible and its args and diff are not inside a closed `<details>`
- **AND** `#sr-status` receives "Approval required: …" exactly once

### Requirement: Failed job opens its panel without stealing focus
When a subagent job becomes `failed`, `#subagents-card` SHALL open, `#panels-alerts` SHALL read "· 1 alert" (text), "Background subagent #N failed." SHALL be announced once, and `document.activeElement` MUST NOT change. The sidebar and the drawer MUST NOT open.

#### Scenario: Failed job on a folded desktop
- **GIVEN** E with the sidebar closed by the user, focus in the composer
- **WHEN** scenario S3 (failing subagent) runs
- **THEN** `#subagents-card` has `open`, `#panels-alerts` reads "· 1 alert", `#side-host` is still closed, and focus is still in the composer
- **AND** the accessible name of `#panels-btn` is "Panels · 1 alert"
- _Reference mock: [01-escritorio-plegado.png](../../../../../design/add-collapsible-side-panels/01-escritorio-plegado.png)_

#### Scenario: Opening the panel clears the alert
- **WHEN** the user opens Subagents (or opens the drawer on M and then Subagents)
- **THEN** the counter returns to 0 and `#panels-alerts` is hidden
- _Reference mock: [06-movil-drawer.png](../../../../../design/add-mobile-panels-drawer/06-movil-drawer.png)_

### Requirement: Freeze opens the time debugger once
When the time debugger becomes frozen the front SHALL open `#time-debug-bar` (unless the user closed it manually), show `#freeze-chip`, and announce "Time frozen at tick N." once.

#### Scenario: Freeze, then manual close
- **GIVEN** scenario S4 (freeze and scrub)
- **WHEN** the freeze starts, the user closes the bar, and a second freeze at another tick starts
- **THEN** the first freeze opens the bar and announces once; the second does not reopen the bar

### Requirement: Forced opens are transient
A forced open MUST NOT be persisted, MUST NOT move focus, and MUST NOT apply to Plan or Services.

#### Scenario: Reload after a forced open
- **GIVEN** a failed job opened Subagents
- **WHEN** the page is reloaded
- **THEN** Subagents is closed and `onyx.ui.v1.panels.subagents` is `false`

#### Scenario: Services never opens by force
- **WHEN** a session starts services or a plan becomes active
- **THEN** the Services and Plan panels stay closed and their `summary` text shows "none" or "N lines" for Services

### Requirement: Alert counter is text
The counter SHALL be plain text ("· 1 alert", "· 2 alerts") with a visible border, and SHALL NOT be a live region.

#### Scenario: Protanopia
- **WHEN** a capture is taken in protanopia with one alert
- **THEN** "· 1 alert" is legible next to "Panels"

### Requirement: Announcement texts
Each trigger in `openspec/changes/add-forced-open-alerts/announcements.md` SHALL produce the stated effect and, when a text is given, SHALL announce that English literal once per deduplication key, to the region named there. Plan and Services MUST NOT be forced open.

#### Scenario: Connection lost and restored
- **WHEN** the SSE stream stays down for more than 30 s and later reopens
- **THEN** `#sr-alert` receives "Connection lost — retrying." once, and after restore `#sr-status` receives "Connection restored."

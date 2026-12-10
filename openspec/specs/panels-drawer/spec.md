# panels-drawer Specification

## Purpose
How the panels column is presented as a modal drawer on narrow screens, without tabs.

## Requirements

### Requirement: Narrow screens use a modal drawer
Below 60rem the panels SHALL live in `<dialog id="panels-drawer">` opened with `showModal()` from `#panels-btn`. The drawer MUST start closed, and `#side-host` MUST carry a plain `hidden`. The UI SHALL NOT have mobile tabs.

#### Scenario: First load on a phone
- **GIVEN** empty `localStorage`, M (360x740, mobile, touch)
- **WHEN** the chat loads
- **THEN** `#panels-drawer` has no `open`, `#side-host` has `hidden`, and only the chat content is visible
- **AND** no `[role=tablist]` exists
- _Reference mock: [06b-movil-plegado.png](../../../../../design/add-mobile-panels-drawer/06b-movil-plegado.png)_

#### Scenario: Open the drawer
- **WHEN** the user taps `#panels-btn`
- **THEN** the drawer is open as a modal, focus is on `#panels-drawer-close`, and `#messages` is inert
- **AND** `#panels-btn` has `aria-haspopup="dialog"` and no `aria-expanded`
- _Reference mock: [06-movil-drawer.png](../../../../../design/add-mobile-panels-drawer/06-movil-drawer.png)_

### Requirement: Drawer dismissal and focus return
Escape, the close button and a backdrop click SHALL close the drawer and return focus to `#panels-btn`.

#### Scenario: Three ways to close
- **GIVEN** the drawer is open on M
- **WHEN** the user closes it with Escape, then reopens and taps close, then reopens and taps the backdrop
- **THEN** after each close `document.activeElement` is `#panels-btn`

### Requirement: One aside, two hosts
`#side-column` SHALL be a single element that moves to `#drawer-host` on narrow viewports and to `#side-host` on wide viewports, exactly one `#plan-body` SHALL exist in the document at all times, and `<details>` open states MUST be preserved across the move.

#### Scenario: Resize 1440 to 800 to 1440
- **GIVEN** E with Plan open
- **WHEN** CDP `Emulation.setDeviceMetricsOverride` goes 1440 to 800 to 1440 wide
- **THEN** `#side-column` is in `#side-host`, then in `#drawer-host`, then in `#side-host`
- **AND** `document.querySelectorAll('#plan-body').length === 1` throughout and Plan is still open

#### Scenario: Crossing the breakpoint with the drawer open
- **GIVEN** the drawer is open on 800 px
- **WHEN** the viewport grows to 1440 px
- **THEN** the drawer closes, `data-sidebar="open"`, and focus is on `#panels-btn`

### Requirement: Approvals stay reachable from the drawer
While the drawer is open and an approval is pending, `#drawer-approval-btn` SHALL be shown; activating it MUST close the drawer and focus `#approve-btn`. The approval text SHALL be announced in a live region that is not inert.

#### Scenario: Approval arrives with the drawer open
- **GIVEN** the drawer is open on M and scenario S2 (approval with diff) starts
- **WHEN** the approval request arrives
- **THEN** its text appears in the drawer's `[data-sr]` once and `#drawer-approval-btn` is visible
- **AND** activating it closes the drawer and focuses `#approve-btn`

### Requirement: Drawer is accessible without motion or colour
The drawer SHALL animate only under `prefers-reduced-motion: no-preference`, keep a visible border and focus ring in forced-colors mode, lock page scroll behind it, and use `--ink-primary` text at >= 4.5:1.

#### Scenario: Reduced motion and forced colors
- **WHEN** reduced motion is emulated and the drawer toggles, then forced-colors is emulated
- **THEN** `getAnimations()` is `[]` and the drawer has a visible border

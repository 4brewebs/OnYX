# side-panels Specification

## Purpose
Which secondary panels of the chat screen are visible by default, how they fold, and how they remain findable and accessible.

## Requirements

### Requirement: Panels are folded by default
Plan, Services, Subagents, Telemetry and the time-debugger bench and non-goal blocks SHALL be non-exclusive `<details>` elements that are closed on first load, and no panel SHALL open itself on load.

#### Scenario: First load on desktop
- **GIVEN** an empty `localStorage` and a session with a plan, two services and telemetry
- **WHEN** the chat loads on E (1440x900)
- **THEN** `#workspace-shell` has `data-sidebar="closed"`, `#side-host` has `hidden="until-found"`, and `#panels-btn` has `aria-expanded="false"`
- **AND** no `details.panel` has the `open` attribute
- **AND** only the chat transcript, composer and slim top bar are shown until `#panels-btn` is activated
- **AND** once `#panels-btn` is activated, the sidebar `summary` rows (Plan, Services, Subagents, Telemetry) are visible with a `▸` marker preceding each label, so the folded state does not rely on colour
- _Reference mock: [01-escritorio-plegado.png](../../../../../design/add-collapsible-side-panels/01-escritorio-plegado.png)_

#### Scenario: Opening several panels at once
- **WHEN** the user opens `#panels-btn` and then opens Plan and Telemetry
- **THEN** both stay open (no exclusive accordion)
- **AND** each `summary` exposes `aria-expanded="true"` and its marker is rotated
- _Reference mock: [02-escritorio-desplegado.png](../../../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png)_

### Requirement: Sidebar closed by default on wide screens
At viewport width >= 60rem the sidebar SHALL start closed (`#workspace-shell` carrying `data-sidebar="closed"`, `#side-host` having `hidden="until-found"`, `#panels-btn` with `aria-expanded="false"`, and `onyx.ui.v1.sidebar === false`). The user MUST be able to open and close it with `#panels-btn`, and the choice SHALL persist.

#### Scenario: Open, reload, close
- **GIVEN** E (1440x900), default state (closed)
- **WHEN** the user activates `#panels-btn` and reloads the page
- **THEN** `data-sidebar` is `open`, `#panels-btn` has `aria-expanded="true"`, and `onyx.ui.v1.sidebar === true`
- **AND** panel open states are as they were before
- **WHEN** the user activates `#panels-btn` again and reloads the page
- **THEN** `data-sidebar` is `closed`, `#side-host` has `hidden="until-found"`, `#panels-btn` has `aria-expanded="false"`, and `onyx.ui.v1.sidebar === false`

#### Scenario: Popovers and chat stay usable with the sidebar closed
- **GIVEN** the sidebar is closed on E
- **WHEN** the user tabs through the page
- **THEN** no element inside the closed `#side-host` receives focus

### Requirement: Closed sidebar is still findable
When the sidebar is closed on a wide screen, the script SHALL mark `#side-host` as `hidden="until-found"`. When find-in-page reveals text inside it (`beforematch`), the sidebar SHALL open and the matching `<details>` SHALL open, and this MUST NOT be persisted.

#### Scenario: beforematch opens but does not persist
- **GIVEN** the sidebar is closed (`onyx.ui.v1.sidebar === false`)
- **WHEN** a test dispatches `beforematch` on `#side-host` and then reloads
- **THEN** the sidebar is open after the event and `onyx.ui.v1.sidebar` is still `false`
- **AND** after the reload the sidebar is closed

#### Scenario: Browser without until-found
- **GIVEN** a browser that lacks `hidden="until-found"` support
- **WHEN** the sidebar is closed
- **THEN** the app keeps working and the sidebar stays closed

### Requirement: No feature removed
Every control listed in the inventory at `openspec/changes/add-collapsible-side-panels/inventory.md` SHALL stay reachable with at most two activations from the initial state, on E and on M, and SHALL perform its action. Row 16 (`nav.mobile-tabs`) is removed in 0.2.1 (its function moves to the Panels drawer) and is not required to remain as a control.

#### Scenario: Inventory walk
- **GIVEN** the inventory encoded as rows of selector, path, action and observable result
- **WHEN** the test runs every row on E (1440x900) and M (360x740)
- **THEN** every row reaches its control in at most two activations and the observable result happens

### Requirement: Panel state is persisted only for user choices
Opening or closing a panel by the user SHALL be stored in `onyx.ui.v1.panels`; automatic opens (forced alerts, freeze, `beforematch`) MUST NOT be stored.

#### Scenario: Plan toggle survives reload
- **WHEN** the user opens the sidebar (`#panels-btn`), opens Plan, reloads, closes Plan, reloads
- **THEN** Plan is open after the first reload and closed after the second, and the sidebar is open in both

### Requirement: Folded panels do no work on unchanged state
A `state` event that does not change plan, services or jobs SHALL NOT mutate `#plan-body`, `#services-body` or `#subagents-body`.

#### Scenario: Three hundred transcript entries
- **GIVEN** a session with 300 transcript entries (scenario S5)
- **WHEN** 30 `state` events arrive with unchanged plan, services and jobs
- **THEN** a `MutationObserver` on the three bodies records 0 mutations

### Requirement: Folding is accessible and not colour dependent
Summaries SHALL be keyboard-operable natively, show a visible focus ring, hold no headings or buttons, keep text at >= 4.5:1 contrast in both themes (borders and focus >= 3:1), animate only when reduced motion is not requested, and draw borders in forced-colors mode.

#### Scenario: Reduced motion
- **GIVEN** `prefers-reduced-motion: reduce` emulated
- **WHEN** a panel is toggled
- **THEN** `getAnimations({subtree:true})` is `[]` and the final state equals the non-reduced run

#### Scenario: Protanopia and forced colors
- **WHEN** captures are taken with `Emulation.setEmulatedVisionDeficiency('protanopia')` and with forced-colors active
- **THEN** each summary still shows marker glyph plus word, and summaries have visible borders and a `Highlight` focus ring

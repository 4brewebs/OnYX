# graph-views Specification

## Purpose
Choosing how to look at the same graph: Lanes, List or Classic.

## Requirements

### Requirement: Three-mode switch
The graph toolbar SHALL contain `#gb-view-lanes` ("Lanes"), `#gb-view-list` ("List") and `#gb-view-classic` ("Classic") as `type="button"` toggle buttons in a `role="group"`, with exactly one `aria-pressed="true"`. The control MUST NOT be a `tablist`, and there SHALL be no single-letter shortcut.

#### Scenario: Exactly one mode in the DOM
- **GIVEN** the graph page on E (1440x900)
- **WHEN** the user activates each button in turn
- **THEN** after each switch exactly one of `#gb-grid`, `#gb-list`, `#gb-svg` is in the document and the pressed button matches it
- _Reference mock: [05-grafo-antes-despues.png](../../../../../design/add-graph-view-switcher/05-grafo-antes-despues.png)_

### Requirement: Lanes is the default at every width
With no stored preference or an invalid one, the first paint SHALL be Lanes at any viewport width, and a stored valid choice MUST NOT be overridden by a viewport change. The mode SHALL be stored as `onyx.ui.v1.graphView` (`"lanes"`, `"list"` or `"classic"`) and MUST NOT be stored in `onyx.graph.v1`.

#### Scenario: First visit on a phone
- **GIVEN** M (360x740) and empty storage
- **WHEN** the graph page loads
- **THEN** `#gb-view-lanes` is pressed and the grid is shown, not the list

#### Scenario: Stored choice survives
- **GIVEN** `onyx.ui.v1.graphView === "classic"`
- **WHEN** the page loads at 1440 px and then at 360 px
- **THEN** Classic is shown both times

### Requirement: Shared state across modes
Switching mode SHALL keep the selected node, the viewed tick and mode (live or historical), the stream connection, the single Inspector (without remounting when the id is unchanged) and the scrubber state. Lanes zoom, `expandedRuns`, the shelf filter and the Classic camera MUST NOT be shared.

#### Scenario: Selection and scrub survive
- **GIVEN** the user selected item K in List and scrubbed to a milestone
- **WHEN** the user switches to Lanes and back to List
- **THEN** `selectedKey`, `aria-current` and `viewedTick` are unchanged and a `MutationObserver` on `#gb-insp-body` sees no mutation

### Requirement: Focus and announcement on switch
After a switch the viewer SHALL announce "Lanes view", "List view" or "Classic view" once through `#gb-sr-status`, and SHALL move focus to the selected item (or the first) in Lanes and List and to `#gb-svg` in Classic.

#### Scenario: To Classic
- **WHEN** the user activates `#gb-view-classic`
- **THEN** `#gb-sr-status` says "Classic view" once and `document.activeElement` is `#gb-svg`

### Requirement: Zoom controls follow the mode
In List and Classic the zoom controls SHALL be `disabled`; the shelf SHALL be shown in Lanes and List and hidden in Classic.

#### Scenario: Classic toolbar
- **WHEN** Classic is active
- **THEN** `#gb-zoom-in`, `#gb-zoom-out` are disabled and `#gb-shelf` is hidden (`[hidden]` and computed `display: none`)
- **AND** switching back to Lanes or List shows the shelf again

### Requirement: Switch buttons are not colour dependent
The pressed state of the buttons SHALL be visible through border weight and text weight as well as colour, with forced-colors support, and each button SHALL have a target of at least 44x44 px on M.

#### Scenario: Protanopia and mobile
- **WHEN** captures are taken in protanopia and on M (360x740)
- **THEN** the pressed button is identifiable and targets are >= 44x44 px

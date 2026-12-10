# graph-classic Specification

## Purpose
Keep the v0.2.0 SVG graph as the Classic mode, unchanged for the user.

## Requirements

### Requirement: Classic canvas is preserved
Classic mode SHALL show the v0.2.0 canvas: on viewports wider than 767 px three fixed columns titled "Workspace · Files", "Agents" and "Memory · Tools", and on narrower viewports a vertical flow of Agents, Memory by turns and Files/Tools. Memories SHALL be grouped by sequence into "turn N" labels and a "tools" block, with arrowed edges and neighbour highlighting.

#### Scenario: Desktop layout regression
- **GIVEN** fixture F-classic and the graph page on E (1440x900) with Classic selected
- **WHEN** the layout is computed
- **THEN** positions, column titles and turn grouping equal the golden values recorded from `add4345`
- _Reference mock: [05-grafo-antes-despues.png](../../../../../design/add-graph-view-switcher/05-grafo-antes-despues.png)_

#### Scenario: Mobile flow
- **GIVEN** M (360x740) with Classic selected
- **WHEN** the layout is computed
- **THEN** the flow is vertical (Agents, Memory by turns, Files/Tools) as in v0.2.0

### Requirement: Classic code is moved, not deleted
The v0.2.0 functions `layoutDesktop`, `layoutMobile`, `drawCard` and `edgeGeometry` MUST exist in `graph-classic.js`, and the SVG rules of `graph.css` MUST be kept.

#### Scenario: Static check
- **WHEN** `rg -n "layoutDesktop|layoutMobile|drawCard|edgeGeometry" open-onyx/web/graph-classic.js` runs
- **THEN** each name is found, and `graph.css` still defines `.gb-svg` and `.gb-edge`

### Requirement: Classic interaction is preserved
Classic SHALL support drag-to-pan, wheel or pinch zoom changing the `transform` of `#gb-world`, a zoom HUD (`#gb-zoom-hud`), and an initial fit that happens once per session. Wheel zoom MUST remain in Classic only.

#### Scenario: Pan and zoom
- **WHEN** CDP drags the canvas and dispatches a wheel event
- **THEN** the `#gb-world` transform changes, the HUD updates, and the initial fit does not run again

### Requirement: Module contract
`graph-classic.js` SHALL register `globalThis.OnyxGraphClassic` and draw nothing until `mount(stageEl, api)` is called; `unmount()` SHALL remove `#gb-svg` and the HUD from the stage. The viewer MUST NOT create script elements at runtime (the module is loaded by a static script tag).

#### Scenario: Mount and unmount
- **WHEN** the user switches Lanes to Classic to Lanes
- **THEN** `#gb-svg` is in the document only while Classic is active, and no `script` element was added dynamically

### Requirement: Shared Inspector and scrubber in Classic
Selecting a card in Classic SHALL set the shared selection; the single Inspector SHALL show its detail and MUST NOT be repainted by subsequent frames. Rewind, Fork, the slider, milestones and the degraded warning SHALL remain available.

#### Scenario: Thirty frames after a click
- **GIVEN** a card selected in Classic
- **WHEN** 30 SSE frames arrive
- **THEN** a `MutationObserver` on `#gb-insp-body` records 0 mutations

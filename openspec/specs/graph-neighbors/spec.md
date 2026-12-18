# graph-neighbors Specification

## Purpose
Show what a selected graph node is directly connected to.

## Requirements

### Requirement: Grouped neighbour list
Below the detail, the Inspector SHALL show a `#gb-neighbors` section listing the distance-1 neighbours of the selected node (of both nodes when a call and its reply are selected) as groups headed by an `h4` of the form "{rel} · outgoing", "{rel} · incoming" or "paired", each with a list of buttons. Groups SHALL be ordered known outgoing relations, other outgoing, incoming, then `paired`.

#### Scenario: Root agent and memory
- **GIVEN** fixture F2
- **WHEN** the root agent is selected and then one of its memories
- **THEN** the first selection lists `agent.has_memory · outgoing` (and `agent.has_tool · outgoing` if it has a tool), and the second lists `agent.has_memory · incoming` pointing to the agent
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

#### Scenario: Call and reply
- **WHEN** a paired call is selected
- **THEN** a `paired` group shows the reply

### Requirement: Direction is told in words
Each group heading SHALL state direction in words ("outgoing" or "incoming") and the arrow glyph SHALL be `aria-hidden`; a neighbour that is not in the current model SHALL be plain text "concept #{id} (not in view)"; an empty result SHALL read "No neighbors".

#### Scenario: Protanopia and forced colors
- **WHEN** captures are taken in protanopia and in forced-colors mode
- **THEN** each group is identifiable by its heading text and has a visible border in forced colors

### Requirement: Capped groups with Show more
Each group SHALL show at most the first 8 items and, when more exist, a button "Show N more" that reveals the rest of that group in one activation and then disappears.

#### Scenario: Twenty neighbours
- **GIVEN** a group of 20 neighbours
- **WHEN** the Inspector renders and the user activates "Show 12 more"
- **THEN** 8 items are shown first, then 20, and the button is gone

### Requirement: Jumping to a neighbour
Activating a neighbour present in the model SHALL select it in every view (grid and list, checked by switching), scroll it into view, keep the Inspector open on the new centre, move focus to `#gb-neighbors-center`, and announce "Selected: {accessible name}" through `#gb-sr-status`.

#### Scenario: Jump and switch
- **WHEN** the user activates a neighbour button and then switches Lanes to List
- **THEN** the same `selectedKey` is selected in both, focus was on `#gb-neighbors-center` after the jump, and the announcement was made once

#### Scenario: Phone sheet stays open
- **GIVEN** M (360x740) with the sheet open
- **WHEN** the user activates a neighbour
- **THEN** the sheet stays open on the new centre

### Requirement: No repaint without change
`#gb-neighbors` MUST NOT be rebuilt by frames that leave the selection and its edges unchanged.

#### Scenario: Thirty identical frames
- **WHEN** 30 frames with the same selection and edges arrive
- **THEN** a `MutationObserver` on `#gb-neighbors` records 0 mutations

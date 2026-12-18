# graph-grouping Specification

## Purpose
Collapse long uniform runs of events so that exceptional events stay visible.

## Requirements

### Requirement: Runs of five or more collapse
A run SHALL be a sequence of at least K = 5 consecutive events, in the order of their own row (lane plus agent), that share the run key (the tool name for `calls`, `say` for `llm`). A run SHALL be shown as one group cell with the text "N × tool" (or "N tool calls" without a tool name, "N messages" for `llm`) and the tick range "t{first}–t{last}". Runs shorter than 5 MUST stay as individual cells.

#### Scenario: Threshold table
- **GIVEN** rows of 4, 5 and 12 consecutive `fs_read` calls
- **WHEN** the model is grouped at level H
- **THEN** the 4 stay as 4 cells, the 5 become one cell "5 × fs_read" and the 12 become one cell "12 × fs_read"

#### Scenario: Error inside a run
- **GIVEN** 7 `fs_read`, one `tool_error`, then 4 `fs_read`
- **WHEN** the model is grouped
- **THEN** the first 7 form one group, the error is its own cell, and the last 4 stay loose

### Requirement: Attention events never group
Cells in state `error`, `denied`, `waiting`, `running` or `orphan` MUST NOT join a group and MUST break any run. A milestone whose tick falls strictly inside a run's span MUST cut the run at the milestone. The selected cell MUST NOT be hidden inside a collapsed group.

#### Scenario: Milestone cut
- **GIVEN** 10 `fs_read` calls with a milestone between the 5th and 6th
- **WHEN** the model is grouped
- **THEN** the result is a group of 5 and a group of 5 (never one group of 10)

#### Scenario: Selecting a member expands its group
- **WHEN** the user picks a member from the Inspector list
- **THEN** the group expands and the member cell is visible and selected

### Requirement: Group cell is non-colour and accessible
A collapsed group SHALL have a stacked-tab shape (double inline-end border) and the text suffix "×N", `aria-expanded="false"`, and the accessible name "12 tool calls fs_read, ticks 301 to 377, collapsed".

#### Scenario: Accessible name
- **GIVEN** a group of 12 `fs_read` from tick 301 to 377
- **WHEN** the AX tree is read
- **THEN** the button name is "12 tool calls fs_read, ticks 301 to 377, collapsed"
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

### Requirement: Expand and collapse without visual jump
Activating a group cell SHALL toggle its expansion and select it, SHALL keep the first member at the same x position (within 2 px), SHALL move focus to the first member on expand, and SHALL return focus to the group cell on collapse (Escape on a member or "Collapse group"). It SHALL announce "Expanded: N tool calls." and "Collapsed." once.

#### Scenario: Anchor and focus
- **GIVEN** a collapsed group scrolled mid-screen on E
- **WHEN** the user presses Enter on it
- **THEN** its first member's left edge differs by at most 2 px from before and has focus
- **AND** pressing Escape collapses it and focuses the group cell

### Requirement: Expansion is not persisted
`expandedRuns` MUST live only in memory and MUST NOT be written to storage.

#### Scenario: Reload
- **WHEN** a group is expanded and the page reloads
- **THEN** the group is collapsed

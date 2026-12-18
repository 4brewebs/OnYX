# graph-inspector Specification

## Purpose
One stable Inspector and a trustworthy time scrubber, shared by every graph view.

## Requirements

### Requirement: Inspector does not repaint per frame
The Inspector SHALL repaint only when the selection changes, the detail arrives, its host changes, or the neighbour signature changes. It MUST NOT be touched by SSE frames, scroll or zoom, so selected text stays selected.

#### Scenario: Thirty frames, scroll and zoom
- **GIVEN** a selected cell and text selected inside the Inspector
- **WHEN** 30 SSE frames arrive and the grid is scrolled and zoomed
- **THEN** a `MutationObserver` on `#gb-insp-body` records 0 mutations and the text selection remains

### Requirement: Detail requests are cancellable
Changing selection SHALL abort the pending detail request and MUST drop any late answer; requests SHALL time out after 5 s. A paired call and reply SHALL be requested in parallel and shown as two `<details>` ("Call" open, "Result" open only if it is an error).

#### Scenario: Select A then B within 50 ms
- **WHEN** a test selects A and then B 40 ms later
- **THEN** the network log shows A's request aborted and A's detail is never painted

#### Scenario: Not found
- **WHEN** the server answers 404 for a historical tick
- **THEN** the Inspector shows "Not found at this tick"

### Requirement: Stale selection is kept honestly
When the selected item no longer exists (rewind or pruning) the Inspector SHALL keep its last detail with the text "This item is not in the current timeline (t{tick}).", SHALL mark the selection stale, and MUST NOT move focus.

#### Scenario: Rewind removes the selection
- **GIVEN** a selected item at tick 80
- **WHEN** a rewind to tick 50 rebuilds the model
- **THEN** the notice is shown and `document.activeElement` is unchanged

### Requirement: Inspector host adapts by container width
In a container at least 48rem wide the Inspector SHALL be a 22rem aside that is always visible (with a help message when nothing is selected). Below that it SHALL live in a modal `<dialog id="gb-insp-sheet">` opened only by a user gesture, with the grid inert, focus on `#gb-sheet-close`, and focus returning to the selected cell on close.

#### Scenario: Phone sheet
- **GIVEN** M (360x740) with Lanes
- **WHEN** the user taps a cell
- **THEN** `#gb-insp-sheet` opens as a modal, `#gb-sheet-close` has focus and the grid is inert
- **AND** closing it focuses the tapped cell
- _Reference mock: [07-movil-grafo.png](../../../../../design/add-graph-lanes-grid/07-movil-grafo.png)_

#### Scenario: Wide aside
- **GIVEN** E (1440x900)
- **WHEN** nothing is selected
- **THEN** the aside is visible and shows a help message
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

### Requirement: Historical mode and return to live
The slider (on `change`), a milestone column header and "View at this tick" SHALL load `/graph/tick/{n}` and show the mode with the visible text "◆ historical" and a final column "◆ viewing t{n} · live t{L}" with a dashed 2px border. "● LIVE" or the slider's far end SHALL return to live. Live frames during historical mode MUST NOT change the grid. A fixed note SHALL read "Viewing a milestone does not move the session cursor."

#### Scenario: Scrub to a milestone
- **WHEN** the user moves the slider to a milestone
- **THEN** the grid shows the historical model with "◆ viewing" and live frames leave the grid untouched
- **AND** activating "● LIVE" restores the live model

### Requirement: Rewind and Fork confirmation dialog
Rewind and Fork SHALL ask for confirmation in `#gb-confirm` (a `<dialog>` with Cancel autofocused, Escape cancelling), MUST NOT use `window.confirm`, SHALL send `/rewind N` or the fork command through the command tunnel on OK, and SHALL announce "Command queued: /rewind N." A later rebuilding frame SHALL announce "Timeline changed: rewound to t{n}." and return the viewer to live.

#### Scenario: Rewind flow
- **WHEN** the user activates Rewind, presses Escape, activates it again and presses OK
- **THEN** the first attempt sends nothing; the second sends `/rewind N` and `#gb-sr-status` says "Command queued: /rewind N."
- **AND** `rg -n "window.confirm" open-onyx/web/graph.js` finds nothing

### Requirement: No workspace diff in the graph
The graph page MUST NOT fetch `workspace/status` or `workspace/diff` and MUST ignore a `workspace` SSE event.

#### Scenario: Static and dynamic check
- **WHEN** `rg -n "workspace/status|workspace/diff" open-onyx/web/graph.js` runs, and a `workspace` event is injected
- **THEN** the search finds nothing and the page ignores the event without error

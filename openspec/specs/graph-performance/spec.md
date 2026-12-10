# graph-performance Specification

## Purpose
Keep the Lanes view responsive and focus-safe on large sessions.

## Requirements

### Requirement: Bounded DOM with a render window
When the grid has more than 200 columns or 1200 cells the viewer SHALL mount only the columns within one viewport of the visible range, MUST keep the grid under 2500 elements, MUST always mount the focused and the selected cell, and SHALL keep `aria-colindex` and `aria-colcount` correct for the full grid.

#### Scenario: Fixture F3
- **GIVEN** F3 (2000 concepts, more than 600 columns) in Lanes
- **WHEN** the page loads and `#gb-grid.querySelectorAll('*').length` is read
- **THEN** it is at most 2500 and `aria-colcount` equals the true column count plus one

#### Scenario: Keyboard jumps outside the window
- **WHEN** the user presses End and then Ctrl+Home
- **THEN** each target is mounted and focused, and focus is never lost to the document body

### Requirement: Small data sets render completely
Below the window thresholds the viewer MUST render every cell so find-in-page sees all of them.

#### Scenario: Fixture F2
- **GIVEN** F2 (500 concepts)
- **WHEN** the grid renders
- **THEN** every event has a cell in the DOM

### Requirement: Processing budgets
On E, appending a frame to a 500-concept model SHALL take at most 8 ms and a full rebuild of 2000 concepts at most 50 ms. Event duration for a cell click, group toggle or zoom change SHALL be at most 100 ms on E and at most 200 ms on M with CPU throttled x4. Five seconds of continuous scrolling on M with CPU x4 MUST produce no long animation frame above 50 ms.

#### Scenario: Measured budgets
- **GIVEN** `performance.measure` around `applyFrame`, and `PerformanceObserver` for `event` and `long-animation-frame`
- **WHEN** F2 runs on E and F3 runs on M (360x740) with CPU x4
- **THEN** each measure is within its budget

### Requirement: Long rebuilds do not freeze the page
A rebuild exceeding 50 ms SHALL be split into slices that yield to the browser, keep the previous model visible, and mark the grid `aria-busy="true"` until done.

#### Scenario: Rewind on F3
- **WHEN** a rewind forces a full rebuild of F3
- **THEN** `aria-busy` is `true` during the rebuild and `false` after, and no single task exceeds 50 ms

### Requirement: Coalesced frames
The viewer SHALL process only the latest of several frames that arrive before the next animation frame.

#### Scenario: Burst
- **WHEN** 20 frames arrive within one animation frame
- **THEN** `applyFrame` runs once for the last frame

# chat-actions Specification

## Purpose
Secondary chat actions behind one menu and explicit composer state text.

## Requirements

### Requirement: Chat actions menu
The agent banner SHALL show `#chat-actions-btn` with an accessible name "Chat actions" that opens `#chat-actions`, which MUST contain Trace mode, `/undo`, `/compact` and `/fork`, each triggering its previous behaviour. The menu MUST close with Escape and outside click and return focus to the trigger.

#### Scenario: Run /compact from the menu
- **GIVEN** a session with a transcript on E (1440x900) and on M (360x740)
- **WHEN** the user opens `#chat-actions-btn` and activates `#quick-compact-btn`
- **THEN** the `/compact` command is submitted and the menu closes with focus on `#chat-actions-btn`
- _Reference mock: [02-escritorio-desplegado.png](../../../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png)_

### Requirement: Composer mode is text
`#mode-btn` SHALL live inside the composer form and read "Mode: BUILD" or "Mode: PLAN", keeping its id and handler.

#### Scenario: Toggle the mode
- **WHEN** the user activates `#mode-btn`
- **THEN** its text changes between "Mode: BUILD" and "Mode: PLAN" and the mode changes as before

### Requirement: Driver selector only when it matters
`#driver-select` and its label MUST be hidden when the available drivers are only `native`, and visible when there are two or more.

#### Scenario: Single driver
- **GIVEN** the state lists drivers `['native']`
- **WHEN** the page renders
- **THEN** `#driver-select` and its label have `checkVisibility()` false

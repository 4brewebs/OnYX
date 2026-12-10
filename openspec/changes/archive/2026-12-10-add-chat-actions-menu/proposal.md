## Why

The agent banner exposes trace mode and three slash-command shortcuts permanently, and the composer hides its Mode and Driver state. Rarely used chat actions belong in a popover, and the composer should show its mode in text.

## What Changes

- A "Chat actions" button `#chat-actions-btn` (⋯) opens `#chat-actions` popover with Trace, `/undo`, `/compact`, `/fork`.
- `#mode-btn` moves into the composer form and shows "Mode: BUILD" or "Mode: PLAN" as text.
- `#driver-select` and its label are hidden when only the `native` driver exists.

## Impact

- Capability: `chat-actions` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js` (`renderDriverSelect` near `app.js:891`), `open-onyx/web/styles.css`.
- Depends on: `add-session-popover` (shared popover fallback and `.menu-popover` styles).
- Blocks: none.
- Source: SDD-P rev 4 §3.4 (P-AC-02, P-AC-10). Unit P-U6.
- Design mocks: [02 expanded desktop](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png).

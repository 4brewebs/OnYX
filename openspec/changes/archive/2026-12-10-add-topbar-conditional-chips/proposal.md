## Why

Trust, freeze, context and stop state matter only when they happen. Today they either sit permanently in the top bar or are easy to miss. The top bar must stay one slim row, and each warning must be readable without colour.

## What Changes

- Four conditional chips in one row next to the brand: `#trust-pill`, `#freeze-chip`, `#ctx-chip`, `#stop-btn`, each shown only in its state.
- `#ctx-chip` has 80/75 hysteresis and a `▲` marker at >= 90.
- Each chip carries a glyph and a word, not only a colour.
- The top bar stays under 12% of the viewport height even with three chips visible.
- Top bar elements are limited to brand, title, connection pill, `#panels-btn`, `#session-btn` and the chips in their state.

## Impact

- Capability: `topbar-chips` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css`.
- Depends on: `add-session-popover` (the ctx chip opens it), `add-announce-queue`, `add-collapsible-side-panels`.
- Blocks: `add-forced-open-alerts` (freeze behaviour).
- Server contract: none (uses `untrusted`, `time_debug`, `context_fill_pct` already in `state`).
- Source: SDD-P rev 4 §3.2, §3.5 (P-AC-03, 04, 05, 21, 22). Unit P-U7 (chips).
- Design mocks: [01 collapsed desktop](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) (top bar), [06b mobile folded](../../../design/add-mobile-panels-drawer/06b-movil-plegado.png).

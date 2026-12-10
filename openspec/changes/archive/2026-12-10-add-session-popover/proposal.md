## Why

The top bar carries the LLM profile, agent selector, time-debugger tick, sandbox, vault, context meter, graph link, theme and sign-out all at once. That is the main source of top-bar bloat. These are secondary controls that belong behind one trigger.

## What Changes

- A topbar button `#session-btn` ("Session", decision D-P2 = A) opens a `popover="auto"` menu `#session-menu` with LLM, Agent, Time debugger, Sandbox, Vault, context meter, Glass-Box Graph link, Theme and Sign out.
- Every moved control keeps its id and handler. `#theme-btn` shows its state in text ("Theme: Auto|Dark|Light").
- Manual fallback when the Popover API is absent. Focus returns to the invoker, including after the LLM modal closes.
- No server change.

## Impact

- Capability: `session-menu` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css`.
- Depends on: `add-collapsible-side-panels` (top-bar layout), `add-announce-queue`.
- Blocks: `add-topbar-conditional-chips` (the ctx chip opens this menu).
- Source: SDD-P rev 4 §3.3, §8.3 (P-AC-10, P-AC-11, P-AC-12). Unit P-U5.
- Design mocks: [01 collapsed desktop](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) (top bar), [02 expanded desktop](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png).

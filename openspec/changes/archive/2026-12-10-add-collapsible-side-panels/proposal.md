## Why

The chat screen shows Plan, Services, Subagents, Telemetry and the time-debugger extras all at once. The owner asked to remove that bloat: by default the user should see the chat, approvals and the composer, with every secondary panel one click away and no feature removed.

## What Changes

- Plan, Services, Subagents, Telemetry and the time-debugger extras (`tdb-bench`, `tdb-nongoal`) become non-exclusive `<details class="panel">`, closed by default.
- On wide screens (>= 60rem) the sidebar is closed by default (decision D-P1 = A), centering the chat stream (~72ch) and composer; clicking `#panels-btn` opens the sidebar with all panels folded, and the user's choice persists.
- A closed sidebar uses `hidden="until-found"` so browser find still reaches panel text.
- Panel open state persists through `onyx.ui.v1`; render of panel bodies is skipped when nothing changed.
- No server change; Services never auto-opens and has no `services_summary` (D-P4).

## Impact

- Capability: `side-panels` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css`.
- Depends on: `add-ui-state-storage`, `add-announce-queue` (panel status text is never a live region).
- Blocks: `add-session-popover`, `add-mobile-panels-drawer`, `add-forced-open-alerts`, `add-topbar-conditional-chips`.
- Server contract: none.
- Source: SDD-P rev 4 §2, §3.1, §4, §6, §11 (P-AC-01, 02, 06, 08, 19, 20, 22, 23, 24). Units P-U2, P-U3, P-U4 (wide host), P-U8, P-U9 (CSS).
- Design mocks: [01 collapsed desktop](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [02 expanded desktop](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png) (design mocks, not the final UI).

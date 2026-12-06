## Why

With panels folded, a failed background subagent, a time freeze or a pending approval could go unnoticed. Important events must surface without moving focus, without opening the sidebar or drawer under the user's reading, and without spamming assistive technology.

## What Changes

- Approvals (`#approval-dock`) are never folded; args and diff are open.
- A failed subagent job opens `#subagents-card`, raises the text counter `#panels-alerts` ("· 1 alert") on `#panels-btn`, and is announced once.
- A time freeze opens `#time-debug-bar` (unless the user closed it) and announces once.
- Services and Plan never open by force (D-P4). Forced opens are never persisted and never move focus.
- Opening the affected panel clears its alert.

## Impact

- Capability: `forced-open` (new).
- Files: `open-onyx/web/app.js`, `open-onyx/web/index.html`, `open-onyx/web/styles.css`.
- Depends on: `add-announce-queue`, `add-collapsible-side-panels`, `add-mobile-panels-drawer`, `add-topbar-conditional-chips`.
- Blocks: none.
- Server contract: none (uses `subagents[].status`, `time_debug.frozen`, `pending_approval` already in `state`).
- Source: SDD-P rev 4 §9 (P-AC-07, 13, 14, 15, 18). Unit P-U7 (forced opens and counter).
- Design mocks: [01 collapsed desktop](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [06 mobile drawer](../../../design/add-mobile-panels-drawer/06-movil-drawer.png).

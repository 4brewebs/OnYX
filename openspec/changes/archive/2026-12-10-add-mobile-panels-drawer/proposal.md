## Why

On narrow screens the panels sidebar does not fit next to the chat, and the previous mobile tab bar competed for space. The owner chose a modal drawer opened from a "Panels" button, with no tabs.

## What Changes

- Below 60rem, the panels column lives in `<dialog id="panels-drawer">` opened with `showModal()` from `#panels-btn`; there are no mobile tabs.
- One `<aside id="side-column">` moves between `#side-host` (wide) and `#drawer-host` (narrow) on a media-query `change` event; `<details>` keep their open state and there is one `#plan-body` in the document.
- Light dismiss (`closedby="any"` with the existing fallback), focus rules, scroll lock under the modal.
- `#drawer-approval-btn` jumps from the drawer to a pending approval.

## Impact

- Capability: `panels-drawer` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css`.
- Depends on: `add-collapsible-side-panels`, `add-announce-queue` (drawer `[data-sr]`).
- Blocks: `add-forced-open-alerts` (alerts counter on `#panels-btn`).
- Source: SDD-P rev 4 §4.2, §6.3, §7, §8 (P-AC-08, P-AC-09, P-AC-13, P-AC-18). Unit P-U4 (drawer).
- Design mocks: [06 mobile drawer](../../../design/add-mobile-panels-drawer/06-movil-drawer.png), [06b mobile folded](../../../design/add-mobile-panels-drawer/06b-movil-plegado.png) (design mocks, not the final UI).

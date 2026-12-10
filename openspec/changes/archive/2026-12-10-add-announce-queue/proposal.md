## Why

Screen-reader announcements in the PWA are scattered and unreliable: `#composer-status` is a live region that is shown rather than changed, announcements inside an open modal `<dialog>` are lost because the rest of the page is inert, and nothing prevents two messages from colliding. Panels folded by default make this worse, because a hidden event (failed job, approval) must still be heard.

## What Changes

- One polite region `#sr-status` and one assertive region `#sr-alert` (`aria-live="assertive" aria-atomic="true"`, no `role="alert"`) per page, plus one `[data-sr]` polite region inside each `<dialog>`.
- One shared `announce(msg, { priority = 'normal', delayMs = 0, pinned = false })` with a two-level queue (`normal`/`high`, 200 ms window, 1 s gap after a `high` write, join up to 3, "N more updates"), flush-time modal routing and optional `ariaNotify`. `announceAlert` is its twin for the assertive region. The same function serves the On disk block.
- A closed allowlist of live regions: `#sr-status`, `#sr-alert`, `[data-sr]`, `#login-error`, `#edit-mem-error`, `#llm-modal-status`.
- `#composer-status`, `#tdb-error` and `#tdb-revert-warn` stop being live regions; `reportError` and `showTdbError` announce through `announce`.
- A static test that fails if any other element carries `aria-live` or a live role.

## Impact

- Capability: `announcements` (new).
- Files: `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css` (`.sr-only`).
- Depends on: nothing.
- Blocks: `add-forced-open-alerts`, `add-mobile-panels-drawer`, `add-topbar-conditional-chips`.
- Server contract: none.
- Source: SDD-P rev 4 §10 (P-AC-16, P-AC-17, P-AC-18), unit P-U1.
- Design mocks: none (non-visual); see [collapsed desktop mock](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png).

Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) (nearest reference; this change has no screen of its own).

## Context

`#composer-status` at `add4345` is `role="status" aria-live="polite"` and is toggled between hidden and shown (`index.html:187`, `app.js:809-820`). Guide `accessible-error-announcement`: "a live region that is shown, rather than changed, isn't announced reliably". Native modal dialogs make everything outside them inert, so a write to `#sr-status` while a modal is open is never read (guide `accessibility`: "Don't add live-region updates to inert DOM").

## Decisions (aligned with the server architect's workspace spec v3 §6.4.2, which shares this function)

- **Regions.** `#sr-status` (polite, exists) and `#sr-alert` (new, `aria-live="assertive" aria-atomic="true"`, deliberately without `role="alert"` to avoid double speech). Each `<dialog>` ends with `<div class="sr-only" data-sr aria-live="polite" aria-atomic="true">`.
- **Single function.** `announce(msg, { priority = 'normal', delayMs = 0, pinned = false } = {})`. Existing calls keep working with the defaults. `announceAlert(msg)` follows the same routing (modal `[data-sr]`, else `#sr-alert`) and enters the `high` bucket.
- **Routing resolved at flush time**, not at call time: `document.querySelector('dialog[open]:modal [data-sr]')`, else `#sr-status`.
- **Two-level queue**, 200 ms collection window. `high` is written first; pending `normal` messages are not dropped and go out in the next window at least 1000 ms after the `high` write (guide: "Delay slightly when other announcements may collide").
- **Merge.** Distinct messages of one bucket are joined with a space, up to 3; beyond that the oldest non-pinned collapse into "N more updates". `pinned: true` is never collapsed or dropped.
- **`document.ariaNotify`** when it exists is used instead of the region, never in addition.
- **Allowlist.** `#sr-status`, `#sr-alert`, `[data-sr]` in dialogs, `#login-error`, `#edit-mem-error`, `#llm-modal-status`. `#composer-status`, `#tdb-error`, `#tdb-revert-warn` lose their live attributes. The revert warning is announced only when its file count changes.
- **No transition announcements.** "Loading…", "Connecting", "Reconnecting" are never announced (guide `accessibility`).

## Guides

`accessibility` §8 Live Regions ("A single `polite` region and a single `assertive` region per page"), `accessible-error-announcement`.

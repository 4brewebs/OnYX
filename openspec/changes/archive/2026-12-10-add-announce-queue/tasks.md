## 1. Markup

- [x] 1.1 `open-onyx/web/index.html`: add `<p id="sr-status" class="sr-only" role="status" aria-live="polite">` (exists) and `<p id="sr-alert" class="sr-only" aria-live="assertive" aria-atomic="true">` at the end of `<body>`.
- [x] 1.2 `open-onyx/web/index.html`: add `<div class="sr-only" data-sr aria-live="polite" aria-atomic="true">` as last child of every `<dialog>` (`#llm-modal`, `#agents-modal`, `#trust-dialog`, `#edit-mem-modal`, approval and confirm dialogs, `#panels-drawer` when it exists).
- [x] 1.3 `open-onyx/web/index.html`: remove `role` and `aria-live` from `#composer-status`, `#tdb-error` and `#tdb-revert-warn` (`index.html:100-101`, `:187`).

## 2. Logic

- [x] 2.1 `open-onyx/web/app.js`: one shared `announce(msg, {priority='normal', delayMs=0, pinned=false})` and `announceAlert` (200 ms window, `high` first, 1000 ms gap, join up to 3, "N more updates", `pinned`, flush-time modal routing, `ariaNotify` instead of the region when present).
- [x] 2.2 `open-onyx/web/app.js`: make `reportError` and `showTdbError` call `announce`; the revert warning announces only when its file count changes.
- [x] 2.3 `open-onyx/web/app.js`: add the 30 s connection-lost alert ("Connection lost — retrying.") and the recovery ("Connection restored."), once per outage.
- [x] 2.4 `open-onyx/web/styles.css`: `.sr-only` utility if missing.

## 3. Tests (Chrome headless)

- [x] 3.1 Level H: allowlist test over a static copy of the DOM.
- [x] 3.2 Level C: `MutationObserver` on `#sr-status`, `#sr-alert`, `[data-sr]` while running scenarios S2 (approval) and network offline 35 s (T9, T10).

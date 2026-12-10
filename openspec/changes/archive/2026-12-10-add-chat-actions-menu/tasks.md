## 1. Markup and style

- [x] 1.1 `open-onyx/web/index.html`: replace `.agent-banner-actions` content with `#stop-btn` and `#chat-actions-btn`; add `#chat-actions[popover]` with the four items.
- [x] 1.2 `open-onyx/web/index.html`: move `#mode-btn` into `#composer-form` before `#driver-select`.
- [x] 1.3 `open-onyx/web/styles.css`: `.menu-popover-chat` position and forced-colors border.

## 2. Logic

- [x] 2.1 `open-onyx/web/app.js`: set `--banner-bottom` in `beforetoggle`; mode button text "Mode: BUILD|PLAN"; `renderDriverSelect` hides select and label when `drivers` is `['native']`.

## 3. Tests (Chrome headless)

- [x] 3.1 Level C: T2 inventory rows for the four actions, `#mode-btn` and `#driver-select` on E and M (360x740).

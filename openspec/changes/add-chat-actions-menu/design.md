Design mocks: [02](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png).

## Decisions

- Same popover pattern and fallback as `add-session-popover`; position fixed under the banner, with `--banner-bottom` set by one `getBoundingClientRect()` in `beforetoggle` (a CSS property cannot be derived without anchor positioning).
- Existing handlers and ids are kept (`#trace-mode-btn`, `#quick-undo-btn`, `#quick-compact-btn`, `#quick-fork-btn`, `#mode-btn`, `#driver-select`).
- Mode state in text, not colour only. Guides: `content-first-noise-reduction`, `html`, `color`.

Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [06b](../../../design/add-mobile-panels-drawer/06b-movil-plegado.png).

## Decisions

- Chips are `button`s with `hidden` toggled, not removed, so handlers (`app.js:1089` for `#trust-pill`) stay.
- Chip text is always `--ink-primary`; meaning is carried by glyph and word (`⚠ UNTRUSTED`, `⏸ t{c}/{p}` or `◀ t{c}/{p}`, `ctx 86%` plus `▲`, `Stop`/`Stop sub`). Guide `color`: "Don't use color alone to indicate state".
- Single row, under 12% of viewport height (guide `content-first-noise-reduction`).
- forced-colors block gives chips a `CanvasText` border.
- Hysteresis state lives in a module variable; no timer.

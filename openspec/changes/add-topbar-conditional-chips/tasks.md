## 1. Markup and style

- [ ] 1.1 `open-onyx/web/index.html`: add `.topbar-chips` with the four chips (hidden), `aria-controls`/`aria-expanded` on `#freeze-chip`, `popovertarget="session-menu"` on `#ctx-chip`.
- [ ] 1.2 `open-onyx/web/styles.css`: pill styles with border, glyph spacing, forced-colors border, single-row wrap rules.

## 2. Logic

- [ ] 2.1 `open-onyx/web/app.js`: `renderChips(s)` implementing the show/hide table and ctx hysteresis (show at >= 80, hide below 75).
- [ ] 2.2 `open-onyx/web/app.js`: `#freeze-chip` toggles `#time-debug-bar` and `aria-expanded`.

## 3. Tests (Chrome headless)

- [ ] 3.1 Level C: T3 forces each state via script (untrusted workspace, `/time` freeze, a script that inflates context, active agent) on E and M; measure top bar height ratio.
- [ ] 3.2 Level C: T13 captures in protanopia, achromatopsia and forced colors (reviewed by the owner).

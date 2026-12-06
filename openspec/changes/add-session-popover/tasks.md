## 1. Markup and style

- [ ] 1.1 `open-onyx/web/index.html`: add `#session-btn` and `#session-menu[popover]`; move `#llm-config-btn` (text into `#llm-config-value`), `#agents-btn`, `#tick-pill`, `#sandbox-pill`, `#vault-row`/`#vault-pill`, ctx meter (`#ctx-bar-fill`, `#ctx-label`), `#open-graph-btn`, `#theme-btn`, `#logout-btn`.
- [ ] 1.2 `open-onyx/web/styles.css`: `.menu-popover`, `.menu-item`, `.menu-info`, fixed position, forced-colors border.
- [ ] 1.3 `open-onyx/web/app.js`: `renderLlmModal` writes into `#llm-config-value`; `#theme-btn` text shows state.

## 2. Logic

- [ ] 2.1 `open-onyx/web/app.js`: popover fallback (about 25 lines) behind `Object.hasOwn(HTMLElement.prototype,'popover')`.
- [ ] 2.2 `open-onyx/web/app.js`: after closing `#llm-modal`/`#agents-modal` opened from the menu, focus `#session-btn`.

## 3. Tests (Chrome headless)

- [ ] 3.1 Level C: T7 (Enter, Esc, outside click, focus return) on E and M.
- [ ] 3.2 Level C: T8 with `delete HTMLElement.prototype.popover` via `Page.addScriptToEvaluateOnNewDocument`.

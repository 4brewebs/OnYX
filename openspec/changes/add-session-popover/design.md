Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png).

## Decisions

- **Pattern.** `popover` for transient menus (guides `content-first-noise-reduction`, `html`). Items are native `button` and `a` in tab order; no `role="menu"`, no arrow keys (heterogeneous actions, not an application menu).
- **Position.** `position: fixed` under the bar, inline-end aligned (`inset-block-start: calc(var(--topbar-h) + 4px)`). No anchor positioning (`position-area` baseline since 2026-01-13, guide `toolbar`).
- **Fallback.** Detect with `Object.hasOwn(HTMLElement.prototype, 'popover')`. Without it: no polyfill; `click` on `[popovertarget]` toggles `.is-open` and `aria-expanded`, `Escape` and outside `pointerdown` close and refocus the invoker. CSS uses `:is(:popover-open, .is-open)` and `@supports not selector(:popover-open)` to hide closed popovers.
- **Focus return.** After a modal opened from the menu closes, focus goes to `#session-btn` (SDD-P §8.3).
- **Guides.** `content-first-noise-reduction`, `html`, `toolbar` (consulted, `focusgroup` not used), `accessibility`.

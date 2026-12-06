## 1. Markup and style

- [ ] 1.1 `open-onyx/web/index.html`: add `<dialog id="panels-drawer" closedby="any">` with `#panels-drawer-close`, `#drawer-host`, `#drawer-approval-btn` (hidden by default) and a `[data-sr]` region; remove the mobile tab markup.
- [ ] 1.2 `open-onyx/web/styles.css`: drawer layout with `dvh`/`dvw`, backdrop, scroll lock, container queries, reduced-motion and forced-colors rules; delete the mobile-tab rules.

## 2. Logic

- [ ] 2.1 `open-onyx/web/app.js`: `wide.addEventListener('change', ...)` moves `#side-column` between hosts; close the drawer first; on narrow to wide set `data-sidebar="open"` and focus `#panels-btn`.
- [ ] 2.2 `open-onyx/web/app.js`: `#panels-btn` on narrow calls `panelsDrawer.showModal()` and sets `aria-haspopup="dialog"`; Esc, close button and backdrop click return focus to `#panels-btn`.
- [ ] 2.3 `open-onyx/web/app.js`: `#drawer-approval-btn` closes the drawer and focuses `#approve-btn`; show it only while an approval is pending and the drawer is open.
- [ ] 2.4 `open-onyx/web/app.js`: remove the mobile tab handlers.

## 3. Tests (Chrome headless)

- [ ] 3.1 Level C: T1 (M), T6 (1440 to 800 to 1440 resize, host switch), T7 (drawer keyboard), T9 (approval with drawer open) on M (360x740).

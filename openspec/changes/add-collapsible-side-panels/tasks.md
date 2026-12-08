## 1. Markup

- [ ] 1.1 `open-onyx/web/index.html`: wrap `#side-column` panels in `<details class="panel" data-panel="plan|services|subagents|telemetry">`; keep every existing id inside (`#plan-body`, `#services-body`, `#subagents-card`, ...).
- [ ] 1.2 `open-onyx/web/index.html`: turn the time-debugger bench and non-goal blocks into `<details class="tdb-more" data-panel="tdb-bench|tdb-nongoal">`.
- [ ] 1.3 `open-onyx/web/index.html`: add `#workspace-shell[data-sidebar="closed"]`, `#side-host`, `#panels-btn` (wide behaviour: default `aria-expanded="false"`, toggle sidebar, `aria-controls="side-column"`).

## 2. Logic

- [ ] 2.1 `open-onyx/web/app.js`: restore panel `open` from `onyx.ui.v1`; save only from the user's `toggle` (use a `userToggles` set so forced opens are not saved).
- [ ] 2.2 `open-onyx/web/app.js`: apply `hidden="until-found"`, `data-sidebar="closed"`, and `aria-expanded="false"` on wide initial load when `sidebar` is `false`; `#panels-btn` click toggles `data-sidebar`, sets/removes `hidden="until-found"` and `aria-expanded`, persists `sidebar`.
- [ ] 2.3 `open-onyx/web/app.js`: `beforematch` on `#side-host` opens the sidebar without persisting.
- [ ] 2.4 `open-onyx/web/app.js`: render signatures for Plan, Services, Subagents; Services summary shows "none" or "N lines" from `s.services` text.

## 3. Style

- [ ] 3.1 `open-onyx/web/styles.css`: summary layout, `▸` marker, `[open]` rotation, `:dir(rtl)` variant, `.panel-status`, focus ring.
- [ ] 3.2 `open-onyx/web/styles.css`: `::details-content` open animation inside `prefers-reduced-motion: no-preference`; `forced-colors` borders and `Highlight` focus.

## 4. Tests (Chrome headless)

- [ ] 4.1 Level C: T1, T2 (inventory table as data), T4, T11, T12, T15 for this capability on E and M.
- [ ] 4.2 Level H: contrast table test over computed tokens in both themes.

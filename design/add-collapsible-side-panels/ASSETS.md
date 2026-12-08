# Assets of `add-collapsible-side-panels`

OpenSpec change: `openspec/changes/add-collapsible-side-panels/` (repo root). Base commit of the code the mocks were designed against: `add4345`. Date: 2026-12-06.

These images are **design mocks** (except where a row says REAL): they show the intended UI, not the final implementation. Source and regeneration: [`_mock-src/pwa-0.2.1/`](../_mock-src/pwa-0.2.1/ASSETS.md) (`shoot.js`).

| File | Shows | Mock or real | Source (in `_mock-src/pwa-0.2.1/`) | Requirements | Serves OpenSpec changes | Base | Date | Size | sha256 |
|---|---|---|---|---|---|---|---|---|---|
| `01-escritorio-plegado.png` | Desktop chat at 1440x900 with the sidebar closed by default, centered 52rem reading column, frameless assistant replies, borderless full-bleed orbital logo, slim top bar with Panels and Session, composer, conditional chips. | mock | `app.html?v=plegado, 1440x900 @2x` | P-U2, P-U3, P-U4, P-U7, P-U9; P-AC-01, 03, 05; visual-polish | add-collapsible-side-panels, polish-pwa-visual-design (also referenced by add-session-popover, add-topbar-conditional-chips, add-forced-open-alerts, add-chat-actions-menu, add-announce-queue, add-ui-state-storage, update-chat-watchdog-timeout, add-front-test-fixtures) | `add4345` | 2026-12-08 | 948499 B (926.3 KiB) | `ecd5ed329d3a3eaf60b84b6009708ebc42a6d25e3ac37e710beb2dc1790da237` |
| `02-escritorio-desplegado.png` | Desktop chat with the sidebar opened, panels expanded, and the Session popover open (LLM, Agent, Time debugger, Sandbox, context meter, Graph link, Theme, Sign out). | mock | `app.html?v=desplegado, 1440x900 @2x, session menu opened with showPopover()` | P-U3, P-U5, P-U6; P-AC-02, 10; visual-polish | add-collapsible-side-panels, polish-pwa-visual-design (also referenced by add-session-popover and add-chat-actions-menu) | `add4345` | 2026-12-08 | 960452 B (937.9 KiB) | `701e03512664116068b21007527856c60432742119b0ec6b9d78fe4076847931` |

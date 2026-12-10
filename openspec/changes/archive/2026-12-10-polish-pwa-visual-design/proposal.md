## Why

Removing secondary controls into popovers and folding the desktop sidebar removes structural bloat, yet boxed assistant messages, triple-nested approval borders, and heavy inactive gridlines still make the PWA feel visually crowded. A pure CSS visual-polish pass brings editorial calm and precision while preserving 100% of the established Obsidian & Champagne Gold / Alabaster & Bronze color palette, the orbital `logo.jpg` brand emblem, and every protanopia-safe non-colour cue.

## What Changes

- Center the chat transcript, approval dock, and composer into an editorial reading measure (`max-inline-size: 52rem`) on wide screens when the sidebar is closed; render `.msg-assistant` framelessly on the canvas while keeping `.msg-user` softly elevated.
- Flatten visual nesting inside `#approval-dock` / `.approval-card`: replace the `.impact-banner` outer box border with a clean left accent bar and soften `.diff-viewer` to a hairline border, keeping all approval fields (tool, agent, Scent impact, args, diff, Approve, Deny) visible and expanded.
- Replace hard structural box borders with subtle surface depth, hairlines (`color-mix(in oklab, ...)`), 1 px specular top highlights (`inset 0 1px 0`), gentle ambient top radial glow (4–5% `--accent`), frosted glass popovers/composer (`backdrop-filter: blur(...)`), and `font-variant-numeric: tabular-nums` on ticks, percentages, and telemetry.
- Keep the existing orbital `/logo.jpg` emblem in `#brand-logo` and `.agent-emblem`, removing the outer CSS border/padding and scaling the image inside a circular clip (`overflow: hidden; border-radius: 50%; scale: ~1.38`) so the logo's own golden orbital ring fills the emblem edge-to-edge with no black gap, while preserving `#brand-orbit-btn` pause control and `:focus-visible` ring (WCAG 2.2.2).
- Soften inactive grid hairlines and shelf chrome in `/graph` with a subtle canvas dot matrix and soft `--gb-accent` halo on the selected cell and scrub cursor, keeping all 7 protanopia-safe border shapes, glyphs, text labels, and `.btn-approve` colors untouched.
- Add `@starting-style` and `transition-behavior: allow-discrete` entry transitions strictly inside `@media (prefers-reduced-motion: no-preference)`.

## Out of Scope

- Changing any existing color token (`--bg-*`, `--ink-*`, `--accent*`, `--emerald*`, `--amber*`, `--crimson*`, `--gb-*`, `.btn-approve`), replacing `/logo.jpg`, or relaxing contrast / protanopia non-colour requirements.
- Adding Three.js, WebGL, external libraries, bundlers, npm packages, or any server/SSE/API contract changes.
- Removing or hiding any control from `openspec/changes/add-collapsible-side-panels/inventory.md`.

## Impact

- Owner: Vitral (`0.2.1`, source `visual-polish-0.2.1` layered on SDD-P rev 4 / SDD-G rev 5).
- Capability: `visual-polish` (new).
- Files: `open-onyx/web/styles.css`, `open-onyx/web/graph.css`.
- Depends on: `add-collapsible-side-panels`, `add-topbar-conditional-chips`, `add-session-popover`, `add-chat-actions-menu`, `add-graph-lanes-grid`.
- Blocks: none.
- Server contract: none.
- Design mocks: [01 collapsed desktop](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [02 expanded desktop](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png), [06b mobile folded](../../../design/add-mobile-panels-drawer/06b-movil-plegado.png), [04 graph lanes](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [08 graph protanopia](../../../design/add-graph-lanes-grid/08-grafo-protanopia.png).

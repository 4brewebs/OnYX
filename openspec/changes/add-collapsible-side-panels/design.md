Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [02](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png).

## Context

`index.html` and `app.js` at `add4345` render every panel expanded. The control inventory (37 numbered rows, plus sub-rows 15a–15c and 22a–22c) lives in `openspec/changes/add-collapsible-side-panels/inventory.md`; each remaining control must stay reachable in at most two activations. Row 16 is removed in 0.2.1.

## Decisions

- **Pattern.** `<details>`/`<summary>`, non-exclusive (no `name` attribute), no headings or controls inside `<summary>` (guide `accordion`). Chrome (`::details-content`) animation only under `prefers-reduced-motion: no-preference` (guide `motion`: animate `translate`/`rotate`).
- **Marker.** A `::before` text glyph `▸` placed before the label, rotated 90 degrees when open; state is also exposed natively as `aria-expanded` on `summary`. Not colour dependent.
- **Host.** `#side-host` holds `#side-column` on wide screens. `matchMedia('(min-width: 60rem)')` `change` event decides the host (same breakpoint as `styles.css:684`). The narrow host is specified in `add-mobile-panels-drawer`.
- **Closed sidebar.** The script (never the static HTML) sets `hidden="until-found"` on `#side-host` when the user closes it; a `beforematch` listener reopens it without persisting (guide `search-hidden-content`). Padding goes on a child wrapper, not on the host.
- **Render signatures.** Plan, Services and Subagents compute a signature from their inputs and skip DOM writes when it is unchanged, whether the panel is open or closed (so find-in-page sees current content). Signatures are `s.plan`, `s.services`, and `JSON.stringify(bgJobs.map(j => [j.job_id, j.status, j.branch, (j.touched_files||[]).length, j.goal, j.driver]))`. The `summary` status text is written only when it differs (`if (el.textContent !== t)`).
- **Contrast.** Summary and item text uses `--ink-primary` on `--bg-surface` (measured 17.87:1 light / 16.66:1 dark). Secondary text (`.panel-status`, `.menu-label`) uses `--ink-secondary` on `--bg-surface` (8.14:1 / 8.79:1) or on `--bg-elevated` in a popover (6.90:1 / 8.19:1). `--ink-muted` on `--bg-elevated` (4.41:1 / 4.49:1) MUST NOT be used for text in popovers or the drawer. Focus ring `--accent` on `--bg-surface` is 5.64:1 / 11.55:1 (≥ 3:1). Chip text on `#freeze-chip` and `#ctx-chip` uses `--ink-primary` on `--amber-soft` (14.98:1 / 12.26:1), never `--amber` on `--amber-soft` (4.14:1, forbidden for text). `--border-strong` on `--bg-surface` (1.88:1 / 2.16:1) is decorative and is not a control boundary. VC chips use a 1.5 px solid border in `--ink-secondary`; the semantic tone is only a `*-soft` background; meaning comes from the glyph and the word. Text must meet 4.5:1 in both themes; borders and focus 3:1.
- **Guides.** `accordion`, `search-hidden-content`, `content-first-noise-reduction`, `color`, `motion`, `html`, `performance`.

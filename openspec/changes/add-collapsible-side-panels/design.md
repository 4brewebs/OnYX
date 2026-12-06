Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [02](../../../design/add-collapsible-side-panels/02-escritorio-desplegado.png).

## Context

`index.html` and `app.js` at `add4345` render every panel expanded. The inventory in SDD-P §2 has 37 controls; each must stay reachable in at most two activations.

## Decisions

- **Pattern.** `<details>`/`<summary>`, non-exclusive (no `name` attribute), no headings or controls inside `<summary>` (guide `accordion`). Chrome (`::details-content`) animation only under `prefers-reduced-motion: no-preference` (guide `motion`: animate `translate`/`rotate`).
- **Marker.** A `::before` text glyph `▸` placed before the label, rotated 90 degrees when open; state is also exposed natively as `aria-expanded` on `summary`. Not colour dependent.
- **Host.** `#side-host` holds `#side-column` on wide screens. `matchMedia('(min-width: 60rem)')` `change` event decides the host (same breakpoint as `styles.css:684`). The narrow host is specified in `add-mobile-panels-drawer`.
- **Closed sidebar.** The script (never the static HTML) sets `hidden="until-found"` on `#side-host` when the user closes it; a `beforematch` listener reopens it without persisting (guide `search-hidden-content`). Padding goes on a child wrapper, not on the host.
- **Render signatures.** Plan, Services and Subagents compute a signature from their inputs and skip DOM writes when it is unchanged (SDD-P §11).
- **Contrast.** Summary text uses `--ink-primary`; secondary text must meet 4.5:1 on its background in both themes; borders and focus 3:1 (SDD-P §6.4).
- **Guides.** `accordion`, `search-hidden-content`, `content-first-noise-reduction`, `color`, `motion`, `html`, `performance`.

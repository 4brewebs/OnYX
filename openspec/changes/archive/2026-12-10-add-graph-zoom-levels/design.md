Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png), [07](../../../design/add-graph-lanes-grid/07-movil-grafo.png).

## Decisions

- **Levels.** Z1 `--col-w: 3.25rem`, all runs collapsed (`expandedRuns` ignored, not erased), glyph plus counter. Z2 `7.5rem`, runs collapsed except `expandedRuns`, glyph plus tool plus state. Z3 `12rem`, all runs expanded, second line "#{seq} · t{tick}" plus badges as text.
- **No CSS scale.** Only column width and cell detail change.
- **Wheel and pinch.** Ctrl/Cmd+wheel and pinch accumulate `deltaY`; each ±240 changes one level. The unconditional `preventDefault` at `graph.js:739` is removed in this mode only (it stays inside Classic).
- **Toolbar** is `role="toolbar"` structure without roving tabindex (`focusgroup` has limited availability; guide `toolbar`); few buttons, plain Tab.
- **Transition.** No layout animation; an optional 120 ms opacity fade only under `prefers-reduced-motion: no-preference`. No View Transitions (guide `same-document-transitions` consulted, not applied: thousands of nodes).
- **Persistence.** `onyx.graph.v1.zoom`.

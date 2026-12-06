Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

## Decisions

- **Viewport gotcha.** Without `<meta name="viewport">`, headless Chrome keeps `innerWidth` at 980 (verified with Chrome 156 on 2026-12-06); level H pages carry it. Mobile profile: `Emulation.setDeviceMetricsOverride({width:360,height:740,deviceScaleFactor:3,mobile:true})` plus `Emulation.setTouchEmulationEnabled`; throttling with `Emulation.setCPUThrottlingRate({rate:4})`.
- **Other emulation.** `Emulation.setEmulatedMedia` for `forced-colors` and `prefers-reduced-motion`; `Emulation.setEmulatedVisionDeficiency` for `protanopia` and `achromatopsia`; theme via `localStorage onyx_theme`.
- **Scenarios are data**, not code: the scripted model replies per turn. The Python stdlib fake-model server and the Rust driver belong to the harness change.
- **Location.** Everything lives under `open-onyx/web/tests/`; keeping that directory out of the binary is the harness change's convention (`add-front-browser-tests-chrome`).
- **Guides.** `performance`, `identify-inp-causes`, `interaction-paint-timing`, `accessibility`.

# Proposal: serve-graph-layout-asset

**Owner:** Lince (server). **Release:** 0.2.1. **Source:** SDD-G rev 4 header ("Los dos módulos se sirven con `include_str!` y una ruta propia"), §8.4, G-U3; `SDD-workspace-panel.md` v3 U11.

## Why

Vitral's lanes graph puts its pure client model (pairing, compressed axis, `computeRuns` with K = 5, `listModel`, `neighbors`) in a separate classic script `graph-layout.js` (SDD-G G-U3), tested at Chrome level H. SDD-G says both new modules are served "con `include_str!` y una ruta propia" as a Lince contract; this change provides that route for `graph-layout.js`.

## What Changes

- New file `open-onyx/web/graph-layout.js` (initially a stub that only registers `globalThis.OnyxGraphLayout` and draws nothing).
- Embedded with `const ASSET_GRAPH_LAYOUT_JS: &str = include_str!("../web/graph-layout.js");` next to the other assets (`open-onyx/src/web.rs:78-86`).
- `GET /graph-layout.js` served publicly, with the **same headers and content type as `/app.js` and `/graph.js`**: `application/javascript; charset=utf-8`.
- `graph.html` gets a static `<script src="/graph-layout.js" defer></script>`, before `/graph-classic.js` and `/graph.js`.

**Correction to the source SDDs:** SDD-G §8.4 and `SDD-workspace-panel.md` §6.1/U12a say `text/javascript; charset=utf-8`. At add4345 every script is served as `application/javascript; charset=utf-8` (`web.rs:2394`, `:2419`; asserted by `web_serve_pwa.rs:37` and `web.rs:5663`). This change follows the code so one rule covers all scripts; switching every script to `text/javascript` would be a separate change.

Out of scope: the module's behaviour. Vitral's `graph-lanes` change (G-U3) fills the module; this change only ships a registration stub, the route, the embed and the tag.

## Capabilities

### New Capabilities

### Modified Capabilities
- `web-static-assets`: one more embedded public script.

## Impact

- Code: `open-onyx/src/web.rs` — asset consts (`:78-86`), the public asset `match` (the `"/graph.js"` arm is at `:2413`), `is_public_route` (`:3942-3958`, `"/graph.js"` at `:3950`); `open-onyx/web/graph.html`; new `open-onyx/web/graph-layout.js`.
- Tests to extend: `test_12_7b_graph_page_serves_embedded_assets_with_strict_csp` (`web.rs:5631`); `embedded_assets_are_served_with_exact_content_types` (`open-onyx/tests/web_serve_pwa.rs:31`); `hostile_static_paths_never_escape_the_embedded_assets` (`open-onyx/tests/web_serve_robustness.rs:256`).
- Dependencies: none. Lands before the front change that fills the module.
- No new crates, no `unsafe`. No CSP change (no Trusted Types policy is added).

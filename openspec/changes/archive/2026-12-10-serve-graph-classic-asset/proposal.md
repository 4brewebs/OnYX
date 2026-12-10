# Proposal: serve-graph-classic-asset

**Owner:** Lince (server). **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §U12a; SDD-G rev 4 §8.4 ("Módulo `graph-classic.js` (contrato para Lince)"), G-U12, G-U15, G-AC-25, T-G19.

## Why

Lucas decided (via Vitral, 2026-12-06 10:55 Europe/Madrid) that the v0.2.0 SVG graph is kept as a **Classic** mode, with **Lanes** as the default and a Lanes / List / Classic switch persisted in `onyx.ui.v1.graphView`. Vitral's G-U12 moves the SVG code out of `graph.js` into its own module; the server must embed and serve it. The CSP requires Trusted Types with no policy (`web.rs:88`), so the module is loaded with a static `<script src>` tag, never injected at runtime.

## What Changes

- New file `open-onyx/web/graph-classic.js` (initially a stub that only registers `globalThis.OnyxGraphClassic` and draws nothing).
- Embedded with `const ASSET_GRAPH_CLASSIC_JS: &str = include_str!("../web/graph-classic.js");` next to the other assets (`open-onyx/src/web.rs:78-86`).
- `GET /graph-classic.js` served publicly, with the **same headers and content type as `/app.js` and `/graph.js`**: `application/javascript; charset=utf-8`.
- `graph.html` gets a static `<script src="/graph-classic.js" defer></script>`, after `/graph-layout.js` (if present) and before `/graph.js`.

**Correction to the source SDDs:** SDD-G §8.4 and `SDD-workspace-panel.md` §6.1/U12a say `text/javascript; charset=utf-8`. At add4345 every script is served as `application/javascript; charset=utf-8` (`web.rs:2394`, `:2419`; asserted by `web_serve_pwa.rs:37` and `web.rs:5663`). This change follows the code so one rule covers all scripts; switching every script to `text/javascript` would be a separate change.

Out of scope: the module's behaviour. Vitral's `graph-classic-mode` change (G-U12/G-U15) fills the module; this change only ships a registration stub, the route, the embed and the tag.

## Capabilities

### New Capabilities

### Modified Capabilities
- `web-static-assets`: one more embedded public script.

## Impact

- Code: `open-onyx/src/web.rs` — asset consts (`:78-86`), the public asset `match` (the `"/graph.js"` arm is at `:2413`), `is_public_route` (`:3942-3958`, `"/graph.js"` at `:3950`); `open-onyx/web/graph.html`; new `open-onyx/web/graph-classic.js`.
- Tests to extend: `test_12_7b_graph_page_serves_embedded_assets_with_strict_csp` (`web.rs:5631`); `embedded_assets_are_served_with_exact_content_types` (`open-onyx/tests/web_serve_pwa.rs:31`); `hostile_static_paths_never_escape_the_embedded_assets` (`open-onyx/tests/web_serve_robustness.rs:256`).
- Dependencies: none. Lands before the front change that fills the module.
- No new crates, no `unsafe`. No CSP change (no Trusted Types policy is added).

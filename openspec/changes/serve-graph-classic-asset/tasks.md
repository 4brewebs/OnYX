# Tasks

## 1. Asset and route

- [ ] 1.1 Create `open-onyx/web/graph-classic.js` as a classic-script stub (`(function (root) { 'use strict'; root.OnyxGraphClassic = root.OnyxGraphClassic || {}; })(globalThis);`), add `ASSET_GRAPH_CLASSIC_JS` next to the asset consts, the `"/graph-classic.js"` arm in the public asset `match` (same response helper and content type as `"/graph.js"`), and `"/graph-classic.js"` in `is_public_route`; verify `curl -sI http://127.0.0.1:<port>/graph-classic.js` shows 200 and `application/javascript; charset=utf-8`.
- [ ] 1.2 Add the static `<script src="/graph-classic.js" defer></script>` to `open-onyx/web/graph.html` after `/graph-layout.js` (if present) and before `/graph.js`; verify the page still loads with no CSP violation in Chrome (`ONYX_REQUIRE_CHROME=1` level C smoke test once `add-front-browser-tests-chrome` exists; otherwise manual check noted in the PR).

## 2. Tests

- [ ] 2.1 Extend `test_12_7b_graph_page_serves_embedded_assets_with_strict_csp` (`web.rs:5631`) to assert the tag, the 200, the exact content type and the forbidden-sink checks for `ASSET_GRAPH_CLASSIC_JS`; verify it passes.
- [ ] 2.2 Add `/graph-classic.js` to `embedded_assets_are_served_with_exact_content_types` and to the path list of `hostile_static_paths_never_escape_the_embedded_assets` (variants such as `/graph-classic.js/..`, `/graph-classic.js%00`, `/../graph-classic.js`); verify both pass.

## 3. Verify

- [ ] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

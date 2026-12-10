# Tasks

## 1. Asset and route

- [x] 1.1 Create `open-onyx/web/workspace-panel.js` as a classic-script stub (`(function (root) { 'use strict'; root.OnyxWorkspacePanel = root.OnyxWorkspacePanel || {}; })(globalThis);`), add `ASSET_WORKSPACE_PANEL_JS` next to the asset consts, the `"/workspace-panel.js"` arm in the public asset `match` (same response helper and content type as `"/graph.js"`), and `"/workspace-panel.js"` in `is_public_route`; verify `curl -sI http://127.0.0.1:<port>/workspace-panel.js` shows 200 and `application/javascript; charset=utf-8`.
- [x] 1.2 Add the static `<script src="/workspace-panel.js" defer></script>` to `open-onyx/web/index.html` before `/app.js`; verify the page still loads with no CSP violation in Chrome (`ONYX_REQUIRE_CHROME=1` level C smoke test once `add-front-browser-tests-chrome` exists; otherwise manual check noted in the PR).

## 2. Tests

- [x] 2.1 Extend `embedded_assets_are_served_with_exact_content_types` (`open-onyx/tests/web_serve_pwa.rs:31`) to assert the tag, the 200, the exact content type and the forbidden-sink checks for `ASSET_WORKSPACE_PANEL_JS`; verify it passes.
- [x] 2.2 Add `/workspace-panel.js` to `embedded_assets_are_served_with_exact_content_types` and to the path list of `hostile_static_paths_never_escape_the_embedded_assets` (variants such as `/workspace-panel.js/..`, `/workspace-panel.js%00`, `/../workspace-panel.js`); verify both pass.

## 3. Verify

- [x] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

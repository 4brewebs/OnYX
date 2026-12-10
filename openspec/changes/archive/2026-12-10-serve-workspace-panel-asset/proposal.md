# Proposal: serve-workspace-panel-asset

**Owner:** Lince (server). **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §6.1, D-7, U7 (server part only).

## Why

Decision D-7: the chat's "On disk" front code is one shared classic script `workspace-panel.js` (`root.OnyxWorkspacePanel = { mount, pure }`), loaded by `index.html` before `app.js`. The server must embed and serve it like `app.js`.

## What Changes

- New file `open-onyx/web/workspace-panel.js` (initially a stub that only registers `globalThis.OnyxWorkspacePanel` and draws nothing).
- Embedded with `const ASSET_WORKSPACE_PANEL_JS: &str = include_str!("../web/workspace-panel.js");` next to the other assets (`open-onyx/src/web.rs:78-86`).
- `GET /workspace-panel.js` served publicly, with the **same headers and content type as `/app.js` and `/graph.js`**: `application/javascript; charset=utf-8`.
- `index.html` gets a static `<script src="/workspace-panel.js" defer></script>`, before `/app.js`.

**Correction to the source SDDs:** SDD-G §8.4 and `SDD-workspace-panel.md` §6.1/U12a say `text/javascript; charset=utf-8`. At add4345 every script is served as `application/javascript; charset=utf-8` (`web.rs:2394`, `:2419`; asserted by `web_serve_pwa.rs:37` and `web.rs:5663`). This change follows the code so one rule covers all scripts; switching every script to `text/javascript` would be a separate change.

Out of scope: the module's behaviour. Vitral's `workspace-chat-block` change (U7) fills the module; this change only ships a registration stub, the route, the embed and the tag.

## Capabilities

### New Capabilities

### Modified Capabilities
- `web-static-assets`: one more embedded public script.

## Impact

- Code: `open-onyx/src/web.rs` — asset consts (`:78-86`), the public asset `match` (the `"/graph.js"` arm is at `:2413`), `is_public_route` (`:3942-3958`, `"/graph.js"` at `:3950`); `open-onyx/web/index.html`; new `open-onyx/web/workspace-panel.js`.
- Tests to extend: `embedded_assets_are_served_with_exact_content_types` (`open-onyx/tests/web_serve_pwa.rs:31`); `embedded_assets_are_served_with_exact_content_types` (`open-onyx/tests/web_serve_pwa.rs:31`); `hostile_static_paths_never_escape_the_embedded_assets` (`open-onyx/tests/web_serve_robustness.rs:256`).
- Dependencies: none. Lands before the front change that fills the module.
- No new crates, no `unsafe`. No CSP change (no Trusted Types policy is added).

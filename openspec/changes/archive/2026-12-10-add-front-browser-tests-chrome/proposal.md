# Proposal: add-front-browser-tests-chrome

**Owner:** Lince (harness), Esclavo (the CI line). **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §6.7; decision **D-12** (Lucas, 2026-12-06 10:29 Europe/Madrid): front tests use **Chrome headless only**, no Node runner, no npm, no dual export of the assets.

## Why

The 0.2.1 front (collapsed panels, drawer, lanes grid, list view, "On disk" blocks) has its risk in focus, `<details>`, live regions, modals and the real CSP with Trusted Types. Only a real browser tests that. GitHub-hosted runners ship Chrome preinstalled, so CI can require it without new dependencies.

## What Changes

- Shared helper `open-onyx/tests/common_browser/mod.rs`: `find_chrome()`, `dump_dom(url)` (level H), `Cdp::launch()`, `Cdp::call()`, `Cdp::eval()` (level C, CDP over `--remote-debugging-pipe`, NUL-terminated JSON parsed with `serde_json`).
- Level H: `open-onyx/web/tests/*.html` pages (not embedded, not routed) load a production asset, run assertions and write `<pre id="result">` JSON; each page copies the production CSP in a `<meta http-equiv>`.
- Level C: `open-onyx/tests/web_browser.rs` drives a real `openonyx serve` (`ServeGuard`, `FakeOpenAi`); Unix only.
- Skip rule: no Chrome → print `SKIP: no chrome` and pass, unless `ONYX_REQUIRE_CHROME=1`, then fail.
- CI: `ONYX_REQUIRE_CHROME: "1"` in `.github/workflows/ci.yml`. This line is **not** in `develop` today: an earlier CI-only attempt was removed because no test read `ONYX_REQUIRE_CHROME` yet. The CI wiring lands together with the harness (the commit that adds the first test reading the variable), never before it.
- This change ships the harness plus two smoke tests (`cdp_hello_roundtrip`, `level_h_page_reports_result_and_csp_blocks_sinks`). The feature tests are written by each front change.

Out of scope: Node, npm, Puppeteer in CI (Vitral's Puppeteer scripts stay as Colorado's manual acceptance harness), Windows/macOS level C.

## Capabilities

### New Capabilities
- `ci-front-browser-tests`: how the repository runs browser tests for the PWA locally and in CI.

### Modified Capabilities

## Impact

- Code: new `open-onyx/tests/common_browser/mod.rs`, `open-onyx/tests/web_browser.rs`, `open-onyx/web/tests/` (excluded from `include_str!`). CI: one env line in `.github/workflows/ci.yml` (Esclavo), added in the same change as the harness.
- Dependencies: none. Required by Vitral's front changes (their tests use this harness) and by `serve-*-asset` smoke checks.
- No new crates (`serde_json` is already a dev/regular dependency of `open-onyx`, `open-onyx/Cargo.toml:27`), no `unsafe`.
- Push and merge of the CI line need Lucas's OK.

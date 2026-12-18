## Why

Every front change in this index needs the same things to prove its behaviour in a real browser: the same data fixtures, the same scripted chat and graph scenarios, the same device and accessibility profiles, and the same shared checks (contrast, live-region allowlist, CSP violations). Without shared assets each change would invent its own and results would not be comparable.

## What Changes

- Fixtures: F1 (small), F2 (500 concepts, 2 agents), F3 (2000 concepts, 600+ columns), F-classic, plus a hostile-label variant.
- Scenarios as data: S1 plan and 2 services; S2 `fs_edit` approval with diff; S3 failing subagent; S4 freeze and scrub; S5 300 transcript entries; S-G graph events (approval, error, rewind, stream drop and recovery).
- Profiles for the CDP driver: E (1440x900, DPR 1), M (360x740, DPR 3, mobile and touch, optional CPU x4), FC (forced colours), RM (reduced motion), protanopia and achromatopsia, both themes.
- Shared in-page checks: WCAG contrast over computed tokens, closed allowlist of live regions, `securitypolicyviolation` counter, `MutationObserver` counters.
- The browser harness itself (Chrome launch, CDP over `--remote-debugging-pipe`, level H and C plumbing, skip rule, `ONYX_REQUIRE_CHROME=1`, CI line) is NOT specified here: it is `add-front-browser-tests-chrome`.

## Impact

- Capability: `front-test-fixtures` (new). The harness capability `ci-front-browser-tests` is created by `add-front-browser-tests-chrome`.
- Files: `open-onyx/web/tests/fixtures/`, `open-onyx/web/tests/scenarios/`, `open-onyx/web/tests/checks.js` and `open-onyx/web/tests/README.md` (all under the non-embedded `web/tests/` directory).
- Depends on (server-side harness): **`add-front-browser-tests-chrome`** (Rust `common_browser`, `web_browser.rs`, level H page conventions, skip rule, CI env). Decision D-12 (owner): Chrome headless only, no Node, no npm, no Puppeteer in CI.
- Blocks: every UI change in this index (they add their scenarios on top of these assets).
- Overlap note: `add-front-browser-tests-chrome` also mentions `open-onyx/web/tests/*.html` pages. Split: it owns the harness and the page conventions; this change owns fixtures, scenario data, profiles and shared checks.
- Source: SDD-P rev 4 §15, SDD-G rev 4 §18, unit G-U3 test part.
- Design mocks: none (test assets); see [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) and [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) for the screens under test.

# Front-End Browser Test Assets (`open-onyx/web/tests/`)

Non-embedded test fixtures, scripted scenarios, shared in-page checks, and Chrome headless Level H pages.
Nothing under `open-onyx/web/tests/` is ever embedded into the `openonyx` binary (enforced by `csp_meta_in_test_pages_matches_header` in `open-onyx/tests/web_browser.rs`).

## Standard Test Profiles (CDP)

| Profile | Description | Exact CDP Calls |
|---|---|---|
| **E** | Desktop 1440×900, DPR 1 | `Emulation.setDeviceMetricsOverride({ width: 1440, height: 900, deviceScaleFactor: 1, mobile: false })` |
| **M** | Mobile 360×740, DPR 3, touch (optional CPU ×4) | `Emulation.setDeviceMetricsOverride({ width: 360, height: 740, deviceScaleFactor: 3, mobile: true })`<br>`Emulation.setTouchEmulationEnabled({ enabled: true, maxTouchPoints: 5 })`<br>Optional: `Emulation.setCPUThrottlingRate({ rate: 4 })` |
| **FC** | Forced colors (high contrast) | `Emulation.setEmulatedMedia({ features: [{ name: "forced-colors", value: "active" }] })` |
| **RM** | Reduced motion | `Emulation.setEmulatedMedia({ features: [{ name: "prefers-reduced-motion", value: "reduce" }] })` |
| **protanopia** | Red-green color vision deficiency | `Emulation.setEmulatedVisionDeficiency({ type: "protanopia" })` |
| **achromatopsia** | Full monochrome vision deficiency | `Emulation.setEmulatedVisionDeficiency({ type: "achromatopsia" })` |
| **light** | Light color scheme | `Emulation.setEmulatedMedia({ features: [{ name: "prefers-color-scheme", value: "light" }] })` |
| **dark** | Dark color scheme | `Emulation.setEmulatedMedia({ features: [{ name: "prefers-color-scheme", value: "dark" }] })` |

> **Viewport note:** Every Level H HTML page MUST include `<meta name="viewport" content="width=device-width, initial-scale=1">` so Profile M reports `innerWidth === 360` instead of Chrome's ~980px fallback layout viewport.

## Directory Layout

- `fixtures/`: deterministic graph topology fixtures (`F1.json`, `F2.json`, `F3.json`, `F-classic.json`, `hostile.json`) plus `fixtures.js` (`globalThis.OnyxTestFixtures`) for `file://` Level H pages under strict CSP.
- `scenarios/`: scripted end-to-end scenario definitions (`S1.json`..`S5.json`, `S-G.json`).
- `checks.js`: `globalThis.OnyxTestChecks` — WCAG 2.1 contrast helper (`contrastRatio`, `checkTokenContrast`), closed live-region allowlist (`checkLiveRegions`), `securitypolicyviolation` counter (`installCspCounter`), `MutationObserver` counter (`createMutationCounter`), and `PROFILES`.
- `*.html` + `*.js`: Level H test pages executed via `common_browser::run_level_h` in `open-onyx/tests/web_browser.rs`.

## Adding a Scenario or Level H Page

1. **Level H (pure JS / DOM without server):**
   - Create `open-onyx/web/tests/<name>.html` with:
     - `<meta name="viewport" content="width=device-width, initial-scale=1">`
     - The exact `<meta http-equiv="Content-Security-Policy" content="...">` matching `CSP_HEADER` in `open-onyx/src/web.rs`.
     - `<pre id="result"></pre>` and external `<script src="...">` tags only (zero inline scripts or inline styles).
   - Put the test script in `open-onyx/web/tests/<name>.js`, install `OnyxTestChecks.installCspCounter(document)`, run assertions, and write JSON `{ ok: true, cspViolations: 0, ... }` to `#result`.
   - Add a `#[test]` in `open-onyx/tests/web_browser.rs` calling `require_chrome_or_skip()` and `run_level_h(&chrome, &file_url(&page, None)?)`.
2. **Level C (live `openonyx serve` via CDP):**
   - Reference or add scenario data in `open-onyx/web/tests/scenarios/<id>.json`.
   - Add a `#[cfg(unix)] #[test]` in `open-onyx/tests/web_browser.rs` applying the relevant profile(s) from the table above and asserting `cspViolations === 0`.
3. **CI:** run `ONYX_REQUIRE_CHROME=1 cargo test -p open-onyx --test web_browser --locked` so missing Chrome fails loudly in CI while skipping cleanly on dev machines without Chrome.

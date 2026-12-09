# Tasks

## 1. Harness

- [x] 1.1 Add `open-onyx/tests/common_browser/mod.rs` with `find_chrome`, skip/require rule, `dump_dom`; verify `find_chrome_prefers_onyx_chrome_env` and `missing_chrome_skips_unless_required` (unit tests with a fake `PATH`).
- [x] 1.2 Add `open-onyx/web/tests/harness-smoke.html` (CSP meta copied from `CSP_HEADER`, writes `<pre id="result">`) and `level_h_page_reports_result_and_csp_blocks_sinks`; add `csp_meta_in_test_pages_matches_header`; verify with `ONYX_REQUIRE_CHROME=1 cargo test -p open-onyx --test web_browser --locked`.
- [x] 1.3 Add `Cdp` (launch, call, eval, drop-kill) and `cdp_hello_roundtrip` against `ServeGuard`; verify it passes and leaves no Chrome process (`pgrep -f user-data-dir=<tmp>` empty).

## 2. CI (Esclavo)

- [x] 2.1 Add `ONYX_REQUIRE_CHROME: "1"` to the test step of `.github/workflows/ci.yml` in the same change that adds the first test reading it (not as a separate earlier commit; no such CI commit exists in `develop`); verify locally with `ONYX_REQUIRE_CHROME=1 cargo test --workspace --locked`; push only with Lucas's OK, and record whether `ONYX_CHROME_FLAGS=--no-sandbox` was needed on the first run.

## 3. Docs

- [x] 3.1 Add a short "Browser tests" section to `CONTRIBUTING.md` (how to run, `ONYX_CHROME`, `ONYX_REQUIRE_CHROME`, `ONYX_CHROME_FLAGS`); verify the commands in it run as written.

## 4. Verify

- [x] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass with and without Chrome installed.

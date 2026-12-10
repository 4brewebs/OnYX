# ci-front-browser-tests Specification

## Purpose
Defines how the OnYX repository runs browser-level tests of the embedded PWA with Chrome headless, locally and in CI, without Node, npm or new crates.

## Requirements

### Requirement: Chrome discovery

The test harness SHALL use the browser named by `ONYX_CHROME` when set, otherwise the first of `google-chrome`, `google-chrome-stable`, `chromium` or `chrome` found on `PATH`, otherwise the macOS application path.

#### Scenario: Explicit browser

- **GIVEN** `ONYX_CHROME=/opt/chrome/chrome`
- **WHEN** a browser test starts
- **THEN** it launches `/opt/chrome/chrome`

### Requirement: Skip locally, fail when required

The test harness SHALL print `SKIP: no chrome` and pass a browser test when no browser is found, and SHALL fail it when `ONYX_REQUIRE_CHROME=1` is set.

#### Scenario: Developer machine without Chrome

- **GIVEN** no Chrome and `ONYX_REQUIRE_CHROME` unset
- **WHEN** `cargo test -p open-onyx --test web_browser --locked` runs
- **THEN** the tests pass and print `SKIP: no chrome`

#### Scenario: CI without Chrome

- **GIVEN** no Chrome and `ONYX_REQUIRE_CHROME=1`
- **WHEN** the browser tests run
- **THEN** they fail with a message naming the missing browser

### Requirement: CI requires the browser tests

The CI workflow SHALL run the browser tests with `ONYX_REQUIRE_CHROME=1` on Linux.

#### Scenario: Pull request

- **WHEN** CI runs on a pull request
- **THEN** `cargo test --workspace --locked` runs with `ONYX_REQUIRE_CHROME=1` and browser tests cannot be skipped

### Requirement: Isolated page tests under the production CSP

The test harness SHALL run isolated HTML test pages headless with the production Content-Security-Policy copied into the page, read their JSON result, and fail when the page reports a failure or a CSP violation.

#### Scenario: Sink violation

- **GIVEN** a test page that assigns a string to `innerHTML`
- **WHEN** the harness runs it
- **THEN** the test fails because Trusted Types blocked the assignment

### Requirement: End-to-end browser tests over a CDP pipe

On Unix the test harness SHALL drive Chrome over `--remote-debugging-pipe` against a real `openonyx serve`, with extra flags taken from `ONYX_CHROME_FLAGS`, and SHALL kill the browser when the test ends.

#### Scenario: Round trip

- **WHEN** `cdp_hello_roundtrip` evaluates `1 + 1` in a page served by `openonyx serve`
- **THEN** the result is 2 and no Chrome process from the test remains afterwards

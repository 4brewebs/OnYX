# Design: add-front-browser-tests-chrome

## Context

D-12 (Lucas): Chrome only. GitHub-hosted Ubuntu, Windows and macOS images include Google Chrome (checked against the official runner-images lists on 2026-12-06). Vitral verified CDP over `--remote-debugging-pipe` without WebSocket, crates or `unsafe`, and that Trusted Types is enforced. Existing helpers: `ServeGuard`, `TempWorkspace` (`open-onyx/tests/common_web/mod.rs`), `FakeOpenAi`, `Serve` (`tests/common/mod.rs`).

## Decisions

- Level H command: `chrome --headless=new --disable-gpu --no-first-run --virtual-time-budget=5000 --user-data-dir=<tmp> --dump-dom file://…` + words of `ONYX_CHROME_FLAGS`; parse `<pre id="result">` JSON with `serde_json`. The page's `<meta http-equiv="Content-Security-Policy">` copies `CSP_HEADER` (`open-onyx/src/web.rs:88`); a test asserts the copy matches the constant, so it cannot drift.
- Level C: spawn through `sh -c 'exec chrome … --remote-debugging-pipe 3<&0 4>&1'` with piped stdin/stdout; messages are NUL-terminated JSON; `Cdp::call` matches responses by `id`. CDP domains used: `Page`, `Runtime`, `DOM`, `Input`, `Emulation`, `Accessibility`, `Network`, `Log`. `#[cfg(unix)]`.
- [S] Chrome may print on fd 1 with the `3<&0 4>&1` wiring → `cdp_hello_roundtrip` settles it; fallback `4>"$FIFO"` with a named pipe.
- [S] Ubuntu runners restrict unprivileged user namespaces → CI may need `ONYX_CHROME_FLAGS=--no-sandbox`; the first CI run settles it (Esclavo).
- Discipline: one reason per test, condition waits with deadlines, no fixed sleeps, `Drop` kills Chrome.

## Risks / Trade-offs

- [Level C is Unix only] → level H runs everywhere; the Windows/macOS release jobs still run the Rust tests.

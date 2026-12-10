## 1. Logic

- [x] 1.1 `open-onyx/web/app.js` (near line 433 at `add4345`): remove the watchdog `setInterval`; add `armWatchdog()` using `clearTimeout`/`setTimeout(20000)` called from the `ping`, `state` and `open` handlers.
- [x] 1.2 `open-onyx/web/app.js`: on expiry close the stream, set the connection pill, reconnect with the current backoff.

## 2. Tests (Chrome headless)

- [x] 2.1 Level C: T10 (offline 35 s) and T17 (120 s idle with CDP `Network.enable`, list requests) on E and M.

Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png) (connection pill).

## Decisions

- Guide `performance`: "DON'T block the thread with recurring timers: Avoid heavy polling with `setInterval`". The single-shot `setTimeout` is re-armed by each `ping` (20 s window against the server's 5 s keepalive, `web.rs:3066-3075`).
- On expiry: close the `EventSource`, mark the pill "Reconnecting", reopen with the existing backoff; do not issue probe requests on a timer.
- Test: `rg -n "setInterval" open-onyx/web/app.js` must show no new use.

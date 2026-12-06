## 1. Logic

- [ ] 1.1 `open-onyx/web/graph.js`: `openStream`, `armDeadline` (45 s, one-shot), backoff with jitter, probe, 401 message, cap detection.
- [ ] 1.2 `open-onyx/web/graph.js`: `pagehide`, `visibilitychange`, `online`/`offline` handling as above.
- [ ] 1.3 `open-onyx/web/graph.js`: coalescing with `requestAnimationFrame`, `lastData` skip, `milestones` event listener and single fallback fetch, unknown events ignored.
- [ ] 1.4 `open-onyx/web/graph.js`: connection announcements via `#gb-sr-status` ("Graph stream lost — retrying." once per outage after 30 s; "Graph stream restored.").
- [ ] 1.5 Remove every `setInterval` from `open-onyx/web/graph.js`.

## 2. Tests (Chrome headless)

- [ ] 2.1 Level C: G-AC-12 (60 s outage with observed 1, 2, 4, 8, 16, 30 s ±20%), G-AC-13 (100 identical frames, 0 grid mutations), frozen-server deadline at 45 s, `rg -n "setInterval" open-onyx/web/graph.js` equals 0, G-AC-23 (workspace event ignored).

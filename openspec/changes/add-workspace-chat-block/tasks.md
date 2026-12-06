## 1. Asset behaviour

- [ ] 1.1 `open-onyx/web/workspace-panel.js` (stub from `serve-workspace-panel-asset`; classic script, `OnyxWorkspacePanel = { mount, pure }`): pure helpers `sameRev`, `classifyDiffLine`, `safeLabel`, `runAnnounceKey`, `runAnnounceText`, `lastRunAnnouncer`, `reasonText`, `headline`, `rowSig`, `Generation`, `lruCache`.

## 2. Chat integration

- [ ] 2.1 `open-onyx/web/app.js` (near `:172`): create `#ws-current-slot` between `historyContainer` and `liveSlot`.
- [ ] 2.2 `open-onyx/web/app.js`: `placeWorkspaceBlocks()` at the end of `renderMessages` and after each `workspace` event; idempotent, focus-preserving, root-only.
- [ ] 2.3 `open-onyx/web/app.js` (`connectSse`, `:375-400`): `es.addEventListener('workspace', ...)`; `boot` change clears caches and maps.
- [ ] 2.4 `open-onyx/web/app.js`: lazy body on `toggle`, destroy on close; file rows with `rowSig`; diff viewer built in a `DocumentFragment`; redaction spans.
- [ ] 2.5 `open-onyx/web/app.js`: cursor scrub coalescing (200 ms stable), `Generation` aborts, LRU of 16; error texts and `AbortSignal.any([ctrl.signal, AbortSignal.timeout(8000)])`.
- [ ] 2.6 `open-onyx/web/app.js`: `lastRunAnnouncer` fed from `renderState`, pinned announcements.

## 3. Style

- [ ] 3.1 `open-onyx/web/styles.css`: `.ws-block`, `.ws-file`, `.ws-diff`, `.ws-redacted`, forced-colors borders, 44x44 touch targets, `overflow-wrap: anywhere` on paths, no animation.

## 4. Tests (Chrome headless)

- [ ] 4.1 Level H: pure helper tables for `workspace-panel.js`.
- [ ] 4.2 Level C: closed block fetches nothing; open/close destroys; redacted mark accessible name; announcer silent on scrub and reload; E and M (360x740) layout; no `securitypolicyviolation`.

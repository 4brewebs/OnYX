Design mocks: [03](../../../design/add-workspace-chat-block/03-chat-on-disk.png).

## Where it does NOT go

Not in the graph, not in the sidebar or drawer as `details.panel`, not in the top bar or a popover, not in `#approval-dock` (the approval has its own diff), and not as an entry of `renderedEntries.items` (`app.js:166`: it would break the prefix diff of FIX-52, `entrySig` `:1676-1682`).

## Decisions

- **Layout.** `#messages > [historyContainer, #ws-current-slot, liveSlot]`. The slot is never replaced and never inside `historyContainer`, so `replaceChildren` (`app.js:1768`) cannot detach it. The current block is updated in place and rebuilt only when the focused agent or `boot` changes.
- **Keys.** `diskBlocks` and `diskOpen` are in-memory maps keyed `${agentId}:${boot}:${rev}` (two revisions can share an `anchor_tick`). A different `boot` clears both. They are not stored in `onyx.ui.v1`.
- **Re-placement preserves focus.** Remember the focused element, move blocks only when misplaced, restore with `focus({preventScroll:true})`; use `moveBefore()` when supported (guide `persistent-top-layer-ui`, feature-detected).
- **Lazy.** First request on `toggle` to open; the `workspace` SSE event refreshes only open blocks (coalesced 200 ms). No polling.
- **Never forced open**, never counted in the Panels alert counter, never announced on arrival.
- **Redaction.** The client trusts `redacted:true` and the exact token `██ redacted`; it wraps each occurrence in `<span class="ws-redacted" aria-label="redacted">` and never re-detects secrets. In forced-colors the span has a `CanvasText` border. A plain-text banner "Secrets redacted in this view" precedes the viewer (not a live region).
- **Diff lines.** `div.diff-line` per raw line with sign; sign column bold, add = 3px solid inline-start border, delete = 3px dashed; no `line-through`.
- **Guides.** `html` (details for inline expansion), `accordion`, `color`, `accessible-error-announcement`, `defer-rendering-heavy-content`, `persistent-top-layer-ui`, `js` (`AbortSignal.any`/`timeout`), `security` (Trusted Types).

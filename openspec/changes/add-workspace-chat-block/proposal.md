## Why

The user needs to see what the agent changed on disk without leaving the chat. The old graph tried to carry this; the owner moved it to the chat as an "On disk" block per tick. The server side (git-backed status and diff, events, redaction) is specified and owned by the server architect; this change is only the client.

## What Changes

- One current `<details class="ws-block ws-current">` in a fixed slot `#ws-current-slot` and one `<details class="ws-block tick-disk">` per history entry, placed after the matching transcript entry. Only when the focused agent is root.
- Closed blocks render nothing and fetch nothing; the body and diffs are built on open and destroyed on close.
- Diffs render with `createElement` and text nodes, sign included, with a visible, non-colour `██ redacted` mark.
- Announcement of test-run outcomes through the shared `announce` (pinned), never on scrub or reload.
- Behaviour of the shared asset `open-onyx/web/workspace-panel.js` (pure helpers plus `mount`), mounted from `app.js`.

## Impact

- Capability: `chat-workspace-disk` (new).
- Files: `open-onyx/web/app.js`, `open-onyx/web/styles.css`, `open-onyx/web/workspace-panel.js` (stub created by `serve-workspace-panel-asset`; filled here).
- Depends on (front): `add-announce-queue`, `add-collapsible-side-panels` (shared marker and tokens; the block is NOT inside the sidebar), `add-front-test-fixtures`.
- Depends on (server, not specified here; ids from the server architect's staging):
  - `serve-workspace-panel-asset`: stub `open-onyx/web/workspace-panel.js`, embed, route `/workspace-panel.js`, MIME and the static `<script>` tag in `index.html` (this change fills the stub; it does not touch `web.rs`).
  - `add-workspace-status-endpoint`: creates the capability `workspace-view` and `GET /api/v1/workspace/status` (`boot`, `rev`, `files[].fp`).
  - `add-workspace-diff-endpoint`: `GET /api/v1/workspace/diff`, the redaction constant `WS_REDACTION_MARK = "██ redacted"` and the `redacted` flag.
  - `add-workspace-sse-event`: the chat SSE `event: workspace` (`boot`, `rev`, `history[]` with `anchor_tick`); it also MODIFIES `web-chat-events`.
  - `add-workspace-refresh-triggers`: why `workspace` events arrive without polling.
  - `add-workspace-tick-view`: `?tick=N` views used while the debugger is frozen.
  - `add-last-run-state`: `last_run` in the state snapshot (MODIFIES `web-state-snapshot`).
- Blocks: none.
- Replaces skeleton: `workspace-chat-block`.
- Source: SDD-P rev 4 §12, §12.1; workspace-panel SDD v3 §6.1 to §6.4 (client part, U7).
- Design mocks: [03 chat On disk](../../../design/add-workspace-chat-block/03-chat-on-disk.png) (design mock, not the final UI).

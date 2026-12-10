# Proposal: add-workspace-sse-event

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.3.1 and §5.3.4, unit U4, plus the history ring of U2. Decisions **L-1** (SSE only, sent on connect, `(boot, rev)` compared with `!==`) and **L-2** (collapsible per-tick blocks in the chat).

## Why

The chat's "On disk" blocks must update without polling and know at which tick each change happened. The chat stream already exists; it needs one more event that carries only counts (no paths) and the history of revisions.

## What Changes

- New `event: workspace` on `GET /api/v1/events` only: sent on connect (when a result exists) and whenever `rev` changes, after the `state` frame of the same iteration.
- Payload: `schema`, `boot`, `rev`, `tick`, `cause`, `available`, `reason`, `summary` (counts only) and the whole `history` ring (≤ 128 entries, oldest first, with `anchor_tick`).
- On rewind, history entries with `tick` greater than the current session tick are dropped, and the event is sent once even if the digest did not change.
- The graph stream never carries this event.

Out of scope: the front that renders it (Vitral's `workspace-chat-block`), diff and tick view.

## Capabilities

### New Capabilities

### Modified Capabilities
- `web-chat-events`: a new event name `workspace` on the chat stream.
- `graph-stream`: states explicitly that the graph stream never carries `workspace`.

## Impact

- Code: `open-onyx/src/web.rs` — `HubState` (`:553-566`) gets `ws_version: u64` and `ws_event_json: String`; `handle_sse_stream` (`:2960-3085`, wait condition near `:3027`) also waits on `ws_version`; `open-onyx/src/workspace_view.rs` builds the event JSON and history.
- Depends on: `add-workspace-refresh-triggers`. Required by: Vitral's `workspace-chat-block`. Can run in parallel with `add-workspace-diff-endpoint`.
- Client compatibility: unknown SSE event names are ignored by `EventSource` listeners, so old pages are unaffected.
- No new crates, no `unsafe`.

# Proposal: add-workspace-refresh-triggers

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.3.2–§5.3.3, §4.2, unit U2; decision **L-1** (Lucas): refresh only through server events, recompute at the end of every tool call that may write and at every tick, no filesystem watcher.

## Why

`add-workspace-status-endpoint` only recomputes on the first request or on `fresh=1`. The chat must see disk changes right after the agent writes, without client polling and without any disk I/O on the deterministic session thread.

## What Changes

- **Tool trigger (urgent):** a new optional hook on `WorkspaceToolBridge`, called right after `push_reply` of a **root**, actually executed tool for which `is_mutating_tool(tool) || tool.starts_with("mcp__")`. Not for denials, policy errors or isolated worktrees.
- **Tick trigger:** when `publish_snapshot` sees a new `session_tick`; at most one recompute per 1000 ms, coalesced at the end of the window.
- **Rewind trigger (urgent):** when the restore epoch changes.
- A trigger during a run causes exactly one more run. No subscribers → triggers only mark the view dirty; the next chat SSE connection or status request recomputes (architect decision **D-20**, see design).
- The session thread only sets a flag and notifies a `Condvar`.

Out of scope: the SSE event and history ring (`add-workspace-sse-event`), filesystem watching (L-1: edits made outside the agent show at the next tick or on `fresh=1`).

## Capabilities

### New Capabilities

### Modified Capabilities

(`workspace-view` is introduced by `add-workspace-status-endpoint`; this change only ADDs requirements to it.)

## Impact

- Code: `open-onyx/src/workspace_view.rs` (triggers, rate limit, coalescing); `open-onyx/src/web.rs` (`publish_snapshot` at `:1609` triggers Tick/Rewind; `WebDriver::with_restore_epoch`); `onyx-workspace/src/bridge.rs` (`ToolCompletionHook`, called after `push_reply` at `:943-950`); `open-onyx/src/main.rs` serve wiring (`:1863` restore epoch, `:1878-1886` bridge builder).
- Depends on: `add-workspace-status-endpoint`. Required by: `add-workspace-sse-event`.
- No new `OnyxEvent`, system or graph attribute (§4.3). No new crates, no `unsafe`.

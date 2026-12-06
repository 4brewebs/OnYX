# Design: add-workspace-refresh-triggers

## Context

See proposal.md. At add4345: `run_session` steps the host, records the tick and calls `ui.render`, otherwise `ui.pump_idle` (`open-onyx/src/session.rs:210-358`). Serve wiring: `WorkspaceToolBridge … .wrapping(web_driver)` (`open-onyx/src/main.rs:1878-1886`); the bridge's `present` calls the web driver first (`onyx-workspace/src/bridge.rs:819-821`), then executes pending tools and pushes replies (`:822-950`; reply push at `:943-950`). "May write" predicate: `is_mutating_tool(tool) || tool.starts_with("mcp__")` (`policy.rs:234-245`, used at `bridge.rs:594`). `WebHandle::render`/`pump_idle`/`WebDriver::present` all call `publish_snapshot` (`web.rs:1159-1168`, `:1257`, `:1516-1521`). Restore epoch handle: `host.restore_epoch_handle()` (`onyx-soul-agents/src/host.rs:300`; serve `main.rs:1863`). `sse_clients: AtomicUsize` (`web.rs:661`).

## Decisions

```rust
// onyx-workspace/src/bridge.rs
pub type ToolCompletionHook = Arc<dyn Fn(&str) + Send + Sync>;
impl WorkspaceToolBridge { pub fn with_tool_completion_hook(mut self, hook: ToolCompletionHook) -> Self; }
// called with the tool name right after push_reply (bridge.rs:943-950), root executed tools only,
// only when validate_policy returned Ok; never for isolated worktrees (:832-876)
```

- The hook closure built in `main.rs` filters with the "may write" predicate and calls `watch.trigger(WsCause::Tool, tick)`.
- `publish_snapshot` triggers `Tick` when `session_tick` differs from the last value seen, and `Rewind` when the restore epoch (passed with `WebDriver::with_restore_epoch`) changes.
- Rate rules: `Tool`, `Rewind`, `Fresh`, `Initial` are urgent (run as soon as the git mutex is free); `Tick` at most once per `WS_TICK_MIN_INTERVAL_MS` = 1000, coalesced to the window end.
- **D-20 (architect, new in this change):** a status request while the watcher is dirty behaves as `fresh=1`. SDD v3 only recomputed on the next SSE connection, so a status request with no SSE client would serve a stale result. Cost: none when SSE clients exist (the view is never dirty then).
- Invariant (§4.2): `trigger` only locks, sets fields and calls `notify_one`; zero disk I/O and zero git on the session thread.

## Risks / Trade-offs

- [Anchor of the tool observation is the next tick [S]] → pinned by `history_anchor_tick_places_block_after_tool_observation` in `add-workspace-sse-event`.
- [Long `shell_exec` writing as it goes is seen only at the end] → limitation L-2, documented.
- [Sprout background writes are seen at the next tick] → L-3.

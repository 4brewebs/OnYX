# Design: add-workspace-sse-event

## Context

At add4345 `handle_sse_stream` (`open-onyx/src/web.rs:2960-3085`) starts with `last_ver = 0` (`:3010`) so the full state goes out on connect, waits on `state_cv` at most 500 ms while `version` and `stream_version` are unchanged (`:3027-3030`), writes `event: state` / `event: stream`, and `event: ping` every 5 s.

## Decisions (SDD §5.3.4, exact)

1. `HubState` gets `ws_version: u64` and `ws_event_json: String`; the watcher sets them and calls `state_cv.notify_all()` when `rev` changes (or once after a rewind truncation).
2. Keep `let mut last_ws_ver = 0u64;`. The wait condition becomes "`version`, `stream_version` **and** `ws_version` unchanged".
3. Each iteration, after `state`/`stream`, if `ws_version != last_ws_ver && ws_version > 0`: set `last_ws_ver`, clone `ws_event_json` under the lock, write `event: workspace` after the `state` frame. Because `last_ws_ver` starts at 0, the payload goes out on connect with no extra code.
4. On every subscriber connection call `watch.on_subscriber_connected()` (fires `Initial` if dirty or never computed).
5. Latency comes from the watcher's `notify_all`; the 500 ms timeout stays as a backstop only.
6. History ring: `VecDeque` capped at `WS_HISTORY_CAP` = 128, appended on each `rev` bump; truncated on `Rewind` before the recompute. Sent whole every time (client replaces, never merges).

Example frame:

```
event: workspace
data: {"schema":"onyx.web.workspace.v1","boot":"3f9a1c0d5e7b2a64","rev":8,"tick":42,"cause":"tool","available":true,"reason":null,"summary":{"files":3,"added":12,"removed":4,"hidden":0,"truncated":false},"history":[{"rev":1,"tick":0,"anchor_tick":0,"cause":"initial","available":true,"files":0,"added":0,"removed":0},{"rev":8,"tick":42,"anchor_tick":43,"cause":"tool","available":true,"files":3,"added":12,"removed":4}]}
```

## Risks / Trade-offs

- [`anchor_tick = tick + 1` assumes the observation is ingested on the next tick [S]] → pinned by a test; if it fails, fix the rule here, not in the client.
- [Bandwidth: full history per event] → ≤ 128 small entries, about one event per writing tool call.

Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png) (header status).

## Lifecycle

1. Start: `openStream()`; empty state "Waiting for the first frame…".
2. First frame: full build; "scroll to the most recent" only the first time.
3. `open`: connected; milestones arrive by `event: milestones` (R-G8); if none arrives after the first `topology`, do one fetch and never repeat.
4. Each `topology`: coalesce (store `pending = e.data`, one `requestAnimationFrame` processes the last), skip if equal to the last (`data === lastData`, also R-G6 on the server).
5. Each `ping` or `topology`: re-arm `deadline = setTimeout(reconnect, 45_000)`. Single-shot, never `setInterval` (guide `performance`).
6. `error`: `es.close()`; one probe `fetch('/api/v1/graph/milestones')`; 401 shows "Session locked — open the chat to sign in" with a link to `/` and stops; otherwise backoff 1, 2, 4 ... 30 s ±20% jitter. `EventSource` cannot read the 429; if the probe is 200 and the stream fails three times in under 2 s, show "Too many graph tabs open (max 4)".
7. `visibilitychange` hidden: close (frees the RAII guard as today); visible: reconnect now. `online`: reconnect now; `offline`: "Offline".
8. After reconnect: the first frame is the full picture; if it is not a superset, rebuild; selection, filter, zoom and `expandedRuns` are kept when their keys still exist.

Historical mode: the stream stays open and updates only `liveTopology`/`liveTick`.

Validation: `schema` must be `onyx.graph.topology.v1`; unknown `event:` values are ignored.

Guides: `performance`, `js`, `break-up-long-tasks` (frames are coalesced; rebuild chunking is in `add-graph-live-render-budget`).

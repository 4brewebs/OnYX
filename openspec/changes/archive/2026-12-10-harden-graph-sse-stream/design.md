# Design: harden-graph-sse-stream

## Context

`publish_live_graph` (`open-onyx/src/web.rs:811-819`) bumps `graph_state.version` and notifies on every call. `handle_graph_sse` waits on `graph_cv` up to `GRAPH_SSE_KEEPALIVE_SECS` = 15 (`:57`, `:3146-3150`), sends the live `topology_json` (`Arc<str>`, `graph_proj.rs:132`) when the version changes (`:3155`), else a keep-alive (`sse_keepalive_frame` `:3086-3088`). The 429 (`:3104-3117`) uses `write_json_error` with `Retry-After: 5` (FIX-15). `rg 'retry:' open-onyx/src/web.rs` finds no SSE `retry:` field.

## Decisions

- R-G6 at publish level (not per subscriber): compare the new `topology_json` with `graph_state.live`'s under the lock; equal → return without bump/notify. Same observable behaviour as Rev-2's per-subscriber idea, fewer wake-ups. Comment the "same tick only" caveat in code.
- R-G7: write `retry: 3000\n\n` right after the head; 429 via a variant of `write_json_error` that accepts extra JSON fields (`retry_after`) and the `Retry-After: 3` header. The 429 test assertions at `web.rs:5612-5618` (`test_12_7_graph_security_auth_csp_and_subscriber_limit`, starts at `:5556`) are updated, not deleted.
- R-G8: each subscriber keeps a digest (blake3) of its last sent milestones body; on every loop wake (frame or 15 s timeout) recompute the body and send `event: milestones` if the digest differs. Also sent once on connect. A "trigger the wake" helper for tests is allowed (e.g. a publication).
- R-G10: enforced by a strict allowlist test.

## Risks / Trade-offs

- [Milestone change shows up to 15 s late] → limitation L-14; accepted (D-19).
- [Only same-tick repeats are suppressed] → limitation L-13.

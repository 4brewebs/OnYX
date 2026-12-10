# Proposal: harden-graph-sse-stream

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 unit U10, contracts **R-G6, R-G7, R-G8, R-G10**; decisions **D-17** (429 body uses `retry_after`) and **D-19** (milestones pushed on the graph stream, so the client never polls them; D-G3 closed).

## Why

The new graph front must not poll and must not repaint for frames that carry nothing new. Today the server republishes identical frames, sends no reconnection hint, gives a 429 that only has a text `error`, and milestones are only available by request.

## What Changes

- **R-G6:** a publication whose topology JSON is byte-equal to the current live frame does not bump the version nor wake subscribers. (The JSON contains `tick`, so this only removes repeats within the same tick.)
- **R-G7:** `retry: 3000` once right after the 200 headers; the 429 gets `{"error":"too_many_subscribers","message":"…","retry_after":3}` and `Retry-After: 3` (today `Retry-After: 5`).
- **R-G8:** `event: milestones` (same body as `GET /api/v1/graph/milestones`) on connect and whenever the list changes, detected on each loop wake (≤ 15 s late).
- **R-G10:** the graph stream emits only `topology`, `ping`, `milestones`.

Out of scope: topology fields (`add-graph-topology-fields`); any client code.

## Capabilities

### New Capabilities

### Modified Capabilities
- `graph-stream`: frame suppression, reconnection hint, 429 body and header, milestones event, event allowlist.

## Impact

- Code: `open-onyx/src/web.rs` — `publish_live_graph` (`:811-819`), `handle_graph_sse` (`:3099-3172`; 429 at `:3104-3117`; wait at `:3146-3150`; frame read at `:3155`), `write_json_error` (`:3835`) or an equivalent that adds fields, `graph_milestones_response` (`:3208`). Milestones store: `open-onyx/src/pack.rs:354`, `:746` (no creation hook exists).
- New test file `open-onyx/tests/web_graph_contract.rs`.
- Dependencies: none. Parallel with `add-graph-topology-fields`. Required by Vitral's graph SSE client (SDD-G §14).
- `EventSource` cannot read a 429 body (SDD-G §14.1); body and header serve other clients and diagnostics.
- No new crates, no `unsafe`.

# Proposal: add-graph-topology-fields

**Owner:** Lince (server contract of the graph). **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 unit U10, contracts **R-G1..R-G5** and the report-only test **R-G9**; decisions **D-14** (runs/streaks computed on the client from server facts) and **D-17** (schema stays `onyx.graph.topology.v1`, additive only). Front counterpart: Vitral's SDD-G rev 4 §3 and his graph changes.

## Why

The 2D-lanes graph (L-4) pairs each call with its reply, puts `say`/`denied`/`tool_error` on the timeline and groups agents in sub-lanes. Today only `call`/`observe` memories carry `mem_seq`/`mem_tick`, the other kinds are indistinguishable (`kind: "other"`), there is no owner agent and no root flag on graph nodes.

## What Changes

- New optional node fields (absent when not applicable; `kind`, `lane`, `label`, `state`, `badges` and edges unchanged):
  - `mem_kind` on every memory: `call`, `observe`, `say`, `denied`, `tool_error`, `user`, `system`, or `other`;
  - `mem_seq`, `mem_tick` on **every** memory (today only call/observe);
  - `mem_tool` on `call` memories: first whitespace token of the call text, scrubbed, ≤ 64 chars;
  - `mem_agent`: smallest source id of an `agent.has_memory` edge to the memory;
  - `is_root` on agent nodes: true iff no outgoing `agent.parent` link (several roots may exist).
- Determinism kept: same graph → byte-identical JSON.
- A report-only test prints the frame size of a 2000-memory, 3-agent graph and fails only above 512 KiB (R-G9). Above the threshold, Lince opens a decision (cap or delta frames) before Vitral's lanes grid lands.
- `row`, derived `t`, `run`, `runs[]` (v2 ideas) are **not** added.

## Capabilities

### New Capabilities

### Modified Capabilities
- `graph-topology`: new optional fields; `mem_seq`/`mem_tick` extended to all memories.

## Impact

- Code: `open-onyx/src/graph_proj.rs` — `GraphNodeSummary` (`:77`), `classify` (`:217-239`), `build_node` (`:241-305`, today's `mem_seq`/`mem_tick` arm `:273-277`), pass 1 over edges (`:150-178`), `labelize` (`:340`).
- Dependencies: none. Required by Vitral's graph client model (SDD-G G-U3) and grid. Parallel with `harden-graph-sse-stream`.
- Client compatibility: additive; the v0.2.0 viewer (kept as Classic) ignores unknown fields.
- No new crates, no `unsafe`.

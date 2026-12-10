# Design: add-graph-topology-fields

## Context

At add4345: `classify` maps `agent.mem.kind` `call` → `("mem_call", 2)`, `observe` → `("mem_observe", 2)`, any other → `("other", 2)`, none → `("other", 0)` (`open-onyx/src/graph_proj.rs:230-238`). `build_node` sets `mem_seq`/`mem_tick` only in the `"mem_call" | "mem_observe"` arm (`:273-277`). Edges are collected in pass 1 (`:150-178`) and deduplicated in a `BTreeSet`. `labelize` = `scrub_secrets` + first line + `LABEL_MAX_CHARS` = 64 (`:53`, `:340-344`); there is **no** server function `safe_label` (Vitral's earlier draft named one). Root rule elsewhere: `web.rs:2022` (`is_root` iff no `rel_parent`), `web.rs:1774` picks the last root with `rfind`, so roots are not unique. `rel_parent` = `agent.parent` (`onyx-soul-agents/src/vocab.rs:167`).

## Decisions

- `GraphNodeSummary` (`:77`) gets `mem_kind: Option<&'static str>`, `mem_tool: Option<String>`, `mem_agent: Option<u64>`, `is_root: Option<bool>` with `#[serde(skip_serializing_if = "Option::is_none")]`; `mem_seq`/`mem_tick` keep their attributes and move out of the kind-specific arm (memory = has `agent.mem.kind`).
- `mem_kind` normalisation: a `match` on the stored text to `&'static str`.
- `mem_agent`: in pass 1, build `BTreeMap<dst, min src>` over edges with rel `agent.has_memory`; pass it to `build_node`.
- `is_root`: from the same pass-1 edges (agent has no outgoing `agent.parent`).
- **R-G9:** `frame_size_with_2000_memories_report` builds 3 agents + 2000 memories, prints `topology_json.len()`, asserts `<= 512 * 1024`. Report-only otherwise; if it fails, stop and escalate to Lince before Vitral's G-U12.

## Risks / Trade-offs

- [Frame growth per tick] → only memory nodes grow; measured by R-G9; limitation L-13 documents that each tick still sends a full frame.

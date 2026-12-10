Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

## Decisions

- **Pure.** No DOM, no clock, no I/O: same input, same output. DOM code lives in `graph.js`. The file is a classic script (no modules) exposing `OnyxGraphLayout`, loaded by the static `<script src="/graph-layout.js" defer>` that `serve-graph-layout-asset` adds (no dynamic script injection: Trusted Types sink; no `trustedTypes.createPolicy` in 0.2.1).
- **Event model.** `Event = { key: "${agent}:${seq}", lane: 'llm'|'calls'|'unplaced', agent, tick, seq, callId, replyId?, tool?, state, label, badges }`, ordered by `(mem_tick, mem_agent, mem_seq)`.
- **Pairing.** Per agent, in `mem_seq` order, a `call` pairs with the next memory of that agent if it is `observe`, `tool_error` or `denied`; otherwise it stays `orphan`, `running` or `waiting` depending on agent state.
- **Axis.** Columns are the ordered anchor ticks of visible items; gaps > 1 tick become a text "⋯ +N ticks" on the next header. A final "now · t{liveTick}" column exists if the live tick passes the last anchor. A pruned prefix (first visible `mem_seq` > 1) yields a text ghost cell "⋯ N earlier memories pruned".
- **Neighbours.** `neighbors(centerIds, { edges, nodes, pairOf })` groups by (direction, rel) from `edges[]` in both directions plus a synthetic `paired` group; `edges[]` already contains all directed edges, deduplicated and sorted (`graph_proj.rs:150-178`), so no new server field (no R-G11).
- **Sanitising.** Strip U+202A to U+202E, U+2066 to U+2069 and C0/C1 controls from `label` and `mem_tool`.
- **Guides.** `js`, `security` (§3.3 Trusted Types), `defer-rendering-heavy-content`.

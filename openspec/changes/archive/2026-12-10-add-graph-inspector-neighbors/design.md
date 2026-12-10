Design mocks: [04](../../../design/add-graph-lanes-grid/04-grafo-carriles.png).

## Decisions

- **Why not `GET /concept/{id}` links:** it carries only outgoing edges (`GraphConceptDetail.links`, `graph_proj.rs:119-124`); incoming ones come from `edges[]`.
- **Pure function** `neighbors(centerIds, { edges, nodes, pairOf })`; the synthetic `paired` group comes from the call/reply pairing of the model (the server does not store it).
- **Order.** Known outgoing relations first (`agent.parent`, `agent.has_tool`, `agent.requires_approval`, `agent.has_memory`), other outgoing by rel, then incoming in the same order, `paired` last; inside a group `(mem_tick ?? +∞, id)`.
- **Render.** Native grouped lists: `section#gb-neighbors > h3 + p#gb-neighbors-center[tabindex=-1] + section.gb-nb-group > h4 + ul > li > button[data-id]`. Direction is in words in the `h4` ("outgoing"/"incoming"), the arrow glyph is `aria-hidden`.
- **Missing node.** Text "concept #{id} (not in view)", not a button. Empty: "No neighbors".
- **Stability.** `neighborSig` (ids, rel, direction, counts, expanded groups); recompute on frame or selection change only; identical frames cause no mutation.
- **Mobile.** Inside the sheet; a jump initiated by the user inside an open sheet reuses it; Escape on a neighbour button does not close the Inspector.
- **Guides.** `html`, `accessibility`, `color`, `spatial-navigation`.

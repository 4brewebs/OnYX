# graph-model Specification

## Purpose
The pure client model behind every graph view: events, pairing, time axis and neighbours.

## Requirements

### Requirement: Call and reply pairing
The model SHALL pair each `call` memory with the next memory of the same agent when that memory is `observe`, `tool_error` or `denied`, producing one event with a state of `ok`, `dedup`, `error` or `denied`. A `call` without such a reply SHALL be `running` (agent acting), `waiting` (agent with an approval pending) or `orphan` (agent not active).

#### Scenario: Expected table from fixture F2
- **GIVEN** fixture F2 (500 concepts, 2 agents) loaded in a level H page under a CSP `<meta>` with `require-trusted-types-for 'script'`
- **WHEN** `buildModel` runs
- **THEN** the produced events equal the expected table generated from the fixture, including one `running`, one `waiting` and one `orphan` case

### Requirement: Ordinal compressed axis
The axis SHALL use one column per anchor tick of the visible items, SHALL expose a text gap marker "⋯ +N ticks" when two columns are more than one tick apart, SHALL mark milestone ticks with "◆", and SHALL add a "now · t{liveTick}" column when the live tick exceeds the last anchor.

#### Scenario: Gap and milestone
- **GIVEN** events at ticks 3, 4, 30 and a milestone at tick 30
- **WHEN** `axis` runs
- **THEN** the column for tick 30 has the header "◆ t30" and the text "⋯ +26 ticks"
- _Reference mock: [04-grafo-carriles.png](../../../../../design/add-graph-lanes-grid/04-grafo-carriles.png)_

#### Scenario: Pruned history
- **GIVEN** an agent whose first visible `mem_seq` is 12
- **WHEN** `axis` runs
- **THEN** the first column of that agent has a text ghost "⋯ 11 earlier memories pruned" that is not interactive

### Requirement: Incremental update equals rebuild
When a new frame has `tick` at or above the previous one and contains all previous memory ids, the model SHALL only process new ids and changed states; in every other case (rewind, fork, pruning, historical mode) it MUST rebuild fully. Both paths MUST yield the same model for the same frame.

#### Scenario: Append versus rebuild
- **WHEN** the same sequence of 30 frames is applied incrementally and by full rebuild
- **THEN** the resulting models are deeply equal

#### Scenario: Rewind
- **WHEN** a frame arrives with fewer memories than the previous one
- **THEN** the model is rebuilt and reports `rebuilt: true`

### Requirement: Neighbours from the topology edges
`neighbors(centerIds, ctx)` SHALL return groups keyed by direction (`outgoing` or `incoming`) and relation, derived from `edges[]` in both directions, plus a synthetic `paired` group for a call and its reply, ordered with known outgoing relations first, then other outgoing, then incoming, then `paired`, and ordered inside a group by `(mem_tick ?? +∞, id)`. A target missing from `nodes` SHALL be reported as "concept #{id} (not in view)".

#### Scenario: Root agent
- **GIVEN** fixture F2 and the root agent selected
- **WHEN** `neighbors` runs
- **THEN** it has a group `agent.has_memory · outgoing` and, if the agent has a tool, `agent.has_tool · outgoing`

### Requirement: Untrusted labels are neutralised
Labels and tool names MUST have control characters and bidi controls (U+202A to U+202E, U+2066 to U+2069) removed before they reach any view, and MUST only ever be placed in the DOM as text.

#### Scenario: Hostile fixture
- **GIVEN** a label `<img src=x onerror=alert(1)>` with U+202E and `\u0007`
- **WHEN** the model is built and a view renders it
- **THEN** the text appears literally, without bidi or control characters, and no `securitypolicyviolation` event fires

### Requirement: Unsupported schema is refused
A frame whose `schema` is not `onyx.graph.topology.v1` SHALL NOT replace the model; the viewer keeps the previous model and shows "Unsupported server version".

#### Scenario: Schema v2
- **WHEN** a frame with `schema: "onyx.graph.topology.v2"` arrives
- **THEN** the model is unchanged and the warning text is visible

# graph-topology Specification

## Purpose

Describes the deterministic projection of the agent graph into `onyx.graph.topology.v1` JSON consumed by the Glass-Box Graph viewer. Baseline written from `open-onyx/src/graph_proj.rs` at add4345 (v0.2.0).

## Requirements

### Requirement: Topology schema and determinism

The system SHALL project a graph to JSON with `"schema": "onyx.graph.topology.v1"`, producing byte-identical JSON for the same graph, tick and mode.

#### Scenario: Same graph, same bytes

- **WHEN** the same graph is projected twice at the same tick and mode
- **THEN** both JSON documents are byte-identical

### Requirement: Node kinds

The system SHALL classify each node as one of `workspace`, `file`, `agent`, `tool`, `mem_call`, `mem_observe` or `other`; a memory whose `agent.mem.kind` is neither `call` nor `observe` SHALL be `other`.

#### Scenario: say, denied and tool_error memories

- **WHEN** the graph contains memories of kind `say`, `denied` and `tool_error`
- **THEN** their nodes have `kind: "other"`

### Requirement: Memory sequence and tick fields

The system SHALL emit `mem_seq` and `mem_tick` only on `mem_call` and `mem_observe` nodes.

#### Scenario: Fields absent on other memories

- **WHEN** a `say` memory is projected
- **THEN** its node has no `mem_seq` and no `mem_tick`

### Requirement: Scrubbed, bounded labels

The system SHALL build node labels passed through secret scrubbing, cut at the first line and at most 64 characters.

#### Scenario: Secret in a label source

- **WHEN** a node's label source contains an API-key-like token
- **THEN** the label contains `[REDACTED]` instead of the token

### Requirement: Deduplicated directed edges

The system SHALL emit every directed edge between projected nodes as `{src, rel, dst}`, deduplicated.

#### Scenario: Parent link

- **WHEN** a subagent has an `agent.parent` link to the root
- **THEN** `edges[]` contains that edge exactly once

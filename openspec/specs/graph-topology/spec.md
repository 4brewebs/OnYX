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

### Requirement: Memory sequence and tick fields on every memory

The system SHALL emit `mem_seq` and `mem_tick` on every memory node (any node with an `agent.mem.kind` property), taken from `agent.mem.seq` and `agent.mem.tick`, and on no other node.

#### Scenario: Fields present on other memories

- **WHEN** a `say`, a `denied` and a `tool_error` memory are projected
- **THEN** each node has `mem_seq` and `mem_tick`

#### Scenario: Fields absent on non-memory nodes

- **WHEN** a file node is projected
- **THEN** it has no `mem_seq` and no `mem_tick`

### Requirement: Memory kind field

The system SHALL emit `mem_kind` on every memory node with the stored kind when it is one of `call`, `observe`, `say`, `denied`, `tool_error`, `user` or `system`, and `other` for any other value, without changing the node's `kind` or `lane`.

#### Scenario: tool_error memory

- **WHEN** a memory with `agent.mem.kind = "tool_error"` is projected
- **THEN** its node has `mem_kind: "tool_error"` and still `kind: "other"` with the same `lane` as before

#### Scenario: Unknown kind

- **WHEN** a memory with `agent.mem.kind = "thought"` is projected
- **THEN** its node has `mem_kind: "other"`

### Requirement: Tool name on call memories

The system SHALL emit `mem_tool` on memories whose `mem_kind` is `call`, equal to the first whitespace-delimited token of the call text after secret scrubbing, cut at the first line and at most 64 characters, and SHALL omit it on other nodes.

#### Scenario: fs_read call

- **WHEN** a call memory with text `fs_read {"path":"a.txt"}` is projected
- **THEN** its node has `mem_tool: "fs_read"`

#### Scenario: Observe memory

- **WHEN** an observe memory is projected
- **THEN** its node has no `mem_tool`

### Requirement: Owner agent of a memory

The system SHALL emit `mem_agent` on a memory node equal to the smallest source id among `agent.has_memory` edges whose destination is that memory, and SHALL omit it when no such edge exists.

#### Scenario: Two owner edges

- **GIVEN** agents 3 and 7 both have an `agent.has_memory` edge to memory 812
- **WHEN** the graph is projected
- **THEN** node 812 has `mem_agent: 3`

#### Scenario: Orphan memory

- **WHEN** a memory without any owner edge is projected
- **THEN** its node has no `mem_agent`

### Requirement: Root flag on agent nodes

The system SHALL emit `is_root` on every agent node, true exactly when the agent has no outgoing `agent.parent` link, and SHALL omit it on other node kinds; more than one agent MAY be root.

#### Scenario: Two parentless agents

- **GIVEN** two agents without parent links and one subagent of the first
- **WHEN** the graph is projected
- **THEN** both parentless agents have `is_root: true` and the subagent has `is_root: false`

#### Scenario: Non-agent node

- **WHEN** a file node is projected
- **THEN** it has no `is_root`

### Requirement: Additive topology contract

The system SHALL keep `"schema": "onyx.graph.topology.v1"` and leave `kind`, `lane`, `label`, `state`, `badges` and `edges` byte-identical to the previous projection for the same graph, adding only the new optional fields.

#### Scenario: Graph without memories

- **WHEN** a graph without memory or agent nodes is projected
- **THEN** the JSON is byte-identical to the add4345 projection of the same graph

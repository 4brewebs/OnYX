## ADDED Requirements

### Requirement: Zero-overhead on-demand Glass-Box Graph and diff queries

`openonyx engine` SHALL NOT compute or stream `onyx.graph.topology.v1` snapshots or Git unified diffs during normal silent execution. When the orchestrator sends `QueryGraphTopology { request_id, tick }` or `QueryWorkspaceDiff { request_id, path, tick }`, the engine MUST project the requested read-only view (current tick or historical milestone tick from `TimeDebugSnapshotStore`) and emit a matching correlated response without mutating the graph or workspace.

#### Scenario: Orchestrator inspects Glass-Box Graph on demand

- **GIVEN** a running worker in silent mode (`stream_tokens = false`) at tick 42
- **WHEN** the orchestrator sends `QueryGraphTopology { request_id: "g1", tick: Some(20) }`
- **THEN** the engine loads milestone tick 20 read-only, projects `onyx.graph.topology.v1` with `scrub_secrets` applied, and replies with `request_id: "g1"` while leaving the live cursor at tick 42

#### Scenario: Query for unavailable tick returns typed error

- **GIVEN** a worker whose vault has no milestone at tick 9999
- **WHEN** the orchestrator sends `QueryGraphTopology { request_id: "g2", tick: Some(9999) }`
- **THEN** the engine returns a correlated error (`"code": "tick_unavailable"`) and continues running unaffected

---

### Requirement: On-demand TimeFreeze, Rewind, and non-destructive Fork

The engine SHALL expose `TimeFreeze`, `Rewind`, and `Fork` commands over `onyx.engine.v1` delegating to the existing `TimeDebugState` and `PackSnapshotStore` mechanisms:
- `TimeFreeze { request_id, tick }` MUST freeze tick advancement cleanly without dropping in-flight state.
- `Rewind { request_id, tick }` MUST reconcile workspace files via Git tree checkpoints (`reconcile_rewind_effects_report`), bump `restore_epoch` (and return the incremented `branch_epoch` in `ForensicResponse` so the orchestrator's deduplication frontier isolates rewound `(agent_birth, request_seq)` counters from prior branches), and affect **only** the worker's isolated worktree — never sibling worktrees or root `HEAD`.
- `Fork { request_id, tick, target_vault_dir }` MUST copy the pack/transcript prefix up to `tick` into `target_vault_dir` without mutating the source vault; any execution resumed from a forked vault MUST declare a distinct `execution_id` (preserving `onyx-soul-agents`'s single-execution-per-id invariant).

#### Scenario: Forking a single worker out of a 50-agent fleet

- **GIVEN** worker #17 is paused via `TimeFreeze` at tick 30 while 49 sibling workers continue running in separate worktrees
- **WHEN** the orchestrator sends `Fork { request_id: "f1", tick: 15, target_vault_dir: "<new_dir>" }`
- **THEN** `<new_dir>` receives a valid `snapshots.onyxpack` truncated cleanly at tick 15, worker #17's source vault stays untouched, and sibling worktrees experience zero disruption

#### Scenario: Hostile path traversal in Fork target_vault_dir

- **GIVEN** an orchestrator sends `Fork` with `target_vault_dir` containing `..` escaping allowed vault roots or pointing to an existing non-empty directory
- **WHEN** the engine validates the target path
- **THEN** the engine rejects the command with `"code": "invalid_target_vault"` and writes zero bytes

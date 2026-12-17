## ADDED Requirements

### Requirement: Headless worker startup and ExecutionRoot binding

`openonyx engine` SHALL run an encapsulated `AgentHost` + `WorkspaceToolBridge` inside a `PlatformDriver` (`EngineDriver`) without modifying `onyx-core` or `onyx-soul-agents` tick semantics. On a fresh execution, the engine MUST execute a dedicated **tick-0 `begin_event` bootstrap step on a strictly empty graph** (before any workspace/mode/plan/LLM singleton concepts are created, satisfying `onyx_soul_agents::root::begin_event`'s `RootError::NotEmpty` invariant) using `ExecutionConfig` built from `EngineStartSpec.execution_id` and `compat_id`, so every spawned agent holds a restorable `AgentBirth`. Before emitting any `EngineEvent::ApprovalNeeded`, `EngineDriver` MUST validate the graph with `onyx_soul_agents::execution_root(graph, vocab, config)` (not only `RootSchema::identity`). To preserve deterministic offline replay despite `begin_event` being a domain event outside `RecordingBus`, the engine MUST persist a deterministic `engine.manifest.json` (`execution_id`, `compat_id`, `seed`, `agent_config`) in `vault_dir` alongside the post-begin tick snapshot.

#### Scenario: Clean stdio lifecycle with ExecutionRoot

- **GIVEN** an isolated Git worktree and valid `EngineStartSpec` piped to `openonyx engine --stdio`
- **WHEN** the worker executes tick-0 `begin_event` on an empty graph and completes a scripted goal
- **THEN** the persisted `snapshots.onyxpack` contains an `onyx.agents.root` concept matching `execution_id`, `vault_dir/engine.manifest.json` records `(execution_id, compat_id, seed)`, each agent has a canonical `AgentBirth`, and the worker emits `"type": "settled"` with `"ok": true`

#### Scenario: Stdio pipe EOF triggers clean shutdown

- **GIVEN** a running `openonyx engine --stdio` worker
- **WHEN** the parent orchestrator closes stdin (or crashes)
- **THEN** the worker detects EOF, tears down any active `ProcessJob` children, flushes incremental vault artifacts, and exits cleanly without leaving orphan processes

---

### Requirement: Multi-approval concurrent queue per worker

Unlike single-slot `openonyx serve`, `EngineDriver` SHALL track all concurrent `AgentState::WaitingApproval` requests across agents in the worker keyed by `operation_key`. An `EngineCommand::ApprovalDecision` MUST match an active `operation_key` exactly; duplicate or unknown keys MUST be ignored cleanly with a diagnostic event and MUST NOT inject duplicate `Reply` events into the kernel.

#### Scenario: Two concurrent pending approvals resolved out of order

- **GIVEN** a worker with two child agents simultaneously awaiting approval (`op_key_a` and `op_key_b`)
- **WHEN** the orchestrator approves `op_key_b` first and denies `op_key_a` second
- **THEN** each decision routes to its exact `(ConceptId, request_seq)` and neither decision is dropped or cross-wired

#### Scenario: Duplicate approval decision is rejected idempotently

- **GIVEN** `op_key_a` has already been decided and delivered to the kernel
- **WHEN** the orchestrator replays `ApprovalDecision` for `op_key_a`
- **THEN** the engine ignores the duplicate decision and emits no second `Reply`

---

### Requirement: Bounded-YOLO honesty gate and Kill Switch under 250 ms

The engine MUST enforce `autonomy_policy` monotonically on top of `WorkspacePolicy` (`Deny > Ask > Allow`, Control Plane paths unconditionally `Deny`). Any start spec requesting `L4` / unattended auto-approve on **any** host where `!caps.is_hard_fs_net_isolated(mode)` — including Windows `env+job (no-FS)` AND Linux `Landlock`/`None` (`env+pgid` when `bwrap` user namespaces are unavailable, e.g. AppArmor-restricted Ubuntu or minimal containers without `strict-container`) — MUST be refused at startup with `"code": "unconfined_auto_approve_refused"`. Upon receiving `EngineCommand::Kill`, the engine MUST trip an atomic kill signal, terminate active `ProcessJob` process trees within 250 ms, flush vault state, and emit `"type": "settled"` with `"ok": false`.

#### Scenario: Unconfined Windows or no-bwrap Linux host refuses L4 start spec

- **GIVEN** a host running `sandbox_mode = "workspace-write"` without kernel FS/net isolation (`Win32Job` `env+job (no-FS)` on Windows, or `Landlock`/`None` `env+pgid` on Linux without usable `bwrap`)
- **WHEN** an orchestrator sends `EngineStartSpec` requesting unattended `L4` auto-approve
- **THEN** the engine refuses startup with `"code": "unconfined_auto_approve_refused"` and runs zero tools

#### Scenario: Kill command halts runaway shell subprocess tree

- **GIVEN** a worker executing a long-running `shell_exec` command that spawned child processes
- **WHEN** the orchestrator sends `{"cmd": "kill", "reason": "global_kill_switch"}`
- **THEN** the entire child process tree terminates within 250 ms, the workspace remains consistent, and the worker exits cleanly

---

### Requirement: Incremental `.tr.wal` durability, hardened `PackSnapshotStore`, and offline replay parity

While running in `openonyx engine` mode, the worker SHALL append checksummed transcript records incrementally to a sibling `transcript.tr.wal` file (with `file.sync_data()`) and flush milestone `snapshots.onyxpack` frames (with `file.sync_data()`) at milestone/turn boundaries, compacting `transcript.tr.wal` atomically into canonical `ONYXTR2` (`transcript.tr`) on clean exit without altering legacy `ONYXTR1`/`ONYXTR2` wire formats. `PackSnapshotStore` MUST scan frame headers via streaming offset seeks (never loading the entire `.onyxpack` into RAM during open) and MUST enforce bounded zlib decompression (`take(raw_len + 1)` with a hard maximum cap) to prevent zip-bomb OOM. Any recorded or crash-recovered worker session MUST replay offline via `openonyx replay` (loading `engine.manifest.json` to replay tick-0 `begin_event` and recovering valid checksummed frames from `transcript.tr.wal` if present) with 0 network calls and 0 workspace disk writes, producing a bit-identical `AgentGraph` fingerprint including `onyx.agents.root` and `AgentBirth`s.

#### Scenario: Crash mid-turn preserves replayable history via `.tr.wal` and `engine.manifest.json`

- **GIVEN** a worker has completed 2 turns and is killed abruptly (`SIGKILL` / `TerminateProcess`) mid-write during turn 3, leaving a torn trailing frame in `transcript.tr.wal`
- **WHEN** `openonyx inspect` and `openonyx replay` are run against the worker's `vault_dir`
- **THEN** the loader discards only the incomplete trailing WAL frame, replays tick-0 `begin_event` from `engine.manifest.json` plus turns 1 and 2 bit-identically offline, and restoring the latest snapshot repairs any orphan tool call from turn 3 via `agent-turn-recovery`

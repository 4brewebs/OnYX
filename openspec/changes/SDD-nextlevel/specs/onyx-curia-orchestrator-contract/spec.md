## ADDED Requirements

> **Scope Note:** This specification defines the normative commercial architecture contract for **`Onyx Curia`** (short name: **`Curia`**, hexagonal onyx brand mark; separate closed-source private repository, one-time purchase, zero subscription) consuming the open-source `OnYX` / `openonyx engine` layer.

### Requirement: Multi-tenant Startup isolation and embedded ACID storage

`Onyx Curia` SHALL persist all operational state in an embedded ACID database (SQLite WAL mode + FTS5 full-text index; optional Postgres backend for team servers) where every operational entity (`projects`, `sprints`, `missions`, `mission_tasks`, `task_dependencies`, `task_notes`, `agent_leases`, `plaza_messages`, `resource_locks`, `merge_queue`, `approvals`, `audit_events`, `vault_pointers`, `agent_sboms`) is scoped by a mandatory `tenant_id`. Multiple tenants (independent startups/projects) MUST execute concurrently with isolated filesystem roots, Git worktree namespaces, scoped LLM credentials, independent budgets, and isolated Plaza channels.

#### Scenario: Two isolated startups execute 25 parallel agents each simultaneously

- **GIVEN** Tenant A ("Startup-Alpha") and Tenant B ("Startup-Beta") are active on the same `Onyx Curia` daemon (`curia-daemon`)
- **WHEN** each launches 25 parallel `openonyx engine` workers
- **THEN** Tenant A's Plaza queries, Curia Board sprints/tasks, resource locks, spend ledger, worktrees, and approval inbox NEVER expose or mutate any row, file, or secret belonging to Tenant B

---

### Requirement: Native Rust Personal/Sprint Kanban, Swimlane DAG, and Subgraph Bounded-YOLO Board ("Curia Board")

`Onyx Curia` SHALL provide a native Rust task-planning and sprint operations board inside `curia-core` backed directly by SQLite WAL (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`) — keeping `openOnyx` free of board state and requiring zero external Python or flat-JSON lock scripts:
1. **Personal & Sprint Kanban + Swimlane DAG**: The board MUST support standalone personal tasks (`mission_id IS NULL`), time-boxed sprints (`sprints`), and multi-agent mission DAGs across two synchronized views:
   - **Kanban / Sprint view**: columns by canonical state, sprint/backlog switcher, search and filters, batch proposal approval, mobile single-column view with state count bar, and **continuous `Review` triage** (marking a task `done` or returning it with feedback automatically advances to the next task in `review`).
   - **DAG Graph view**: topological layout across squad/group swimlanes backed by normalized `task_dependencies(tenant_id, task_id, depends_on_id)` edges (enabling SQLite `WITH RECURSIVE` cycle checks, dynamic `blocked` resolution, and ancestor-cone queries in sub-millisecond time), strict cycle rejection on dependency creation, automatic **transitive edge reduction** (redundant edges hidden unless an endpoint is selected), **auto-folding of ≥ 3 `done` tasks** per swimlane into a collapsible stub (`"N done"`), and persisted optional manual ordering.
2. **Asymmetric Human-in-the-Loop Lifecycle**: Every task SHALL move through canonical states `proposed`, `todo` (`blocked` computed dynamically from unfinished `task_dependencies` rows), `doing`, `waiting_for_you`, `review`, and `done`. Agents and the Parent Orchestrator MAY propose tasks/groups/dependencies, revise or withdraw unapproved `proposed` cards, start ready `todo` tasks, pause to `todo`, append `task_notes` (and safe local PNG/JPEG/GIF/WebP attachments; SVG MUST be refused), raise `waiting_for_you` questions (elevating the card to a cross-tenant/cross-sprint global notification bell), and submit `doing → review` with a mandatory summary note. Agents MUST NOT overwrite human-owned approved task descriptions, hijack tasks started by the human (`started_by = 'human'`), approve proposals (`proposed → todo`), or close tasks to `done` (`review → done`) unless explicitly authorized by an active subgraph YOLO chain.
3. **Subgraph Bounded-YOLO (`YOLO up to here` & `STOP before`)**: The human operator MAY mark any task `T` on the DAG/Sprint board as:
   - **`YOLO up to here`** (`yolo_mode = 'up_to_here'`): approves current proposals in `T`'s ancestor cone and authorizes workers under `L4` bounds to auto-complete intermediate dependencies without intermediate review, **always stopping with `T` itself in `review`** for a single human review. Any new proposal an agent links into the chain afterward MUST still wait for human approval.
   - **`STOP before`** (`yolo_mode = 'stop_before'`): authorizes completion of `T`'s dependencies and halts cleanly before starting `T`, displaying a protanomaly-safe `⬢ STOP` cue.
   Subgraph YOLO MUST unconditionally obey all `L4` preconditions (known model pricing, budget/wall caps, kernel FS sandbox confinement, `WorkspaceTrust == Trusted`, Control Plane `Deny`).
4. **Optimistic-Revision Scoped Undo & Optional Interop**: Every `mission_tasks` row SHALL carry a monotonic optimistic revision (`rev`) bumped on every mutation so human Undo/Redo safely compares expected `rev` and refuses to clobber concurrent agent updates. `curia-core` MAY export self-contained read-only HTML board snapshots and optionally import/export `kanvas.json` for external Git repo interoperability while keeping SQLite WAL as the sole source of truth.

#### Scenario: Agent cannot self-approve a proposal or close a non-YOLO task to done

- **GIVEN** an agent proposes task `AUTH-04` (`state = 'proposed'`) and later works on approved task `AUTH-03` (`yolo_mode = 'none'`)
- **WHEN** the agent attempts to transition `AUTH-04` to `todo` or `AUTH-03` directly from `doing` to `done`
- **THEN** `curia-core` rejects both transitions with an explicit authority error, preserving `AUTH-04` in `proposed` and requiring `AUTH-03` to enter `review` with a summary note for human acceptance

#### Scenario: Operator sets "YOLO up to here" on a milestone and "STOP before" on a migration node

- **GIVEN** a sprint DAG `DB-01 → DB-02 (migration) → API-03 → UI-04` where all four tasks are approved under valid `L4` preconditions
- **WHEN** the operator marks `UI-04` as `YOLO up to here` and `DB-02` as `STOP before`
- **THEN** workers complete `DB-01` automatically without intermediate review, pause cleanly before starting `DB-02` with a `⬢ STOP` escalation, and once the operator clears `DB-02`, auto-complete `API-03` and halt with `UI-04` in `review` for one final human sign-off

#### Scenario: Agent raises a question (`Waiting for you`) and surfaces across all boards

- **GIVEN** a worker executing task `PAY-02` needs a product decision and emits an `ask` note
- **WHEN** `curia-core` records the `ask`
- **THEN** `PAY-02` transitions from `doing` to `waiting_for_you`, increments the global bell counter across desktop/mobile clients above `review` items, and returns to `doing` once the operator posts a reply note

---

### Requirement: Parent Orchestrator authority and 50+ parallel agent Fleet Scheduler

Every active mission in `Onyx Curia` MUST have exactly one **Parent Orchestrator Agent** owning the mission goal, OpenSpec contract, task DAG, budget, and acceptance gates. The Fleet Scheduler SHALL support 50+ concurrent workers via bounded concurrency pools, monotonic `lease_epoch` fencing tokens, heartbeats, idempotent retries, and heterogeneous cost-aware routing (frontier models for the Parent Orchestrator and Architects; small/fast models in `guided` harness or external CLI drivers for leaf execution tasks). All inter-agent communication MUST flow through **The Plaza** (typed `Contract`, `ResourceLock`, `Handoff`, `Question`, `Blocker`, `Directive` channels) rather than unbounded $O(N^2)$ broadcast chat.

#### Scenario: Runner lease expires mid-task without duplicate execution

- **GIVEN** worker lease `epoch = 4` stops heartbeating past `expires_at`
- **WHEN** the Fleet Scheduler revokes `epoch = 4` and assigns the task to a new worker with `epoch = 5`
- **THEN** any late events or merge submissions arriving with `epoch = 4` are rejected (`409 Conflict` / fenced out) and the task resumes cleanly from its last incremental `snapshots.onyxpack` + `agent-turn-recovery`

---

### Requirement: Default Bounded-YOLO (L4) with Policy Lattice and honest security gates

`Onyx Curia` SHALL implement a strictly monotone Policy Lattice (`Tenant/Org > Team > Project > Mission > Agent`) with `Deny > Ask > Allow` precedence. `Onyx Curia` defaults to **Bounded-YOLO (`L4`)** for maximum velocity ONLY when all preconditions hold:
1. Explicit hard `max_usd` and `max_wall_secs` budget caps are configured, AND active models have known pricing (never `unknown`).
2. The target worker host satisfies `caps.is_hard_fs_net_isolated(mode)` (kernel filesystem + network sandbox confinement: `bwrap` on Linux, `sandbox-exec` on macOS, or `strict-container` everywhere; **hard-refused** on Windows `Win32Job` `env+job (no-FS)` AND on Linux `Landlock`/`None` `env+pgid` when `bwrap` userns is unavailable).
3. Workspace Trust is `Trusted`.
4. Control Plane paths remain unconditionally `Deny`, and merges pass through the Speculative Merge Arbiter + Verification Gates.

If any `L4` precondition is unmet, `Onyx Curia` MUST downgrade honestly to `L2` (`AskHighRisk`) or refuse mission launch with an actionable explanation.

#### Scenario: Bounded-YOLO pauses cleanly on budget cap

- **GIVEN** a startup mission running 40 parallel workers in `L4` with `max_usd = 5.00`
- **WHEN** cumulative verified spend reaches `$5.00`
- **THEN** the scheduler stops dispatching new turns, sends `Cancel` to active workers, preserves all sealed worktrees, and escalates a single budget-cap notification to the operator

---

### Requirement: Deterministic Risk Scoring, Device-Bound Approvals, and Exception-Only Watch/Mobile UX

Every escalated approval MUST compute a deterministic `RiskAssessment` (`Low` | `Medium` | `High` | `Critical`, `score_bp 0..=10000`) combining `onyx-scent` AST heat, `classify_merge_delta`, reversibility, sandbox badge, and cost. Because `onyx-soul-agents` rewinds `(agent_birth, request_seq)` on snapshot restore, `Onyx Curia`'s external deduplication frontier MUST scope uniqueness by `(tenant_id, operation_key, branch_epoch)` (bumping `branch_epoch` on `Rewind`, issuing a new `execution_id` on `Fork`), and MUST reject any duplicate `(tenant_id, operation_key, branch_epoch)` whose `descriptor_hash` differs from the recorded operation as a `DescriptorConflict`. Remote decisions MUST require:
- A paired device cryptographic proof (`Ed25519` or WebAuthn `P-256` Passkey) and short-lived rolling session token.
- Exact match of single-use `action_nonce`, `risk_hash`, and `now < expires_at_ms` (anti-replay; expired approvals auto-deny).
- Mandatory **step-up confirmation** (biometric / Passkey re-assertion + explicit confirm) for `Critical` actions and Global Kill Switch.
- Watch 1-tap `Approve` MUST be restricted to `Low`/`Medium` risk; `High`/`Critical` MUST escalate to phone or desktop with full diff inspection.

All UI surfaces (Desktop GPUI/Flutter, Smartphone, Smartwatch) MUST remain **silent by default** (no raw token stream wall; Glass-Box Graph, TimeFreeze, and Rewind open strictly on demand) and MUST satisfy protanomaly accessibility rules: every operational state and risk tier MUST pair colour with a distinct **shape + glyph + word** (`○ LOW / OK`, `◇ MED / ATTENTION`, `△ HIGH / ESCALATION`, `⬢ CRIT / STOP`) at WCAG AA contrast (`>= 4.5:1` text, `>= 3:1` borders/focus).

#### Scenario: Replayed or stale Watch approval is rejected safely

- **GIVEN** a mobile/watch client submits an approval decision with an already-used `action_nonce` or after `expires_at_ms`
- **WHEN** `Onyx Curia` validates the request
- **THEN** the control plane rejects it (`409 Conflict` / `410 Gone`), records an audit event, and dispatches zero tool actions

#### Scenario: Rewound worker reuses request_seq with a different tool without colliding on old approval frontier

- **GIVEN** worker `exec-42` had approval `(m1-t4:1:5, branch_epoch=0)` decided before tick 20, and the operator triggers `Rewind` to tick 10 (incrementing `branch_epoch` to `1`)
- **WHEN** the rewound branch emits `m1-t4:1:5` for a new tool call under `branch_epoch=1`
- **THEN** `Onyx Curia` records a distinct approval row under `(m1-t4:1:5, branch_epoch=1)` with its own `descriptor_hash` and `action_nonce`, while any stale replay against `branch_epoch=0` with a mismatched `descriptor_hash` is rejected as `descriptor_conflict`

#### Scenario: Watch attempts 1-tap approve on Critical governance merge

- **GIVEN** an approval for modifying `.github/workflows/release.yml` is classified `RiskTier::Critical` (`requires_step_up = true`)
- **WHEN** a watch companion sends a non-step-up quick approve
- **THEN** `Onyx Curia` rejects the quick approve with `"code": "step_up_required"` and prompts escalation on phone or desktop

---

### Requirement: Local-First one-time-purchase sovereignty and Verifiable Agent SBOM

`Onyx Curia` MUST operate 100% locally / on user-owned compute (workstation, Mac Mini, home server, VPS) with user-supplied LLM keys or local models, requiring zero mandatory vendor SaaS subscription to run missions, store sessions, or connect paired devices over LAN/Tailscale/WireGuard/HTTPS. Any optional store push relay MUST carry only end-to-end encrypted wake-up pings with zero plaintext code, diffs, or prompts. Every merge accepted by the Merge Arbiter in Phase 3+ MUST emit a tamper-evident **Agent SBOM** linked to the `audit_events` `blake3` hash chain (recording model, provider, harness mode, policy hash, prompt hash, verification gate outputs, and `ONYXTR2`/`snapshots.onyxpack` digests).

#### Scenario: Full offline operation with local models after one-time purchase

- **GIVEN** a purchased `Onyx Curia` installation configured with a local Ollama/vLLM endpoint and paired over LAN
- **WHEN** external internet access is disconnected
- **THEN** `Onyx Curia` launches multi-tenant missions, operates the local Curia Board sprints/DAG, runs parallel `openonyx engine` workers, persists all SQLite WAL/Plaza/vault records, and accepts LAN mobile/watch approvals with zero vendor cloud calls

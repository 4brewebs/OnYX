## ADDED Requirements

### Requirement: Native Rust Personal/Sprint Kanban and Swimlane DAG Engine ("Curia Board")

`curia-core` SHALL implement a native Rust task-planning, personal Kanban, and sprint DAG engine backed directly by SQLite WAL (`sprints`, `mission_tasks`, `task_dependencies`, `task_notes`) — keeping `openOnyx` free of board state and requiring zero external Python scripts or flat-JSON file locks:
1. **Personal, Sprint & Mission Scopes**: Support standalone personal cards (`mission_id IS NULL`), time-boxed sprints (`sprints` with active sprint + backlog), and multi-agent mission DAGs across two synchronized views:
   - **Kanban / Sprint View**: state columns, sprint/backlog switcher, search and filters, batch *"Approve all proposals"*, mobile single-column view with state count bar, and **continuous `Review` triage** (accepting `done` or returning with feedback immediately opens the next card in `review`).
   - **Swimlane DAG View**: topological layout per squad/group computed over normalized `task_dependencies(tenant_id, task_id, depends_on_id)` via SQLite `WITH RECURSIVE`, strict cycle rejection on edge creation, automatic **transitive edge reduction** (redundant edges hidden unless an endpoint is selected), **auto-folding of `>= 3` `done` tasks** per swimlane into a collapsible stub (`"N done"`), and persisted manual rank (`layout_order`).
2. **Asymmetric Human-in-the-Loop Lifecycle**: Canonical states are `proposed`, `todo` (`blocked` computed live from unfinished `task_dependencies`), `doing`, `waiting_for_you`, `review`, and `done`. Agents and the Parent Orchestrator MAY propose tasks/groups/edges, revise or withdraw unapproved `proposed` cards, start ready `todo` tasks, pause to `todo`, append `task_notes` (and safe content-addressed local PNG/JPEG/GIF/WebP screenshots; SVG MUST be refused), raise `waiting_for_you` questions (global notification bell sorted above `review`), and submit `doing → review` with a mandatory summary note. Agents MUST NOT overwrite approved human task descriptions (`prompt`), hijack human-started tasks (`started_by = 'human'`), approve proposals, or close tasks to `done` except inside an explicitly delegated subgraph YOLO chain.
3. **Subgraph Bounded-YOLO (`YOLO up to here` & `STOP before`)**:
   - **`YOLO up to here`** (`yolo_mode = 'up_to_here'`) on task `T`: approves current proposals in `T`'s ancestor cone and authorizes `L4`-eligible workers to auto-complete intermediate ancestors without intermediate review, **always stopping with `T` itself in `review`** for one consolidated human review. New proposals linked into the chain later by agents MUST still wait for human approval.
   - **`STOP before`** (`yolo_mode = 'stop_before'`) on sensitive task `S`: authorizes completion of `S`'s dependencies and halts cleanly before starting `S` with a protanomaly-safe `⬢ STOP` cue + dashed border.
   - Unconditionally enforces all `L4` preconditions (`is_hard_fs_net_isolated == true`, known model pricing, hard budget caps, `WorkspaceTrust == Trusted`, Control Plane `Deny`).
4. **Optimistic-`rev` Scoped Undo/Redo & Optional Interop**: Every mutation increments `mission_tasks.rev`; human Undo/Redo verifies expected `rev` and refuses to overwrite concurrent agent changes. `curia-core` MAY export a self-contained read-only HTML board snapshot and optionally import/export `kanvas.json` for external repo interop while SQLite WAL remains the sole source of truth.

#### Scenario: Cycle creation and unauthorized agent self-approval are rejected

- **GIVEN** approved task `A` depends on `B` (`A → B`) and an agent proposes task `C` (`state = 'proposed'`)
- **WHEN** an agent attempts to add dependency `B → A` (creating a cycle) or transition `C` directly to `todo` or `A` directly from `doing` to `done` without subgraph YOLO
- **THEN** `curia-core` rejects the cyclic edge via `WITH RECURSIVE` validation and rejects both state transitions with an explicit authority error, preserving `C` in `proposed` and requiring `A` to enter `review`

#### Scenario: Subgraph "YOLO up to here" combined with "STOP before" on a migration node

- **GIVEN** a sprint DAG `DB-01 → DB-02 (migration) → API-03 → UI-04` under valid `L4` preconditions
- **WHEN** the operator sets `UI-04` to `YOLO up to here` and `DB-02` to `STOP before`
- **THEN** workers complete `DB-01` automatically without intermediate review, pause cleanly before `DB-02` with a `⬢ STOP` escalation, and once the operator clears `DB-02`, auto-complete `API-03` and land `UI-04` in `review` for final human acceptance

#### Scenario: Human Undo does not clobber a concurrent agent update

- **GIVEN** the operator renames task `UI-05` (`rev` moves `3 → 4`) and a worker concurrently transitions `UI-05` to `waiting_for_you` (`rev` moves `4 → 5`)
- **WHEN** the operator presses `Ctrl+Z` (Undo expecting `rev = 4`)
- **THEN** `curia-core` detects the revision mismatch on the concurrently mutated fields, preserves the agent's `waiting_for_you` question intact, and reports an actionable conflict notice instead of silently clobbering state

#### Scenario: Hostile SVG attachment is refused on task note

- **GIVEN** an agent or user attempts to attach an `.svg` file (potentially containing script payloads) to a `task_notes` entry
- **WHEN** `curia-core` validates the attachment MIME/magic bytes
- **THEN** `curia-core` rejects the attachment with `"code": "unsupported_attachment_type"` and stores zero bytes

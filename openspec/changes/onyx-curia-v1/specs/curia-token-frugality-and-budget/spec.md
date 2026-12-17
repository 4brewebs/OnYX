## ADDED Requirements

### Requirement: Budget-Democratic Infrastructure, 85/15 Pyramid Routing, and Prompt-Cache Discipline

`Onyx Curia` SHALL provide the **exact same deterministic factory infrastructure** (4 Altitudes, Curia Board, `openonyx engine`, `TimeFreeze`, `timeline_search`, `Scent`, hardened worktrees, Speculative Merge Arbiter, Mobile/Watch approvals, Agent SBOM) identically across humble local setups and high-capital frontier fleets, with three built-in routing presets:
1. **`Bootstrap / Local-Only ($0 API)`**: runs 100 % on local models (`Ollama` / `vLLM` / `LM Studio`, explicitly tagged `LocalZeroCost`) or ultra-low-cost APIs with small hardware-matched concurrency (`1–4` workers), `guided` harness profile, and text-only steering — enabling a solo founder to operate a full software consultancy with zero cloud API spend.
2. **`Frugal Pyramid (85/15 Default)`**: routes the **Parent Orchestrator** and high-heat architectural tasks (`scent_heat_bp >= 6000`) to frontier models, while routing 80–90 % of leaf tasks to fast/cheap or local models running `openonyx engine --harness guided` (`localise → repair → validate`), escalating to frontier only after bounded retry failure or 3-way merge conflict resolution.
3. **`Frontier Fleet (High Capital)`**: scales to 20–50+ parallel workers across mixed harnesses, frontier models, and optional opt-in voice steering.

Across ALL presets, `Onyx Curia` MUST enforce:
- **Zero-Token Local Primitives**: `Scent` AST navigation, `TimeFreeze` inspection, `timeline_search` / `timeline_fts` queries, Git diffs, and `Verify-on-Edit` compilation/lint/test gates execute locally in Rust with 0 LLM tokens before re-engaging a model.
- **Plaza Anti-Broadcast Invariant**: only the Parent Orchestrator MAY publish `broadcast` Plaza directives; peer workers communicate strictly via scoped `Contract`, `ResourceLock`, `Handoff`, `Question`, and `Blocker` messages.
- **Prompt-Cache Telemetry**: `curia-core` computes per-worker and per-tenant prompt-cache hit rates (`cached_tokens / input_tokens`) and surfaces a non-colour warning (`◇ LOW CACHE`) when multi-turn efficiency falls below threshold.

#### Scenario: Humble local-only founder runs full Curia factory with $0 API spend

- **GIVEN** a solo operator configures the `Bootstrap / Local-Only` preset with a local `Ollama` endpoint (`LocalZeroCost`), concurrency `2`, voice disabled, and a kernel-confined sandbox (`bwrap` or `strict-container`)
- **WHEN** the operator launches a multi-task sprint on Curia Board with `YOLO up to here`
- **THEN** all 4 Altitudes, Curia Board DAG, `timeline_fts` divergence search, `TimeFreeze`, hardened Merge Arbiter, and Agent SBOM operate identically with `$0.00` external API spend and zero disabled infrastructure features

#### Scenario: Leaf task succeeds on local guided worker and escalates only on verified failure

- **GIVEN** a sprint has 10 leaf tasks routed to a local/cheap `guided` model with `max_retries = 1` before escalation
- **WHEN** 9 tasks pass `Verify-on-Edit` on the first pass and task #10 fails compilation twice
- **THEN** 9 tasks complete without touching the frontier model quota, and only task #10 escalates to the frontier profile carrying its compact compiler error + `Scent` impact summary

---

### Requirement: Honest Optional Pricing and Multi-Scope Hard Budget Circuit Breakers

Every tenant, sprint, and mission in `Onyx Curia` SHALL support explicit `max_usd` and `max_wall_secs` budget ceilings backed by honest optional model pricing (`Option<f64>`: unknown model pricing MUST remain `NULL` / `unknown` and MUST NEVER be coerced to `$0.00`). Reaching any active ceiling MUST trip an immediate circuit breaker:
- Stop dispatching new turns/tasks inside that scope.
- Send `EngineCommand::Cancel` to running workers in that scope.
- Preserve all sealed worktrees, incremental `.tr.wal` transcripts, and `snapshots.onyxpack` milestones.
- Emit a single high-priority escalation (`△ BUDGET CAP`) to Desktop, Mobile, and Watch.

Any remote model profile with `unknown` pricing MUST be blocked from unattended `L4` Bounded-YOLO (`L4` requires verifiable spend ceilings), whereas explicitly configured local endpoints (`Ollama`/`vLLM`/`LM Studio` tagged `LocalZeroCost`) satisfy the pricing precondition and remain gated by `max_wall_secs` and hard sandbox isolation.

#### Scenario: Mission reaches hard max_usd cap mid-sprint without runaway spend

- **GIVEN** a mission running 20 parallel workers in `L4` with `max_usd = 5.00`
- **WHEN** cumulative verified spend reaches `$5.00`
- **THEN** the scheduler dispatches zero additional LLM turns, cancels in-flight workers cleanly, preserves all worktrees, and delivers a single `△ BUDGET CAP` notification

#### Scenario: Unknown model price blocks unattended L4 launch

- **GIVEN** a custom remote model endpoint has no configured `price_in` / `price_out` (`Option<f64>::None`)
- **WHEN** a mission requests `L4` Bounded-YOLO on that model
- **THEN** `curia-core` refuses `L4` launch with `"code": "unknown_model_pricing_blocks_l4"` and offers honest downgrade to `L2` (`AskHighRisk`) or manual pricing configuration

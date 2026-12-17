## ADDED Requirements

### Requirement: Opt-in orchestrator-agnostic Plaza tools

When `EngineStartSpec.enable_plaza_tools` is `true`, `WorkspaceTools` SHALL expose four structured, orchestrator-agnostic coordination tools:
- `plaza_post(channel, topic, payload_json, ref_commit?)` — publish a typed `Contract`, `Question`, `Blocker`, or `ArtifactReady` message.
- `plaza_query(channel?, topic_prefix?, limit?)` — read bounded relevant messages (default cap `20`, max `50`).
- `plaza_claim_lock(resource_key, mode, ttl_secs)` — request an advisory file, module, or `onyx-scent` symbol lock (`read` | `write`) from the orchestrator.
- `plaza_handoff(to_squad, summary, ref_commit, touched_files)` — publish a structured handoff artifact pointer.

When `enable_plaza_tools` is `false` (default in standalone `openonyx chat`/`serve`), these tools MUST NOT appear in `WorkspaceTools::schemas()`.

#### Scenario: Worker claims a lock and posts an API contract

- **GIVEN** an engine started with `"enable_plaza_tools": true`
- **WHEN** the agent invokes `plaza_claim_lock(resource_key: "src/billing/api.rs", mode: "write", ttl_secs: 300)`
- **THEN** the engine emits `EngineEvent::PlazaOutbound` with a fresh `request_id` and pauses that tool call until the orchestrator replies with `EngineCommand::PlazaResponse { request_id, ok, body }`

#### Scenario: Plaza tools are absent in standalone openonyx

- **GIVEN** a standalone `openonyx chat` or `openonyx serve` session without `--enable-plaza`
- **WHEN** tool schemas are serialized to the LLM
- **THEN** none of `plaza_post`, `plaza_query`, `plaza_claim_lock`, or `plaza_handoff` appear in the tool list

---

### Requirement: Parent Orchestrator PlazaInbound directives and deterministic replay

An orchestrator MAY inject a Parent Orchestrator directive into a running worker via `EngineCommand::PlazaInbound { from, channel, topic, body }`. The engine SHALL deliver it strictly as a sealed `IngressEvent::Command` (scrubbed and size-bounded to `<= 8 KiB`) and record both `PlazaResponse` observations and `PlazaInbound` directives in `ONYXTR2`. Replaying the recorded `ONYXTR2` offline MUST NOT emit live `PlazaOutbound` network/stdio calls and MUST reproduce the exact same `AgentGraph` state.

#### Scenario: Parent Orchestrator redirects worker mid-mission and replays offline

- **GIVEN** a running worker receives `PlazaInbound { from: "parent-orchestrator", channel: "directive", topic: "api-v2", body: "Use UUIDv7 for invoice IDs" }`
- **WHEN** the session finishes and is replayed offline with `openonyx replay`
- **THEN** the replay consumes the recorded command and tool responses with 0 external orchestrator calls and produces an identical `AgentGraph` fingerprint

#### Scenario: Lock contention and hostile Plaza payloads

- **GIVEN** a worker calls `plaza_claim_lock` for a resource already held by another worker, or the orchestrator returns a response containing a secret pattern or exceeding `max_output_bytes`
- **WHEN** `EngineCommand::PlazaResponse` arrives
- **THEN** the engine scrubs secrets, truncates safely at a UTF-8 boundary, and delivers the structured denial (`ok: false`, holder info) to the agent so it can work on non-conflicting files or escalate

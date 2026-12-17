## ADDED Requirements

### Requirement: Engine protocol version and canonical framing

The `onyx-engine-proto` crate SHALL define the versioned wire contract `onyx.engine.v1` using line-delimited JSON (NDJSON) over `--stdio` and JSON/SSE over loopback HTTP. Every `EngineStartSpec` MUST carry `"protocol": "onyx.engine.v1"`, a valid `execution_id` matching strict ASCII charset `[A-Za-z0-9_.-]{1,128}` (**forbidding `:`**, whitespace, and control characters so `operation_key` framing is unambiguous), a non-empty `compat_id`, `workspace_root`, `vault_dir`, `goal`, `harness_mode` (`"guided"` | `"classic"` | `"free"`), `provider`, `model`, `sandbox_mode`, `sandbox_net`, `autonomy_policy`, `enable_plaza_tools` (bool), and `stream_tokens` (bool, default `false`).

#### Scenario: Valid start specification handshake

- **GIVEN** an orchestrator starts `openonyx engine --stdio` and writes a valid `EngineStartSpec` JSON line with `"protocol": "onyx.engine.v1"` and `"execution_id": "m1-t4"`
- **WHEN** the engine parses and validates the specification
- **THEN** the engine emits a single `EngineEvent` with `"type": "ready"`, echoing `execution_id`, `sandbox_badge`, `git_head`, and `trust_status`

#### Scenario: Unsupported protocol version or invalid execution_id

- **GIVEN** an orchestrator sends an `EngineStartSpec` with `"protocol": "onyx.engine.v99"`, `"execution_id": ""`, or `"execution_id": "m1:t4"` (containing `:`)
- **WHEN** the engine validates the specification
- **THEN** the engine emits `"type": "fatal_error"` with a stable machine `code` (`"unsupported_protocol"` or `"invalid_execution_id"`), performs zero workspace mutations, and exits non-zero

---

### Requirement: Silent-by-default event emission

When `EngineStartSpec.stream_tokens` is `false` (the default), the engine MUST NOT emit `"type": "token_delta"` events. The engine SHALL emit only compact structured lifecycle events (`ready`, `milestone`, `approval_needed`, `plaza_outbound`, `telemetry`, `artifact_sealed`, `settled`, `fatal_error`) unless the orchestrator dynamically sends `EngineCommand` `"cmd": "set_stream_tokens"` with `"enabled": true`.

#### Scenario: Encapsulated silent execution

- **GIVEN** an engine started with `"stream_tokens": false`
- **WHEN** a model streams 2,000 tokens across 3 tool calls and settles
- **THEN** zero `"type": "token_delta"` frames appear on stdout, while `milestone`, `telemetry`, `artifact_sealed`, and `settled` frames are emitted cleanly

#### Scenario: Dynamic on-demand stream toggle

- **GIVEN** a running worker with `"stream_tokens": false`
- **WHEN** the orchestrator sends `{"cmd": "set_stream_tokens", "enabled": true}` and later `{"cmd": "set_stream_tokens", "enabled": false}`
- **THEN** `"type": "token_delta"` events are emitted only during the enabled interval

---

### Requirement: Canonical OperationKey anchoring and secret scrubbing on approvals

Every `"type": "approval_needed"` event MUST carry:
- `operation_key` formatted strictly as `"{execution_id}:{agent_birth}:{request_seq}"` (unambiguous because `execution_id` forbids `:`; receivers SHOULD still parse defensively with `rsplitn(3, ':')` and prefer the typed fields)
- `agent_birth` (u64), `request_seq` (u64), `tick` (u64), `tool` (string), `descriptor_hash` (32-byte hex `blake3` over canonical `(tool, args, route)` so orchestrators can detect descriptor conflicts across rewinds)
- `summary` (string, `<= 120` UTF-8 chars), `args_preview` (string), `diff_preview` (optional string)
- `scent_heat_bp` (optional u32 `0..=10000`), `impacted_callers` (u32), `reversibility` (string), `sandbox_badge` (string)

All text fields (`summary`, `args_preview`, `diff_preview`, `plan_summary`, `message`) MUST pass through `scrub_secrets` before serialization and before truncation.

#### Scenario: Approval event anchors OperationKey and scrubs secrets

- **GIVEN** an agent with `execution_id = "m1-t4"`, `agent_birth = 1`, `request_seq = 7` invokes `shell_exec` whose arguments reference an API key pattern
- **WHEN** the tool requires approval
- **THEN** the engine emits `"type": "approval_needed"` with `"operation_key": "m1-t4:1:7"`, a non-empty `descriptor_hash`, zero raw secret characters in `summary` or `args_preview`, and deterministic `scent_heat_bp` when indexed

#### Scenario: Hostile oversized or malformed command frame

- **GIVEN** a peer writes a single NDJSON line exceeding `MAX_ENGINE_FRAME_BYTES` (256 KiB) or containing invalid JSON
- **WHEN** the engine reads the frame
- **THEN** the engine rejects the frame without panicking, emits `"type": "fatal_error"` with `"code": "frame_invalid"`, and does not mutate the graph or workspace

# Design: proposal1

## Context

Agent memory already lives in the graph: `append_agent_memory` (`onyx-soul-agents/src/graph.rs:162`) creates one concept per entry with `mem_seq`, `mem_kind`, `mem_text`, `mem_tick`, related to the agent by `rel_memory`. `open-onyx` projects that memory into provider requests with `project_memory` (`open-onyx/src/context.rs:740`). Usage is recorded per turn from the provider's own `usage` field (`record_turn_for`, `context.rs:1051`).

## Decisions

### D-1. Edits are events, not file rewrites

FreeHand lets the model rewrite `transcript.json`. In OnYX the model emits a structured edit through a tool (`context_edit`), the adapter emits `OnyxEvent` `Domain` `AgentMemoryEdit { agent, ops }`, and a system applies it. Ops: `drop { seq }`, `replace { seq, text }`. Entries are never physically deleted: a dropped entry is marked `mem_hidden = true` and skipped by the projection, so a replay and an audit still see it. Rationale: all changes return as events; nothing outside the graph holds state.

Rejected: letting the adapter edit the projected request directly (state outside the graph, not replayable).

### D-2. Validation rules

An edit is rejected as a whole, with a short error the model can act on, when: a `seq` does not exist for that agent; it targets the goal or the latest user message; it targets a tool call without also targeting its result (or the reverse); the same `seq` appears twice. Rejection leaves memory unchanged.

### D-3. Rollback on provider rejection

The adapter keeps the memory version (`mem_rev`, incremented per accepted edit) of the last request the provider accepted. If the next request fails with a request-shape error, the adapter emits `AgentMemoryRevert { agent, to_rev }`. Mirrors FreeHand's `transcript.last_good.json`.

### D-4. Meter placement and content

Format: `[meter] turn {n} · ctx {tokens} ({pct}%) · in {in} (cache {cached}) · out {out} · cost {usd|unknown} · {elapsed}`. Appended to the end of the last user or tool-result message of the projected request, never to `system` or tool definitions, because Anthropic `cache_control` covers the system block and the last tool definition (`anthropic.rs:452-456`) and any change there invalidates the cache. Elapsed time comes from the adapter as Ingress and is stored in the trace so replays produce the same line.

### D-5. Orphan repair

On restore, for each agent, every `tool_call` memory entry without a matching `tool_result` gets a `tool_result` entry with text `error: no result (process stopped before the tool returned); re-run if still needed`, plus one `system` note with the count. Applied by a system on the first tick after restore, as events.

### D-6. Minimal profile

Profile key `harness = "minimal"` in `llm_profile`. Prompt: descriptive only (what the loop does, where the meter is, how to finish); no rules. Tools: `shell_exec` with optional `timeout_s`, clamped to `[1, policy.max_shell_timeout_s]`. Refused at load time when the effective sandbox mode is `off`.

## Open questions

- Whether to wire FreeHand's headless mode (`freehand -p`) as an `[[external_drivers]]` fixture. Needs Python and `uv` on the host, which is outside the zero-dependency rule for the workspace build; only as a manual benchmark, never in CI. Undecided.
- Whether hidden entries count towards `mem_count` limits (proposal: yes, until a separate cleanup is designed).

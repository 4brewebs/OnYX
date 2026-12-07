# Design: proposal1

## Context

Agent memory already lives in the graph: `append_agent_memory` (`onyx-soul-agents/src/graph.rs:162`) creates one concept per entry with `mem_seq`, `mem_kind`, `mem_text`, `mem_tick`, related to the agent by `rel_memory`. `open-onyx` projects that memory into provider requests with `project_memory` (`open-onyx/src/context.rs:740`). Usage is recorded per turn from the provider's own `usage` field (`record_turn_for`, `context.rs:1051`).

## Decisions

### D-1. Edits are events, not file rewrites

FreeHand lets the model rewrite `transcript.json`. In OnYX the model emits a structured edit through a tool (`context_edit`), the adapter emits `OnyxEvent` `Domain` `AgentMemoryEdit { agent, ops }`, and a system applies it. Ops: `drop { seq }`, `replace { seq, text }`. Entries are never physically deleted or overwritten. `drop` marks the entry `mem_hidden = true`. `replace` appends a new entry with `mem_replaces = seq` and the new text, and hides the old one; the projection puts the new entry where the old one was. Every hidden entry records `mem_hidden_rev` and every replacement records `mem_added_rev`, the memory version of the edit, so a replay, an audit and a rollback (D-3) still see the original text. Rationale: all changes return as events; nothing outside the graph holds state.

Rejected: letting the adapter edit the projected request directly (state outside the graph, not replayable).

### D-2. Validation rules

An edit is rejected as a whole, with a short error the model can act on, when: a `seq` does not exist for that agent; it targets the goal or the latest user message; it targets a tool call without also targeting its result (or the reverse); the same `seq` appears twice. Rejection leaves memory unchanged.

### D-3. Rollback on provider rejection

The adapter keeps the memory version (`mem_rev`, incremented per accepted edit) of the last request the provider accepted. If the next request fails with a request-shape error, the adapter emits `AgentMemoryRevert { agent, to_rev }`. The system then unhides every entry with `mem_hidden_rev > to_rev` and hides every replacement with `mem_added_rev > to_rev`; nothing is deleted, so the revert is itself replayable. The revert then sets `mem_rev = to_rev`, clears `mem_hidden_rev` on the entries it shows again, and hides the replacements without setting `mem_hidden_rev` on them, so a later revert never shows them again; visibility follows from this one rule. Mirrors FreeHand's `transcript.last_good.json`.

### D-4. Meter placement and content

Format: `[meter] turn {n} · ctx {tokens} ({pct}%) · in {in} (cache {cached}) · out {out} · cost {usd|unknown} · {elapsed}`. Appended at projection time to the end of the last user or tool-result message of the request, and never stored in memory, so memory does not grow and each request has exactly one line. Never added to `system` or tool definitions, because Anthropic `cache_control` covers the system block and the last tool definition (`anthropic.rs:452-456`) and any change there invalidates the cache. On the first request there is no reported usage yet: `ctx` shows the character estimate prefixed with `~`, `in` and `out` are 0, and `cost` follows the price rule (0 when a price is known, `unknown` otherwise). Elapsed time comes from the adapter as Ingress and is stored in the trace so replays produce the same line.

### D-5. Orphan repair

On restore, for each agent, every `tool_call` memory entry without a matching `tool_result` gets a `tool_result` entry with text `error: no result (process stopped before the tool returned); re-run if still needed`, plus one `system` note with the count. Applied by a system on the first tick after restore, as events.

### D-6. Free profile

Profile key `harness = "free"` in `llm_profile`. Prompt: descriptive only (what the loop does, where the meter is, how to finish); no rules. Tools: `shell_exec` with optional `timeout_s`, clamped to `[1, policy.max_command_timeout]`. `max_command_timeout` is a new `Policy` field (`onyx-workspace/src/policy.rs`), default 600 s, set with `with_max_command_timeout`. The existing `command_timeout` (default 30 s) stays the timeout when `timeout_s` is absent; a new `Policy::validate(&self) -> Result<(), PolicyError>` rejects `command_timeout` greater than `max_command_timeout`, and `open-onyx` calls it once after applying the profile and CLI flags, before the first agent starts (the builders stay infallible). Refused at load time when the effective sandbox mode is `off`.

## Open questions

- Whether to wire FreeHand's headless mode (`freehand -p`) as an `[[external_drivers]]` fixture. Needs Python and `uv` on the host, which is outside the zero-dependency rule for the workspace build; only as a manual benchmark, never in CI. Undecided.
- `mem_count` is the per-agent sequence counter (`graph.rs:182-196`), not a cap. Open: whether hidden entries count towards any memory cap (today the tiered context budget in `context.rs` only sees projected entries), and if a cap is added, which one.

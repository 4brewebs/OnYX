# Proposal: proposal1 (FreeHand-derived harness improvements)

**Owner:** Lince (soul-agents, open-onyx adapter). **Release:** after 0.2.1, not scheduled. **Status:** proposal; not approved for implementation. **Source:** review of [microsoft/FreeHand](https://github.com/microsoft/FreeHand) at `1ac2ba4` (2026-12-07) by Lince and Colorado; ideas only, no code is ported (FreeHand is Python, MIT).

## Why

FreeHand is an agent harness that leaves most decisions to the model: a short descriptive prompt, one `bash` tool, a transcript the model edits itself, and a per-turn meter (turn, context size, tokens, cost, elapsed time). Its README reports better scores at lower cost than first-party harnesses with frontier models, and the reverse with lower-tier models. Those figures are the authors' own and are not reproduced here.

Four of its mechanisms fit the OnYX contract and are missing today:

1. The model cannot ask to drop or summarise parts of its own context; only fixed tiers and `/compact` exist (`open-onyx/src/context.rs` `project_memory`).
2. Token usage and cost are measured (`TokenUsage`, `SessionTelemetry`) but only shown to the user's status bar, not to the model.
3. A tool call left without a result after a crash has no defined repair before the next provider request.
4. There is no minimal profile to compare against the current harness on the same tasks.

## What Changes

- **Context edits as events.** The model may propose an edit of its memory (drop or replace entries by sequence number). The adapter turns it into an `OnyxEvent`; a soul-agents system validates it and applies it to the graph. The edit is replayable and survives a snapshot. A provider rejection rolls back to the last accepted memory.
- **Per-turn meter for the model.** After each turn the projected request carries one line with turn number, context tokens, cumulative tokens (cached share), cost and elapsed time. Wall time is measured in the adapter and enters as Ingress. The line goes at the end of the last message so cached prefixes stay valid.
- **Orphan tool-call repair.** On restore, every tool call without a result gets an explicit error result and one system note, before the next request.
- **Minimal profile (opt-in).** An LLM profile with a short descriptive system prompt and only the shell tool, with a per-call timeout chosen by the model and capped by policy. Off by default. Requires `fix-sandbox-pids-limit` merged and never runs with `--sandbox off`.
- **Checkpoint template for compaction.** Tier-2 compaction summaries use a fixed section layout (goal, decisions, done, pending, files).

Out of scope: FreeHand's lack of a sandbox, its desktop app, detached background jobs inside the brain, making the minimal profile the default, running FreeHand itself as an external driver (open question in design).

## Capabilities

### New Capabilities
- `agent-context-edits`: model-proposed memory edits applied through events.
- `agent-turn-meter`: per-turn usage line visible to the model.
- `agent-turn-recovery`: repair of tool calls without results after restore.
- `agent-minimal-profile`: opt-in minimal prompt and tool profile.

### Modified Capabilities

## Impact

- Code: `onyx-soul-agents/src/graph.rs` (`append_agent_memory`, memory vocab), a new soul-agents system for edits, `open-onyx/src/context.rs` (`project_memory`, `build_compaction_summary`, `SessionTelemetry`), providers `openai.rs`, `gemini.rs`, `anthropic.rs` (meter placement), `open-onyx/src/llm_profile.rs`, `onyx-workspace/src/tools.rs` (shell timeout argument).
- Dependencies: none. No new `unsafe`. No change to `onyx-core`.
- Related: `proposal2` reuses the meter and measures the minimal profile against the current one.

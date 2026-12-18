# Proposal: proposal2 (getting more out of small models)

**Owner:** Lince (open-onyx adapter, bench). **Release:** 0.2.1. **Status:** implemented and included in the 0.2.1 release (including the `harden-harness-release-blockers` follow-up). **Source:** code review by Lince and Colorado on 2026-12-07, prompted by the question of whether token use is really under control.

## Why

Per-call token usage is measured from each provider's own `usage` field, cached share included (`open-onyx/src/context.rs`, `TokenUsage`, `SessionTelemetry`). What is not under control for small models:

1. **Model window.** `model_context_window` (`context.rs:1194`) knows a few model prefixes; any other model, including every local one, is assumed to have 200k tokens. Auto-compaction triggers at 80 % of that, so a 32k model overflows before compacting. No profile setting overrides it.
2. **Budget unit.** The soft budget is 120 000 characters (`DEFAULT_SOFT_CHAR_BUDGET`), not tokens. Assumption, not measured: about 4 characters per token, so close to a small model's whole window. The real input token count of the last turn is available and unused for this decision.
3. **Cost.** `estimate_usage_cost_usd` (`context.rs:1208`) has a hand-written price table for older models and returns 0.0 for any other model, so new and local models report zero cost instead of unknown.
4. **No outcome metric.** `openonyx bench` reports tokens and cost per run, but nothing relates tokens to solved tasks or turns, and one run per model does not control sampling variance. A small model that fails cheaply looks efficient.

The only external data point (FreeHand README, authors' own figures, Terminal-Bench 4) says that with lower-tier models each provider's first-party harness scores higher than a minimal one-tool harness. There is no OnYX measurement yet.

## What Changes

- **Model limits per profile.** `llm_profile` gains optional `context_tokens`, `price_in`, `price_cached_in`, `price_out` (USD per million). The built-in table stays as a fallback.
- **Cost unknown, not zero.** When no price is known the cost is `unknown` in the status bar, the meter and the bench report.
- **Token-based compaction trigger.** Auto-compaction uses the provider-reported input tokens of the last turn against the model window; the character budget remains only for degrading old tool outputs.
- **Bench outcome metrics.** `openonyx bench` runs each candidate N times per task (`--runs N`) and reports solve rate, tokens per solved task, turns per solved task, and their spread.
- **Guided profile (opt-in).** `harness = "guided"`: fixed localise, repair and validate phases enforced by a policy, with the same tool definitions as the classic loop and off-phase calls rejected by the policy, after [Agentless](https://arxiv.org/abs/2407.01489) (Xia et al., 2024). Hypothesis, not measured: small models do better when they do not plan long horizons themselves. The bench recipe compares it with the classic loop (`harness = "classic"`) and the `proposal1` free profile.
- **Harness mode switch at runtime.** Three modes, `guided` (fixed phases, for small models), `classic` (current loop, default) and `free` (short prompt, shell only, for large models). `/harness <mode>` changes the mode of a running agent from the next turn on, through an event recorded in the graph, without restarting. No automatic switch by model size until bench data supports it.
- **Short, correctable tool-call errors.** A tool call with an unknown tool or invalid arguments gets a one-line error naming the field and the expected type, so a small model can retry without re-reading the schema.

Out of scope: a tokenizer inside the workspace (would need a crate or a large table), changing default tools, the meter itself (defined in `proposal1`).

## Capabilities

### New Capabilities
- `llm-model-limits`: per-profile window and prices, unknown cost.
- `context-token-budget`: compaction trigger from reported tokens.
- `bench-solved-task-metrics`: repeated runs and outcome metrics in bench.
- `tool-call-validation`: short corrective errors for invalid tool calls.
- `agent-guided-profile`: opt-in fixed-phase profile and the harness comparison recipe.
- `agent-harness-switch`: change the harness mode of a running agent with `/harness`.

### Modified Capabilities

## Impact

- Code: `open-onyx/src/context.rs` (`model_context_window`, `estimate_usage_cost_usd`, `project_memory`, `SessionTelemetry`), `open-onyx/src/llm_profile.rs`, `open-onyx/src/bench.rs`, tool dispatch in `onyx-soul-agents/src/tools.rs` and `onyx-workspace/src/tools.rs`, `open-onyx/src/command.rs` and the PWA command input (`/harness`), docs chapter 06 (CLI reference).
- Dependencies: none. No new `unsafe`. No change to `onyx-core`.
- Depends on: `proposal1` for the meter line seen by the model and for the free profile used in the comparison.

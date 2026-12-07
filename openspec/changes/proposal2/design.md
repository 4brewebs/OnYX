# Design: proposal2

## Decisions

### D-1. Window resolution order

`context_tokens` from the active profile, else the built-in prefix table, else 200 000 with a one-time warning in `openonyx doctor` and the status bar that the window is assumed.

### D-2. Compaction trigger

After each turn the adapter knows the provider-reported `input_tokens` of the request just sent. Auto-compaction runs before the next request when `input_tokens + output_tokens >= auto_compact_ratio × window`. Before the first response (no reported value yet) the existing character estimate is used. This needs no tokenizer.

### D-3. Unknown cost

`estimate_usage_cost_usd` returns `Option<f64>`; `None` renders as `unknown`. Sums over runs are `unknown` if any part is unknown. Local endpoints keep reporting `0` only when the profile says so explicitly (`price_* = 0`).

### D-4. Bench runs and metrics

`--runs N` (default 1, current behaviour). Per candidate and task: solved count over N, mean and min/max of total tokens over solved runs, mean turns over solved runs. Tokens per solved task = total tokens of all N runs / solved count, so failed runs are paid for. `replay:` candidates ignore N beyond 1 (deterministic). Runs stay sequential as today.

### D-5. Tool-call errors

Format: `error: <tool>: <field>: expected <type>, got <value-kind>` or `error: unknown tool <name>; available: <names>`. One line, under 200 characters for the first form. First step: record the current behaviour for unknown tools and bad arguments with a test, since it has not been checked.

### D-6. Phased profile

Phases are a graph attribute of the agent (`phase`), changed only by a policy system on events: localise ends at the first assistant turn that ends with no tool call (its text is the localisation summary, kept in memory), repair ends when it requests validation, validate runs `[verify]` and moves to done or back to repair. Tool sets per phase come from the existing registry; no new tools. Step budget is shared across phases. Tool-interface design follows [SWE-agent](https://arxiv.org/abs/2405.15793) (Yang et al., 2024): few concrete commands, short paginated outputs, clear errors.

### D-7. Harness mode switch at runtime

The harness mode (`default`, `phased`, `minimal`) is a graph attribute of the agent (`harness`), initialised from the profile key and changed only by an `AgentHarnessSet { agent, mode }` event. The user sends `/harness <mode>` in the TUI or the PWA (next to `/model`, `command.rs`); `/harness` alone shows the mode and, for `phased`, the phase. The new mode applies at the next turn boundary, never inside a turn, so a pending tool call finishes under the mode that issued it. Memory is kept across a switch. Entering `phased` starts at `localise`; leaving it clears `phase`. Switching to `minimal` with sandbox `off` is rejected, as at load time. A switch changes the system prompt and tool definitions, so the next request misses the provider's prompt cache once; this is expected and shown in the meter's cached share.

Rejected: switching automatically by model size. There is no measurement yet saying which mode suits which model; the bench recipe (D-6) is what would justify an automatic rule later.

## Open questions

- Default N for a "small model" bench recipe in the docs (proposal: 5).
- Whether to ship a fixed small-task set for bench, or only document how to build one from snapshots.

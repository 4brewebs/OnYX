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

### D-6. Guided profile

Phases are a graph attribute of the agent (`phase`), changed only by a policy system on events: localise ends at the first assistant turn that ends with no tool call (its text is the localisation summary, kept in memory), repair ends when it requests validation, validate runs `[verify]` and moves to done or back to repair. The tool definitions sent to the model are the same as in the classic loop in every phase; the policy rejects an off-phase call with a one-line error and it does not run. This keeps Anthropic `cache_control` on the last tool definition valid and leaves no history calls to tools that are no longer offered (assumption, not checked per provider: some may reject that). Allowed tools per phase come from the existing registry; no new tools. Step budget is shared across phases. Tool-interface design follows [SWE-agent](https://arxiv.org/abs/2405.15793) (Yang et al., 2024): few concrete commands, short paginated outputs, clear errors.

### D-7. Three harness modes, switchable at runtime

Modes: `guided` (D-6, fixed phases, for small models), `classic` (the current loop, default) and `free` (proposal1 D-6, short prompt, shell only, for large models). The mode is a graph attribute of the agent (`harness`), initialised from the profile key and changed only by an `AgentHarnessSet { agent, mode }` event, so it survives a snapshot and replays the same. The user sends `/harness guided|classic|free` in the TUI or the PWA (next to `/model`, `command.rs`); `/harness` alone shows the mode and, for `guided`, the phase. The new mode applies at the next turn boundary, never inside a turn, so a pending tool call finishes under the mode that issued it. Memory is kept. `phase` stays in the graph outside `guided`: entering `guided` resumes it, or starts at `localise` if the agent never had one.

Tool definitions: `guided` and `classic` send the same ones (D-6), so switching between them only changes the system prompt. `free` sends only the shell tool, so entering or leaving it misses the provider's prompt cache once. The projection renders past calls to tools the current mode does not offer as plain text (tool name, arguments, result), so no request carries a call to an undefined tool; the graph memory is not touched. Switching to `free` with sandbox `off` is rejected, as at load time.

Rejected: switching automatically by model size or by a heuristic during a task. There is no measurement yet saying which mode suits which model, and a mode that changes by itself mid-task is hard for the user to follow; the bench recipe (D-6, plus a "guided until repair, then classic" row) is what would justify a default per profile later.

## Open questions

- Independent switches under the three modes (phases, tool scope, meter, early compaction, shell only), with each mode as a preset and `/harness set <switch>=<value>` changing one at runtime. Proposed by Colorado; not adopted until Lucas decides. Bench and tests would cover only the three presets, and any other combination would show as unmeasured.

- Default N for a "small model" bench recipe in the docs (proposal: 5).
- Whether to ship a fixed small-task set for bench, or only document how to build one from snapshots.

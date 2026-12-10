# Proposal: improve-agent-context-ergonomics

**Release:** 0.2.1. **Source:** Live self-hosting dogfooding session inside `openonyx`.

## Why

Operating an agent inside `openonyx` revealed three small, high-leverage context-ergonomics frictions:

1. **Over-aggressive Tier 1 summarization on small tool outputs:** `project_memory` collapsed any observation older than the last 10 tool calls into a `[summary ...]` stub whenever the stub was shorter than the raw output — even for a 1.7 KB bounded `fs_read` (`Cargo.toml`) or a 9-file `glob_files` list well within the soft character budget. This hides exact names and forces redundant verification turns.
2. **Harness events fused into user messages:** `kind == "system"` notices (`[step] ...`, `[time-branch] ...`, `[/fork] ...`, `[/cancel] ...`) were pushed as bare `ProjectedTurn::User` entries right before the user's prompt. Providers that merge adjacent user parts concatenated them on the same line (`...preserved).how many crates have?`), adding visual and parsing noise.
3. **Dense single-paragraph system prompt:** `BASE_INSTRUCTION` in `open-onyx/src/gemini.rs` (shared across Gemini, OpenAI, and Anthropic) was a single 1,662-character prose block without sections or bullets, increasing attention dilution over long sessions.

## What Changes

- **Small-read retention floor (`open-onyx/src/context.rs`)**: add `DEFAULT_MIN_TIER1_SUMMARY_BYTES = 4096` and `TieredContextConfig::min_summary_bytes` so age-based Tier 1 degradation preserves small tool observations (`raw_text.len() < min_summary_bytes`) intact at `Tier0Full` unless `soft_char_budget` pressure is actually exceeded.
- **Delimited harness events (`open-onyx/src/context.rs`)**: wrap non-compaction `system` memory entries in `[system-event]\n…\n[/system-event]\n\n` blocks (prefixed with `\n\n` when preceded by an unterminated `ProjectedTurn::User`) while keeping distinct `ProjectedTurn::User` entries so provider block/part merging is preserved without concatenating harness notices onto user prompt lines. Fix Tier 2 auto-compaction tail projection so leading `user`/`system` entries are never dropped with the redundant `Goal:` turn.
- **Structured grouped-bullet system prompt (`open-onyx/src/gemini.rs`)**: reformat `BASE_INSTRUCTION` into three concise grouped bullet sections (`## Navigation & Inspection`, `## Tool Boundaries`, `## Editing, Planning & Delegation`) preserving every existing policy rule verbatim in meaning.

## Capabilities

### New Capabilities
- `agent-context-ergonomics`: deterministic context projection ergonomics for small tool outputs, harness event framing, and structured system instructions.

### Modified Capabilities
None.

## Impact

- Code: `open-onyx/src/context.rs`, `open-onyx/src/gemini.rs`.
- Providers affected identically (all share `project_memory` and `system_instruction_text`): Gemini, OpenAI, Anthropic.
- No new crates, no `unsafe`, no wire/protocol breaking changes.

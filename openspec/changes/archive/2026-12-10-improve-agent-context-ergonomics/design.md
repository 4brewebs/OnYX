# Design: improve-agent-context-ergonomics

## Context

`open-onyx/src/context.rs::project_memory` is the single provider-agnostic projector used by `gemini.rs`, `openai.rs`, and `anthropic.rs`. `open-onyx/src/gemini.rs::system_instruction_text` is the single system-instruction builder shared by all three providers.

## Decisions

1. **Tier 1 age-degradation floor (`min_summary_bytes = 4096`):**
   - Pass 1 (age cutoff beyond `keep_recent_tool_outputs = 10`) skips observations whose byte length is `< cfg.min_summary_bytes`, keeping small reads (`fs_read` of `Cargo.toml`, short `glob_files`, small `@TOON v1` outlines) at `Tier0Full`.
   - Pass 2 (`total_bytes > cfg.soft_char_budget`) still summarizes oldest `Tier0Full` observations regardless of `min_summary_bytes` so the soft budget guarantee is strictly preserved.
   - `superseded` `fs_read` invalidations after `fs_edit`/`fs_write` remain unchanged so stale file contents are never shown.
2. **Harness event framing & adjacent user turn separation:**
   - Memory entries with `kind == "system"` (other than `[/compact] ` markers handled at the Tier 2 boundary) are formatted as `[system-event]\n<trimmed>\n[/system-event]\n\n` (prefixed with `\n\n` when immediately following a non-newline-terminated `User` turn).
   - Keeping separate `ProjectedTurn::User` entries preserves Anthropic's content-block merging and Gemini's multi-part merging, while the explicit `\n\n` boundaries ensure adjacent text parts never concatenate onto the same line on any provider.
   - `project_memory_with_offset` takes `include_goal: bool` so Tier 2 auto-compaction tails omit `Goal:` cleanly without removing a leading `user`/`system` entry.
3. **Structured system prompt (`BASE_INSTRUCTION`):**
   - Formatted with Markdown `##` headings and short bullet items while retaining every tool name, `@TOON v1`, `# next_cursor=...`, `plan_update`, `fs_edit`, `spawn_agent`, `load_skill`, and `shell_exec` restriction so existing prompt invariants stay intact.

## Risks / Trade-offs

- Keeping small observations under 4 KiB at `Tier0Full` slightly increases average context size in long sessions with many tiny tool calls, strictly bounded by `soft_char_budget` (Pass 2) and `auto_compact_ratio` (Pass 3).

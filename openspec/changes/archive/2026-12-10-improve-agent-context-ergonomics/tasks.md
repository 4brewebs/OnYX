# Tasks

## 1. Small-read Tier 1 threshold

- [x] 1.1 Add `DEFAULT_MIN_TIER1_SUMMARY_BYTES = 4096` and `TieredContextConfig::min_summary_bytes` in `open-onyx/src/context.rs`; skip Pass 1 degradation for observations `< min_summary_bytes` while keeping Pass 2 (`soft_char_budget`) and superseded invalidation intact; add unit tests `tiered_context_keeps_small_observations_full_under_threshold` and `tiered_context_summarizes_small_observations_under_budget_pressure`.

## 2. Delimited harness events & adjacent user turn separation

- [x] 2.1 Wrap non-compaction `system` memory entries in `[system-event]\n…\n[/system-event]\n\n` (prefixed with `\n\n` when following a non-newline-terminated user turn) in `open-onyx/src/context.rs` while keeping provider block/part merging intact (and using `include_goal: bool` in `project_memory_with_offset`); add unit test `system_events_are_framed_and_separated_from_user_messages`.

## 3. Structured system prompt

- [x] 3.1 Reformat `BASE_INSTRUCTION` in `open-onyx/src/gemini.rs` into concise grouped bullet sections preserving all rules; add unit test `system_instruction_is_structured_with_grouped_bullets`.

## 4. Verify

- [x] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test -p open-onyx --bin openonyx --locked`, and `openspec validate --all --strict`.

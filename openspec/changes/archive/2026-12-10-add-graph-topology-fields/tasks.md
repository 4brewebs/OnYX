# Tasks

## 1. Projection fields

- [x] 1.1 Add `mem_kind` and extend `mem_seq`/`mem_tick` to all memories; verify unit tests `mem_kind_is_present_for_every_memory_and_normalized`, `kind_and_lane_are_unchanged_for_all_memory_kinds`, `mem_seq_and_tick_present_for_say_denied_tool_error`.
- [x] 1.2 Add `mem_tool`; verify `mem_tool_is_first_token_scrubbed_and_bounded_64`, `mem_tool_absent_for_non_call`.
- [x] 1.3 Add `mem_agent` and `is_root` from pass-1 edges; verify `mem_agent_is_smallest_has_memory_source`, `mem_agent_absent_without_owner_edge`, `is_root_true_iff_no_parent_edge` (two parentless agents), `is_root_absent_on_non_agent_nodes`.
- [x] 1.4 Guard determinism and the additive contract; verify `projection_is_byte_identical_for_same_graph`, `old_fields_unchanged` (golden JSON of a graph without memories/agents equals add4345 output), and existing `test_classification_lanes_badges_and_edges` stays green.

## 2. Frame size report (R-G9)

- [x] 2.1 Add `frame_size_with_2000_memories_report`; verify it prints the size and passes (≤ 512 KiB); if not, stop and report to Lince.

## 3. Verify

- [x] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

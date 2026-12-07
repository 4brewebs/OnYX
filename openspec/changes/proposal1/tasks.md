# Tasks

## 1. Red tests first (Forja may land these)

- [ ] 1.1 Add soul-agents tests for `AgentMemoryEdit`: valid drop hides the entry from projection but keeps it in the graph; each D-2 rejection leaves memory byte-identical; verify each test fails before group 2.
- [ ] 1.2 Add a save, restore and continue test with an applied edit; verify the projected request after restore equals the one without interruption.
- [ ] 1.3 Add an orphan-repair test: snapshot taken between a tool call and its result; verify the first request after restore contains the error result and the note.

## 2. Context edits

- [ ] 2.1 Add vocab `mem_hidden`, `mem_hidden_rev`, `mem_replaces`, `mem_added_rev`, `mem_rev` and the `AgentMemoryEdit` / `AgentMemoryRevert` events; verify `cargo test -p onyx-soul-agents`.
- [ ] 2.2 Implement the edit system with D-2 validation; verify tests 1.1 and 1.2.
- [ ] 2.3 Skip hidden entries in `project_memory`; expose the `context_edit` tool; implement D-3 rollback in the adapter; verify a test with a mocked provider rejection.

## 3. Meter

- [ ] 3.1 Feed elapsed time as Ingress and record it in the trace; verify replay produces the same meter lines.
- [ ] 3.2 Append the meter line per D-4 in the three providers; verify a test that the Anthropic system block and tool definitions are byte-identical across two turns.

## 4. Recovery and profile

- [ ] 4.1 Implement D-5; verify test 1.3.
- [ ] 4.2 Add `Policy::max_command_timeout` (default 600 s) and `Policy::validate` and the free profile per D-6; verify it is refused with `--sandbox off`, that `timeout_s` is clamped, and that a missing `timeout_s` uses `command_timeout`.
- [ ] 4.3 Apply the checkpoint template to `build_compaction_summary`; verify the summary contains the five sections in order.

## 5. Verify

- [ ] 5.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass and `cargo tree` shows no new crates.

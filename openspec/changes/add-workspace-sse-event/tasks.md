# Tasks

## 1. History ring and event JSON

- [ ] 1.1 Add the history ring and event JSON builder to `WorkspaceWatch`; verify unit tests `changed_digest_bumps_rev_and_appends_history`, `history_is_capped_at_128`, `rewind_truncates_history_after_tick_and_emits_once`, `event_json_has_no_paths`.

## 2. Chat SSE loop

- [ ] 2.1 Add `ws_version`/`ws_event_json` to `HubState` and the loop changes of design §1–5; verify black-box tests in `open-onyx/tests/web_serve_workspace.rs` (tool calls through `FakeOpenAi` as in `tests/external_driver.rs:242-246`, SSE helpers `open_sse`/`next_frame_matching` from `tests/web_serve_pwa.rs:226`, `:248`): `sse_emits_workspace_event_on_connect`, `sse_emits_workspace_event_after_fs_write_within_2s`, `sse_emits_workspace_event_after_shell_exec_that_writes_a_file`, `sse_does_not_emit_workspace_event_for_read_only_tools_or_token_streaming`, `sse_emits_workspace_event_after_external_edit_on_next_tick`, `sse_emits_workspace_event_after_rewind_and_truncates_history`, `sse_workspace_event_has_no_paths_or_content`, `sse_workspace_rev_compares_with_boot_after_restart`, `history_anchor_tick_places_block_after_tool_observation`, `sse_emits_workspace_event_after_det_shell_write` (`! touch x` from the composer), `chat_stream_event_names_allowlist`.
- [ ] 2.2 Add `graph_sse_does_not_carry_workspace_events`; verify it passes.

## 3. Verify

- [ ] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

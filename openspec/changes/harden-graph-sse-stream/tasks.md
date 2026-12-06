# Tasks

## 1. Publication

- [ ] 1.1 Skip byte-identical publications in `publish_live_graph`; verify hub-level unit tests (helpers like `gb_get`) `publish_live_graph_skips_identical_frame` (version unchanged, no wake) and `publish_live_graph_publishes_when_tick_changes`.

## 2. Stream

- [ ] 2.1 Add `retry: 3000` and the new 429 body/header; update the existing 429 assertions; verify black-box tests in new `open-onyx/tests/web_graph_contract.rs`: `graph_sse_sends_retry_3000_first`, `graph_sse_429_has_json_body_and_retry_after_header`.
- [ ] 2.2 Add `event: milestones` on connect and on change; verify `graph_sse_sends_milestones_on_connect_and_on_change`.
- [ ] 2.3 Verify `graph_sse_skips_identical_frames` (publish the same graph twice at one tick → one frame) and `graph_stream_event_names_are_topology_ping_milestones_only`.

## 3. Verify

- [ ] 3.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass.

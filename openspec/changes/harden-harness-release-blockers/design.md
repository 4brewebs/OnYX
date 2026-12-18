# Design: harness release hardening

## Decisions

### D-1. Free enforcement in `AgentRuntime::act`

`harness.rs` exports `FREE_ALLOWED_TOOL = "shell_exec"` and `off_harness_error(mode, phase, tool) -> Option<String>`. `Decision::Call` in `runtime.rs` computes the mode, resolves the guided phase only for `Guided`, and rejects any denied tool before approval/dispatch with a recoverable `tool_error` (state Idle, pending cleared), matching guided off-phase behavior. `Classic` still allows every declared tool.

### D-2. `free` + workspace mode compatibility

`WorkspacePolicy::validate_harness_in_mode(harness, mode)` keeps the sandbox check and adds `PolicyError::FreeHarnessRequiresWritableMode { mode }` when `harness == "free"` and `!mode.allows_mutation()`. `/harness free` validates against `mode_handle.get()`. `/mode plan|explore` checks the effective or `harness_pending` mode of the root agent and rejects with an actionable note if it is `free`. `BUILD` remains the escape hatch.

### D-3. No-rule validation is `SKIPPED`

`WorkspaceTools::run_guided_verify` returns `Ok("[verify: SKIPPED] no verify rules configured")` when `[verify]` is empty. `runtime::apply` on the verify observation finishes `Done` with that marker and, when `pending_args` has a repair summary, appends it after the marker separated by a blank line. No `[verify: PASS]` is emitted without executing rules. Verify-on-edit is unchanged.

### D-4. Pending harness switch at turn boundary

`Vocab` gains `harness_pending` (`agent.harness_pending`). `schedule_harness_set` applies immediately when agent state is `Idle`, `Done` or `Failed` (no in-flight work), otherwise stores the requested mode in `harness_pending`. `apply_pending_harness_set` is invoked at the start of `Step::step_agent` for those three states, before planning the next request, and clears the attribute to empty. Both `ev_harness_set` processing and command/profile-switch paths call `schedule_harness_set`; `command.rs` no longer mutates `harness` directly. In-flight `Reply`/`tool_result` handling reads the old `harness` attribute.

### D-5. Pricing family table

`context.rs` factors `builtin_model_cost_rates(model) -> Option<(f64, f64, f64)>`; `estimate_usage_cost_usd` and `model_price_known` both use it. `flash`/`flash-lite` matching is inside the `lower.starts_with("gemini-")` branch. Profiles with explicit `price_*` still override built-ins.

## Tests

- `onyx-soul-agents/tests/runtime.rs`: `free_harness_rejects_tools_other_than_shell_exec`, `harness_switch_during_inflight_turn_applies_at_turn_boundary`, `harness_switch_while_acting_waits_for_tool_result`, `harness_set_event_switches_modes_and_preserves_phase`, `guided_verify_without_rules_finishes_done_marked_skipped`, `guided_refusal_in_repair_done_keeps_skipped_marker_and_summary`.
- `open-onyx/src/main.rs`: updated `harness_slash_command_switches_modes_validates_and_shows_phase`, new `free_harness_requires_build_mode_and_rejects_plan_transitions`, `guided_validate_without_rules_reports_skipped_not_pass`; `context::tests::provider_specific_flash_models_are_not_priced_as_gemini_flash`.

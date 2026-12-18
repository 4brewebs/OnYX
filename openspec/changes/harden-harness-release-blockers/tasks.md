# Tasks

## 1. Free boundary

- [x] 1.1 Add `FREE_ALLOWED_TOOL` / `off_harness_error` in `onyx-soul-agents/src/harness.rs` and reject non-shell tools in `runtime.rs::act` with recoverable `tool_error`.
- [x] 1.2 Add runtime tests for rejected `fs_write` and accepted `shell_exec` in `free`.
- [x] 1.3 Add `validate_harness_in_mode` in `onyx-workspace/src/policy.rs`; gate `/harness free` in `Plan`/`Explore` and `/mode plan|explore` while `free` is active or pending.
- [x] 1.4 Add command tests covering both rejection directions and the `BUILD`/`classic` escape path.

## 2. Guided validation contract

- [x] 2.1 Return `[verify: SKIPPED] no verify rules configured` from `run_guided_verify` when no rules are configured (never `PASS`).
- [x] 2.2 Preserve the skipped marker plus repair summary on `Done` in `runtime.rs`.
- [x] 2.3 Add runtime and integration tests asserting no `[verify: PASS]` without rules.

## 3. Turn-boundary harness switching

- [x] 3.1 Add `harness_pending` to `Vocab`, `schedule_harness_set` / `pending_harness_of` / `apply_pending_harness_set` in `harness.rs`.
- [x] 3.2 Route `ev_harness_set`, command `/harness`, and profile-driven switches through `schedule_harness_set`; remove direct `apply_harness_set` in `command.rs`.
- [x] 3.3 Apply pending switches from `Step::step_agent` only at `Idle`/`Done`/`Failed`; test reply-before-event/tool-result-after, switch while Acting, and phase preservation.

## 4. Pricing families

- [x] 4.1 Refactor built-in rates to `builtin_model_cost_rates` with Gemini-only flash matching; update `model_price_known`.
- [x] 4.2 Add `provider_specific_flash_models_are_not_priced_as_gemini_flash` covering `deepseek-v4.1-flash` -> unknown and Gemini Flash/Lite known.

## 5. Docs and verification

- [x] 5.1 Update `CHANGELOG.md`, `docs/manual/03-*.md`, `docs/manual/06-*.md`.
- [x] 5.2 Run `cargo fmt --all -- --check`, `cargo clippy -p onyx-soul-agents -p onyx-workspace -p open-onyx --all-targets --locked -- -D warnings`, and targeted/full tests.

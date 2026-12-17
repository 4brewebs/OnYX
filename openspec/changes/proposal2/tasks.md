# Tasks

## 1. Red tests first (Forja may land these)

- [x] 1.1 Test that a profile with `context_tokens = 32000` triggers compaction before the request exceeds 80 % of 32 000 reported tokens; verify it fails today.
- [x] 1.2 Test that an unknown model reports cost `unknown`, not `0`; verify it fails today.
- [x] 1.3 Record current behaviour for unknown tool and invalid arguments in a test; verify the recorded output.

## 2. Limits and cost

- [x] 2.1 Add the optional profile fields and D-1 resolution; verify `cargo test -p open-onyx` and test 1.1 setup.
- [x] 2.2 Make cost optional per D-3 across status bar, telemetry and bench; verify test 1.2.

## 3. Compaction

- [x] 3.1 Implement D-2; verify test 1.1 and that existing `project_memory` tests still pass.

## 4. Bench

- [x] 4.1 Add `--runs N` and D-4 metrics to the report; verify a test with a scripted provider where 2 of 3 runs solve, checking solve rate and tokens per solved task.

## 5. Tool errors

- [x] 5.1 Implement D-5; verify test 1.3 updated to the new format.

## 6. Guided profile

- [x] 6.1 Implement D-6 as a soul-agents policy and the `harness = "guided"` profile key; verify tests that an off-phase call is rejected and does not run, that tool definitions are byte-identical across phases, and the localise-to-repair and validate-to-repair transitions.
- [x] 6.2 Document the harness comparison recipe; verify it runs with a scripted provider and produces one row per variant.
- [x] 6.3 Implement D-7 (`harness` attribute, `AgentHarnessSet`, `/harness` in TUI and PWA); verify tests for a switch at the turn boundary, resuming the stored phase, rendering of calls to tools not offered in `free`, rejection of `free` with sandbox `off`, replay with a switch, and save-restore-continue right after a switch.

## 7. Docs and verify

- [x] 7.1 Document the profile fields and `--runs` in chapter 06 (ES/EN); verify `mdbook build docs`.
- [x] 7.2 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass and no new crates.


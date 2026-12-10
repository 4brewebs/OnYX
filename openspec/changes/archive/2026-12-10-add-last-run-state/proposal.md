# Proposal: add-last-run-state

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.4, unit U6; decisions **D-4** (what counts as a test run), **D-11** (scrub + presentation mark), **D-13** (travels only in the state snapshot).

## Why

The "On disk" block shows "Tests · last run", and after a rewind it must say the run is not in this timeline. Deriving it from the root agent's memory in the graph keeps it deterministic and makes it follow the time-debugger cursor without disk access.

## What Changes

- Additive field `last_run` (object or `null`) in `onyx.web.state.v1` (`GET /api/v1/state` and `event: state`); the schema name stays.
- Sources, root agent only: (a) `[verify: PASS|FAIL|BLOCKED]` markers in `fs_write`/`fs_edit` observations; (b) `shell_exec` whose command equals a trusted `[[verify.rules]].command`; (c) only when no trusted rule exists, the last `shell_exec`, labelled "Last command" (`is_test:false`).
- `run_id` = `seq` of the starting `call` memory, stable from `running` to the final state.
- `excerpt`: ≤ 12 lines × 200 chars, ANSI/control chars stripped, scrubbed, `[REDACTED]` → `██ redacted`.
- No new `config.toml` key.

Out of scope: announcing it in the UI (Vitral's `workspace-chat-block`, D-18).

## Capabilities

### New Capabilities

### Modified Capabilities
- `web-state-snapshot`: new optional field `last_run`.

## Impact

- Code: `open-onyx/src/web.rs` (`WebStateSnapshot` `:516-547`, `publish_snapshot` `:1609`); verify config (`onyx-workspace/src/policy.rs:825`, `verify.rs:9-11`, `:54-73`) and trust gate (`onyx-workspace/src/trust.rs:58`) are read, not changed.
- Dependencies: no code dependency (independent of the workspace endpoints). Its black-box tests run `shell_exec`, so they need `fix-sandbox-pids-limit` merged on busy hosts (D-10). Required by Vitral's `workspace-chat-block`.
- Client compatibility: additive field; existing clients ignore it.
- No new crates, no `unsafe`.

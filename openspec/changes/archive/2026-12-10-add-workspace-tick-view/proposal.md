# Proposal: add-workspace-tick-view

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.1.3 and §5.2 (`tick`), unit U5. Decision **D-5** (Lucas): the past-tick view is approximate, reconstructed from the nearest later checkpoint, and labelled as such.

## Why

When the user freezes the time debugger and scrubs to a past tick, the chat block reads "On disk · at tick N (reconstructed)". The server must reconstruct which files differed at that tick from the recorded git checkpoints, without guessing and without ever trusting a sha sent by the client.

## What Changes

- `GET /api/v1/workspace/status?tick=N` and `GET /api/v1/workspace/diff?path=P&tick=N` (the diff ignores `rev` checks for tick views and uses the tick view's own members).
- Resolution: the first recorded effect with `tick > N` and a `tree_sha`, ordered by `(tick, id)` — exactly what a rewind to N restores. Compared against that effect's `head_sha` (empty → empty tree).
- `view` = `{"kind":"tick","tick":N,"resolved_tick":…,"approx":…,"source":"checkpoint"}`; `approx` true when a non-file effect happened in between.
- No checkpoint → `available:false`, `reason:"no_checkpoint"`; no time debugger → `tick_unavailable`; `N` at or after the present with no later checkpoint → the live view.
- Results cached by tree in an LRU of 8; requests use `try_lock` → 503.

Out of scope: the `base=session` view (0.2.2, D-2 follow-up).

## Capabilities

### New Capabilities

### Modified Capabilities

(ADDs requirements to `workspace-view`, introduced by `add-workspace-status-endpoint`.)

## Impact

- Code: `open-onyx/src/time_debug.rs` (new read accessor `live_effects_snapshot`; private field `live_effects` at `:275`); `open-onyx/src/workspace_view.rs` (resolution, tick `fp`); `open-onyx/src/web.rs` (query handling, LRU). Tick resolution mirrors the rewind (`time_debug.rs:767-768`).
- Depends on: `add-workspace-diff-endpoint` (tick diffs) and therefore `add-workspace-status-endpoint`. Relies on checkpoint trees being workspace-relative, which `fix-checkpoint-restore-scope` keeps.
- No new crates, no `unsafe`.

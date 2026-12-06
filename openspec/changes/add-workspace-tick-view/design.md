# Design: add-workspace-tick-view

## Context

`TimeDebugState.live_effects` is a private `Arc<Mutex<Vec<RecordedEffect>>>` synced at each session tick (`open-onyx/src/time_debug.rs:270-278`, `:307-334`). `RecordedEffect { id, tick, agent, tool, target, reversibility, summary, head_sha, tree_sha, symbols }` (`onyx-workspace/src/state.rs:210-221`). The rewind restores the first `tree_sha` among effects after the cursor (`time_debug.rs:767-768`). Only `serve` has `hub.time_debug` (`web.rs:668`).

## Decisions

- `pub fn live_effects_snapshot(&self) -> Vec<RecordedEffect>` — read-only clone.
- Resolution as in proposal; validate `tree_sha`/`head_sha` against `^[0-9a-f]{40}$|^[0-9a-f]{64}$` before passing them to git.
- Command: `git diff --raw --numstat -z --no-renames --no-ext-diff --no-textconv --relative <base> <tree_sha> --` (no untracked step: the tree contains them). `kind` from numstat (`-\t-` → binary).
- Diff with `tick`: `git diff -U3 … --relative <base_tick> <tree_sha> -- <path>`; membership from the tick view's `files`; `rev` is not compared for tick views (trees are immutable).
- LRU keyed by `tree_sha`, `WS_TICK_CACHE = 8`, no invalidation. Runs in the request thread under `try_lock` of the panel git mutex → 503 + `Retry-After: 1` when busy.

## Risks / Trade-offs

- [Checkpoint objects have no ref; `git gc` may prune them [S]] → `git_error`; limitation L-6.
- [Approximate by design] → `approx` flag + label (D-5, L-5).

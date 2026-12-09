# Proposal: harden-checkpoint-git (FIX-102)

**Owner:** Lince. **Release:** 0.2.1 (blocks the tag). **Source:** `SDD-fixes.md` FIX-102 (R-3); hardened-runner rules of `SDD-workspace-panel.md` v3 §5.6.

## Why

Every `Command::new("git")` in the checkpoint/restore code inherits the repository, global and system git configuration. A hostile repository can set `core.fsmonitor` (or `diff.external`) in `.git/config` and get code executed by OnYX's own checkpoint (`git add -A`) before any approval: reproduced with plain git. The same holds for `filter.<x>.clean`/`smudge`/`process` drivers referenced from `.gitattributes` (`git add -A` runs clean/process, `git checkout-index` runs smudge/process).

## What Changes

- All git processes started by checkpoint and restore run hardened: `-c core.fsmonitor=false -c core.untrackedCache=false -c diff.external= -c color.ui=false`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=<null device>`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `LANG=C`/`LC_ALL=C`, stdin null, `--no-ext-diff --no-textconv` where a diff is produced, and a time limit.
- Every `filter.<x>` driver in the repository's effective config is neutralized with `-c filter.<x>.clean= -c filter.<x>.smudge= -c filter.<x>.process= -c filter.<x>.required=false`.
- One helper builds that command; every git call in `onyx-workspace/src/state.rs` uses it.

Out of scope: restore scope (`fix-checkpoint-restore-scope`); worktree/subagent git in `worktree.rs` (candidate follow-up, FIX-104+); the panel runner (`add-workspace-status-endpoint` owns its own copy, as `open-onyx` and `onyx-workspace` share no module for it).

## Capabilities

### New Capabilities

### Modified Capabilities
- `checkpoint-restore`: git configuration is no longer inherited.

## Impact

- Code: `onyx-workspace/src/state.rs` git calls at `:245`, `:255`, `:284`, `:296`, `:354`, `:362`, `:368`, `:393` (all `Command::new("git")` in the module).
- Dependencies: none. Parallel with `fix-checkpoint-restore-scope` (both edit `state.rs`; merge sequentially). `add-workspace-status-endpoint` may reuse the helper only if it becomes `pub` in `onyx-workspace`; otherwise it keeps its own runner (same rules).
- No new crates, no `unsafe`.

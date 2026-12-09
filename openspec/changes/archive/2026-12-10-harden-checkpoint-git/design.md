# Design: harden-checkpoint-git

## Context

See proposal.md. Evidence [E]: `git-experiments.out:9-16` — `core.fsmonitor`/`diff.external` scripts run under `git diff`, `git status` and the checkpoint's `git add -A`; `-c core.fsmonitor=false` with `--no-ext-diff --no-textconv` prevents it.

## Decisions

- Helper `fn git_cmd(root: &Path) -> Command` in `onyx-workspace/src/state.rs` (private, or `pub(crate)` if `worktree.rs` adopts it later): `env_clear()`, then `PATH` and `HOME` copied, `LANG=C`, `LC_ALL=C`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL` = `/dev/null` (Windows `NUL`), `GIT_PAGER=cat`, `GIT_NO_LAZY_FETCH=1`; global args `-c core.fsmonitor=false -c core.untrackedCache=false -c diff.external= -c color.ui=false`; `stdin(Stdio::null())`; `current_dir(root)`. Callers add `GIT_INDEX_FILE` when they need the temp index (set **after** `env_clear`).
- Filter drivers: `.gitattributes` in the tree cannot be disabled, so the driver side is neutralized. `git config --includes -z --list` (no program runs) lists every `filter.<x>` of the effective config (local, worktree, includes); each gets `-c filter.<x>.clean= -c filter.<x>.smudge= -c filter.<x>.process= -c filter.<x>.required=false`. Names with `=` (git's `-c` separator) or non-UTF-8 fail closed. Rejected: `--attr-source`/`attr.tree` with the empty tree (git ≥ 2.40, still reads `info/attributes` and `core.attributesFile`, and changes eol/text handling of the snapshot).
- Timeout without crates: spawn with piped output in its own process group / Win32 Job Object (`ProcessJob`, as `shell_exec`), reader threads delivering over channels, waiter polls `try_wait` every 10 ms; on deadline kill the whole tree; once git exits, kill leftover descendants and collect output with `recv_timeout` bounded by the deadline. Limit: 30 s for `add -A` and `checkout-index` on large repos (constant `CHECKPOINT_GIT_TIMEOUT`), 5 s for the other calls.
- Same rule set as the panel runner (`add-workspace-status-endpoint`, SDD §5.6) so both can converge later.

## Risks / Trade-offs

- [`env_clear` drops variables some git builds need] → `HOME` and `PATH` are kept; Windows needs `SystemRoot` too [S] → keep `SystemRoot`/`TEMP` on Windows; the Windows CI job of `release.yml` settles it.
- [30 s may be short for very large repos] → failure is reported as "no checkpoint", never a hang.

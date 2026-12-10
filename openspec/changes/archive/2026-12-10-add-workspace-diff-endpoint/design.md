# Design: add-workspace-diff-endpoint

## Context

See proposal.md and `add-workspace-status-endpoint/design.md` (runner, confinement, constants). `scrub_secrets` (`onyx-workspace/src/tools.rs:2679`) emits `[REDACTED]`; tool output, MCP and `labelize` depend on it (`onyx-workspace/tests/workspace.rs:831`), so it must not change (D-11).

## Decisions

```rust
pub fn compute_diff(runner: &GitRunner, policy: Option<&WorkspacePolicy>, view: &WsView, members: &StatusResult, path: &str) -> Result<DiffResult, DiffError>;
pub enum DiffError { BadPath, NotChanged, Git(GitFailure) }
pub fn validate_rel_path(p: &str) -> Result<(), DiffError>;
```

- Order of checks: parse params (`percent_decode`) → `validate_rel_path` → stale `rev` (409) → membership in the cached live `StatusResult` (404) → `try_lock` panel git (503) → run.
- Live command: `git diff -U3 --no-color --no-renames --no-ext-diff --no-textconv --relative <base> -- <path>`. Untracked: synthesized from the confined read (no git).
- Header stripping: drop everything before the first line starting with `@@`.
- Redaction pipeline per line: `scrub_secrets(line)` → in the panel serializer only, replace each `[REDACTED]` with `WS_REDACTION_MARK` (`"██ redacted"`, U+2588 U+2588 space `redacted`, SDD-P §12.1) → set `redacted`. The sign character is kept because scrubbing runs on the line content after the first character.
- Truncation after redaction, so the limits apply to what is sent.

## Risks / Trade-offs

- [Redaction makes the diff differ from disk] → `redacted:true` + UI banner "Secrets redacted in this view" (limitation L-10).
- [The mark is indistinguishable from a file that literally contains `██ redacted`] → documented (L-10).

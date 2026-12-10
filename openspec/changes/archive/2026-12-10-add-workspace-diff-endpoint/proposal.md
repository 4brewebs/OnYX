# Proposal: add-workspace-diff-endpoint

**Owner:** Lince. **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.2, §5.5, §5.8; units U1 (diff part) and U3 (diff route). Decisions **D-11** (secrets scrubbed on the server, shown with `WS_REDACTION_MARK`, confirmed by Lucas 2026-12-06 10:29) and L-2 (diffs fetched lazily when a block is opened).

## Why

When the user opens an "On disk" block and a file row, the chat needs the diff of that one file. The endpoint returns file content, so it must accept only paths that are in the current change set, never interpret user input as git options, cap the size, and never leak secrets.

## What Changes

- New `GET /api/v1/workspace/diff?path=P&rev=R` (live view; `&tick=N` is added by `add-workspace-tick-view`).
- `rev` is required; a stale `rev` gives **409** `stale` with the current `boot`/`rev` (never 404).
- `path` must be exactly one of the `files[].path` of that view (main defence), after strict pre-validation (`400 bad_path`).
- Unified diff starting at the first `@@` (headers stripped); untracked files synthesized without git; `null` for binary/symlink/too_large.
- Limits 64 KiB / 2000 lines / 2000 chars per line with `truncated:true`.
- Every line passes through `scrub_secrets`; then, only in the panel serializer, `[REDACTED]` becomes `"██ redacted"` and `redacted:true`. `scrub_secrets` itself is unchanged.
- Busy panel git → `503` + `Retry-After: 1`.

Out of scope: rendering (Vitral's `workspace-chat-block`), tick-view diffs.

## Capabilities

### New Capabilities

### Modified Capabilities

(ADDs requirements to `workspace-view`, introduced by `add-workspace-status-endpoint`.)

## Impact

- Code: `open-onyx/src/workspace_view.rs` (`compute_diff`, `validate_rel_path`); `open-onyx/src/web.rs` (route; `percent_decode` `:3811`, `parse_query_param` `:3800`); `onyx_workspace::scrub_secrets` (`onyx-workspace/src/tools.rs:2679`) is called, not changed.
- Depends on: `add-workspace-status-endpoint`. Parallel with `add-workspace-refresh-triggers` and `add-workspace-sse-event`. Required by Vitral's `workspace-chat-block`.
- No new crates, no `unsafe`.

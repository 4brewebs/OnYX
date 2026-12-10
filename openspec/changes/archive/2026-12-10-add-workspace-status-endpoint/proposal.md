# Proposal: add-workspace-status-endpoint

**Owner:** Lince (server). **Release:** 0.2.1. **Source:** `SDD-workspace-panel.md` v3 §5.1.1–§5.1.2, §5.5–§5.8; units U1 (status part), U2 (watcher core: boot, rev, digest, `fresh`), U3 (status route and D-6 guard). Decisions L-1, D-1, D-2, D-3, D-6, D-9 (§2).

## Why

Lucas decided (L-1, L-2) that the web chat shows "Workspace · On disk": which files differ from `git HEAD`. The front needs a server contract that lists those files safely (no content, no secret paths, no git config execution) and identifies each result with `(boot, rev)` so the SSE event and the diff endpoint can refer to it.

## What Changes

- New authenticated endpoint `GET /api/v1/workspace/status[?fresh=1]`, schema `onyx.web.workspace.v1`, live view only (the `?tick=N` view is `add-workspace-tick-view`).
- Computed by a background watcher thread (`onyx-ws-watch`) with a hardened, time- and output-limited `git` child process; the request thread never runs git (except waiting on `fresh`).
- `(boot, rev)` identity: `boot` random per process, `rev` bumps only when the content digest changes.
- Fetch Metadata guard on every `GET /api/v1/workspace/*` (D-6); existing GETs unchanged.
- In this change the watcher recomputes only on `Initial` (first request) and `Fresh`; automatic triggers come with `add-workspace-refresh-triggers`.

Out of scope: diffs (`add-workspace-diff-endpoint`), SSE (`add-workspace-sse-event`), tick view, `last_run`, any front code (Vitral's `workspace-chat-block`), `base=session` (0.2.2, D-2 follow-up), non-git workspaces fallback (D-3), filesystem watcher (L-1).

## Capabilities

### New Capabilities
- `workspace-view`: read-only view of the workspace's changes versus git for the web UI (status, diff, refresh, tick view).

### Modified Capabilities

## Impact

- Code: new `open-onyx/src/workspace_view.rs` (`mod workspace_view;` in `open-onyx/src/main.rs`); `open-onyx/src/web.rs` (route inside the authenticated `match` at `:2739`; guard extracted from the POST guard at `:2536-2598`; `WebHub` owns `Arc<WorkspaceWatch>`); new test file `open-onyx/tests/web_serve_workspace.rs`.
- API: new `GET /api/v1/workspace/status`. No change to existing routes.
- Depends on: `fix-sandbox-pids-limit` (D-10: the demo and tests that use `shell_exec` fail with `Cannot fork` until it lands).
- Required by: `add-workspace-refresh-triggers`, `add-workspace-diff-endpoint`, `add-workspace-sse-event`, `add-workspace-tick-view`, and Vitral's `workspace-chat-block`.
- No new crates (uses `serde`, `serde_json`, `blake3` already in `open-onyx`), no `unsafe`.

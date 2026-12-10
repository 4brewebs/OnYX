# Design: add-last-run-state

## Context

`publish_snapshot` (`open-onyx/src/web.rs:1609`) builds `WebStateSnapshot` (`:516-547`) and compares it without `version` before notifying (`:1903-1915`). When the debugger is frozen, the graph it receives is the cursor preview (`open-onyx/src/session.rs:51-70`), so a function of that graph follows the cursor automatically. Agent memory kinds: `call`, `say`, `denied`, `observe`, `tool_error` (`onyx-soul-agents/src/runtime.rs:275` `remember`). Verify block formats: `verify.rs:54-73`; untrusted configs are ignored by `[verify]` itself (`verify.rs:14`).

## Decisions

- Pure function `compute_last_run(memory: &[MemEntry], verify_cmds: &[String], trusted: bool) -> Option<WebLastRun>` with unit tests; `WebStateSnapshot.last_run: Option<WebLastRun>` serialized as `null` when `None` (the field is always present).
- Terminal entry for (b)/(c): `observe` / `tool_error` / `denied` with the same request; exit code parsed from the observation.
- Excerpt pipeline: strip CSI (`ESC [ … final byte`) and C0/C1 controls except `\t` → `scrub_secrets` → replace `[REDACTED]` with `WS_REDACTION_MARK` → cut to 200 chars → first 12 lines. `WS_REDACTION_MARK` is defined once in `workspace_view.rs` (introduced by `add-workspace-status-endpoint`); if this change lands first, it defines the constant there and the status change reuses it.

Example:

```json
"last_run": {"run_id": 57, "source": "verify", "is_test": true, "state": "fail", "command": "python -m unittest", "exit_code": 1, "tick": 14, "excerpt": ["test_empty ... FAIL", "AssertionError: 0 is not None"]}
```

## Risks / Trade-offs

- [`/compact` or memory trimming can drop an old run → `null`] [S] → limitation L-8.

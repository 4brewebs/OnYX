# Proposal: fix-trust-store-toml-escape (FIX-103)

**Owner:** Lince. **Release:** 0.2.1 (does not block the tag). **Source:** `SDD-fixes.md` FIX-103; found by Forja while porting tests (`onyx-workspace/tests/trust_store.rs`).

## Why

`trusted_workspaces.toml` is written by `write_trust_records`, which escapes the workspace root with `escape_toml_string`. That function only escapes `\` and `"`. A workspace directory whose name contains `\n` (valid on Unix) is written as a raw line break, so one `root = "…"` value spans two lines. The reader works line by line and rejects the first half (`expected quoted string`), so the **whole** file becomes unreadable: every workspace loses its trust (the evaluation treats an unreadable store as empty) and no workspace can be trusted or revoked until the file is fixed by hand. A name such as `x\nroot = "y"` also forges a line inside the store. The reader already understands `\n`, `\r` and `\t` escapes; only the writer is incomplete.

## What Changes

- The writer escapes line feed and carriage return in the `root` value, so each record keeps its fixed lines and the value reads back identical.
- Paths with `"`, `\`, `#` or a tab keep their current round trip.
- A store that is already corrupt keeps failing closed and is never overwritten (existing behaviour, pinned by `corrupt_store_fails_closed_and_is_not_overwritten`).

Out of scope: repairing stores already corrupted by 0.2.0; escaping other control characters (the reader has no `\uXXXX` support, so that would need a reader change); how `normalize_workspace_key` treats `\` on Unix (it rewrites it to `/`).

## Capabilities

### New Capabilities
- `workspace-trust-store`: how the trust store file records workspace roots and survives hostile path names. Only the requirement this change touches is specified; the rest of Workspace Trust has no baseline spec yet.

### Modified Capabilities

## Impact

- Code: `onyx-workspace/src/trust.rs` — `escape_toml_string` (`:445-447`); caller `write_trust_records` (`:419`).
- Tests: `onyx-workspace/tests/trust_store.rs` (Forja, branch `test/develop-ports` at `67fd3df`): `workspace_path_with_newline_does_not_corrupt_the_store` is `#[ignore]`d there and must pass un-ignored. That file lands in `develop` with the test marked `#[ignore]` only if Lucas approves it; the implementer removes the `#[ignore]` in this change.
- Dependencies: none on other changes.
- No new crates, no `unsafe`.

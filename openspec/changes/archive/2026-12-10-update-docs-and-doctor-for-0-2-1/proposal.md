# Proposal: update-docs-and-doctor-for-0-2-1

**Owner:** Lince (Vitral reviews the front pages). **Release:** 0.2.1, lands **last**. **Source:** `SDD-workspace-panel.md` v3 unit U13 and §9 (known limitations L-1..L-14).

## Why

0.2.1 must ship honest documentation: only what is merged is described as a current capability, and every known limit is written down. `doctor` must explain why the "On disk" view is unavailable when git is missing.

## What Changes

- `docs/manual/` (ES and EN, new chapter 07, `docs/manual/SUMMARY.md` updated): a "Workspace · On disk" page (what it shows, `HEAD` base, endpoints, constants, limits L-1..L-12 that apply, the 0.2.2 `base=session` plan marked as planned) and a "Graph" section in the same chapter — add4345 has no web-graph page — (Lanes / List / Classic modes, new topology fields, R-G6 caveat, milestones on the stream, limits L-13, L-14, L-11).
- Manual chapter 03: `max_pids` scope (if not already done by `fix-sandbox-pids-limit`). Chapter 04: rewind scope and staged changes (if not already done by `fix-checkpoint-restore-scope`).
- `CHANGELOG.md` `[0.2.1]` assembled from the `[Unreleased]` entries of each change; `README.md`/`README_es.md` list the new endpoints.
- `openonyx doctor` prints `Workspace panel needs git` when git cannot be run.
- Each doc statement is checked against the merged code; anything not merged is removed or marked "planned".

## Capabilities

### New Capabilities

### Modified Capabilities
- `cli-doctor`: adds the workspace-panel git line.

## Impact

- Files: `docs/manual/*.md`, `docs/manual/SUMMARY.md`, `CHANGELOG.md`, `README.md`, `README_es.md`, `open-onyx/src/ops.rs` (doctor, around the git checks at `:511-580`).
- Depends on: every other 0.2.1 change (server ones listed in `README-staging.md`, and Vitral's front changes).
- No new crates, no `unsafe`.

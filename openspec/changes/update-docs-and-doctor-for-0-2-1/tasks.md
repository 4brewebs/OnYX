# Tasks

## 1. Doctor

- [ ] 1.1 Add the `Workspace panel needs git` warning to `openonyx doctor` when git cannot be spawned; verify tests `doctor_warns_workspace_panel_needs_git_without_git` (empty `PATH`) and `doctor_has_no_panel_warning_with_git`.

## 2. Manual

- [ ] 2.1 Write the "Workspace · On disk" page (ES `docs/manual/07-espacio-de-trabajo-en-disco.md`, EN `docs/manual/07-workspace-on-disk.md`, both added to `SUMMARY.md`) with endpoints, constants and every limit of `SDD-workspace-panel.md` §9 that concerns the view, word for word in meaning: L-1 (external edits at next tick or Refresh; idle session does not tick; no watcher), L-2 (long `shell_exec` shown when it ends), L-3 (Sprout services seen at next tick), L-4 (agent commit empties the view; `base=session` planned for 0.2.2), L-5 (past tick approximate after shell effects), L-6 (checkpoints have no ref; `git gc` may prune) [S], L-7 (block history in RAM; restart clears it), L-8 (`/compact` may drop `last_run`) [S], L-9 (status > 5 s shows git error timeout), L-10 (secrets redacted; `██ redacted` marker), L-11 (Ctrl+F only open blocks), L-12 (announcement delay up to ~1.2 s); verify `mdbook build docs` and that every statement maps to a merged change.
- [ ] 2.2 Add a "Graph" section to chapter 07 (ES/EN); add4345 has no web-graph page (`docs/world-graph.md` describes the soul `WorldGraph`, not the web view), so do not edit that file except for a link: modes Lanes (default) / List / Classic, the topology fields, R-G6 caveat (L-13), milestones on the stream with up to 15 s delay (L-14), Ctrl+F limit (L-11); verify `mdbook build docs`; Vitral reviews.
- [ ] 2.3 Check chapters 03 and 04 cover FIX-100 and FIX-101 behaviour; verify by reading against the merged code.

## 3. Changelog and README

- [ ] 3.1 Assemble `CHANGELOG.md` `[0.2.1]` from the `[Unreleased]` entries; list the endpoints in `README.md` and `README_es.md`; verify no entry describes an unmerged change.

## 4. Verify

- [ ] 4.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `mdbook build docs`; verify all pass. Adolfo reviews the docs.

## Workflow follow-up

- Version bump and tag `v0.2.1` are Esclavo's, only with Lucas's explicit OK.

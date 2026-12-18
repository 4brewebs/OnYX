# timeline-info Specification

## Purpose

Define the read-only `timeline_info` host tool that exposes structured active timeline, TimeFreeze cursor, milestone, checkpoint, and vault fork-lineage metadata to root agents without leaking raw snapshot blobs, absolute host paths, or relaxing `.onyx/vault/` filesystem isolation.

## Requirements

### Requirement: Read-only timeline and fork lineage inspection tool

`timeline_info` SHALL be exposed to root agents as a read-only tool requiring no approval (allowed in `Build`, `Plan`, and `Explore` modes, unless explicitly denied by permission policy). It SHALL return structured JSON metadata describing `present_tick`, `cursor_tick`, `frozen`, RAM ring range, active branch label, `lineage_root`, `fork_count`, lineage `branches` metadata, active milestone summaries, and recorded/checkpointed effect counts.

#### Scenario: Reporting active branch and sibling forks

- **GIVEN** a vault session `sess-a` with two sibling forks `sess-a.fork-t10` and `sess-a.fork-t10.fork-exp` where `sess-a.fork-t10.fork-exp` is active
- **WHEN** the agent invokes `timeline_info` with `{}`
- **THEN** the JSON reports `active_branch: "sess-a.fork-t10.fork-exp"`, `lineage_root: "sess-a"`, `fork_count: 2`, and `branches` containing all three lineage entries with `parent`, `milestones_count`, and `latest_tick`

#### Scenario: Optional vault session listing

- **GIVEN** a `.onyx/vault/` directory with multiple sessions plus `unassigned` and `subagent-logs`
- **WHEN** `timeline_info` is invoked with `{"include_vault_sessions":true}`
- **THEN** the response includes `vault_sessions` listing only session labels and excluding `unassigned` and `subagent-logs`

### Requirement: Vault isolation and metadata-only exposure

`timeline_info` SHALL NEVER expose raw snapshot bytes, file contents, or absolute host filesystem paths, and SHALL NOT relax `WorkspacePolicy::is_ignored` or Control Plane protections on `.onyx/vault/`. Offline `openonyx replay` SHALL NOT execute host `timeline_info` I/O and SHALL consume recorded observations deterministically.

#### Scenario: Vault remains inaccessible to filesystem tools

- **GIVEN** an active `.onyx/vault/` directory containing `snapshots.onyxpack`
- **WHEN** `timeline_info` returns lineage metadata and `fs_list` is called on `.onyx/vault`
- **THEN** `timeline_info` returns only branch/tick metadata without absolute paths or snapshot payloads, while `fs_list` continues hiding `.onyx/vault`

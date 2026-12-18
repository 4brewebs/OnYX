## ADDED Requirements

### Requirement: Open-Core Read-Only `timeline_search` Host Tool and `QueryTimelineSearch` RPC (`S:\sources\OnYX`)

To locate silent divergence from human intent without opening `.onyx/vault/**` to raw file tools and without burning tens of thousands of tokens re-reading history, `OnYX` (`onyx-workspace` + `open-onyx` + `onyx-engine-proto`) SHALL provide a read-only host timeline search tool **`timeline_search`** (sibling to `timeline_info` under `is_host_timeline_tool`) and matching RPC **`EngineCommand::QueryTimelineSearch { request_id, filter }`**:
1. **Zero-Token Local Scan**: Executes 100 % locally in Rust over the live append-only in-memory `AgentGraph` (including pre-`/compact` `agent.memory` turns, `ws.effect.*`, `ws.effect.symbols`, `ws.plan.text`, `ws.file.*`) plus `PackSnapshotStore` milestone indices, never exposing raw `.onyxpack` blobs or absolute host paths.
2. **Surgical Filters**: Accepts optional `query` (substring/case-insensitive match), `path` (affected file), `symbol` (`onyx-scent` AST symbol), `kind` (`"decision"` | `"mutation"` | `"error"` | `"checkpoint"` | `"compact"` | `"any"`), `from_tick`, `to_tick`, and `limit` (default `8`, hard max `10`).
3. **Strict Scrubbing & Byte Cap**: Every hit (`{ tick, nearest_milestone_tick, kind, tool?, target?, symbols?, snippet, reversibility?, has_git_checkpoint }`) MUST pass through `scrub_secrets` BEFORE truncation; each `snippet` MUST be capped at `<= 160` UTF-8 chars and total serialized output MUST NOT exceed `2048` bytes (~300–500 tokens).
4. **Deterministic Replay**: Recorded as a normal `Reply::observe` in `ONYXTR2` so offline `openonyx replay` reproduces identical state with 0 external calls.

#### Scenario: Agent locates a pre-compaction divergence tick in one cheap call

- **GIVEN** a 70-tick session that compacted at tick 45, where the agent assumed REST instead of gRPC at tick 18 and edited 6 files between ticks 21 and 64
- **WHEN** the agent invokes `timeline_search({ "query": "REST", "kind": "decision" })`
- **THEN** the host scans the append-only in-memory `AgentGraph` in `< 5 ms` (0 LLM scan tokens), returns tick `18` with `nearest_milestone_tick = 17` and a scrubbed snippet in `<= 2 KiB`, and `.onyx/vault/**` remains strictly unreachable to `fs_read`

#### Scenario: Hostile timeline_search with oversized limit or secret in past observation

- **GIVEN** an earlier tool observation contained a leaked token pattern and an agent calls `timeline_search({ "limit": 9999 })`
- **WHEN** the host executes `timeline_search`
- **THEN** `limit` is clamped to `10`, total output stays `<= 2048` bytes, and `scrub_secrets` redacts the secret before serialization

---

### Requirement: Curia Cross-Worker FTS5 Timeline Index and Asymmetric Divergence Surgery

`curia-core` SHALL maintain a tenant-scoped **SQLite FTS5 index** (`timeline_index` + `timeline_fts`) populated incrementally from worker `Milestone`, `ApprovalNeeded`, `PlazaOutbound`, and `ArtifactSealed` events (0 LLM tokens). Operators (via Desktop `Ctrl+K` / Voice Steering) and the **Parent Orchestrator** MAY query `timeline_fts` across all 50 workers and historical missions in `< 5 ms` to pinpoint divergence ticks.

**Asymmetric Safety Invariant (No Autonomous Destructive Rewind):**
- Workers MUST NEVER execute destructive `Rewind` autonomously.
- After pinpointing divergence tick `T_div` and prior clean milestone `T_clean`, the Parent Orchestrator MAY either:
  1. Launch a **non-destructive `Fork`** from `T_clean` under a fresh `execution_id` to explore a corrected branch while preserving the original timeline, OR
  2. Surface a 1-click **`Rewind to T_clean`** approval card to the human operator (Desktop/Mobile) listing `T_div`, `T_clean`, and all auto-reversible files.

#### Scenario: Operator uses contextual steering (`Ctrl+K` or optional voice) to find divergence across workers and fork cleanly

- **GIVEN** worker #4 in Client A switched from gRPC to REST at tick 18 (milestone `t17` clean) and is now at tick 62
- **WHEN** the operator submits via the Steering Bar (`Ctrl+K`, or optional opt-in voice) *"find where we introduced REST and fork before it"*
- **THEN** `curia-core` queries `timeline_fts` + `QueryTimelineSearch` (0 scan tokens), identifies `T_div = 18` / `T_clean = 17`, executes a non-destructive `Fork` from `t17` under a new `execution_id` (preserving the original vault untouched), and opens the new branch ready for gRPC execution

#### Scenario: Autonomous worker attempts to invoke destructive Rewind directly

- **GIVEN** a running worker detects its own earlier mistake via `timeline_search`
- **WHEN** it attempts to rewind its own live timeline without human approval
- **THEN** the engine has no self-rewind tool exposed to workers; the worker can only report `T_div` / `T_clean` and request human confirmation or Parent Orchestrator non-destructive `Fork`

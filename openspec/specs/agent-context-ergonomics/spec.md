# agent-context-ergonomics Specification

## Purpose

Define deterministic context-projection and system-instruction ergonomics for `open-onyx` across all LLM providers (Gemini, OpenAI, and Anthropic): preserving small bounded tool outputs under Tier 1 age cutoffs, framing harness system events with blank-line separation so they never fuse onto user prompts, and structuring base agent instructions as grouped Markdown bullets.

## Requirements

### Requirement: Preserve small tool outputs under Tier 1 age cutoff

When projecting memory beyond `keep_recent_tool_outputs` while total projected bytes remain within `soft_char_budget`, the system SHALL keep tool observations shorter than `min_summary_bytes` (default `4096` bytes) at `Tier0Full` instead of replacing them with `[summary ...]` stubs. Observations at or above `min_summary_bytes` SHALL still degrade to `Tier1Summary`, and observations of any size MAY still degrade to `Tier1Summary` when total bytes exceed `soft_char_budget`. Superseded `fs_read` observations SHALL continue to be invalidated regardless of size.

#### Scenario: Small bounded fs_read and glob_files stay intact

- **GIVEN** a session with a 1,746-byte `fs_read` of `Cargo.toml` and a 9-file `glob_files` output followed by 12 newer tool calls, with total bytes below `soft_char_budget`
- **WHEN** `project_memory` projects the session
- **THEN** both small observations remain `Tier0Full` with their exact lines intact

#### Scenario: Large old observations still summarize to Tier 1

- **GIVEN** a session with observations of 5,000+ bytes older than the last 10 tool calls
- **WHEN** `project_memory` projects the session
- **THEN** those large older observations degrade to `Tier1Summary` stubs preserving coordinates

#### Scenario: Soft budget pressure still enforces Tier 1

- **GIVEN** a `TieredContextConfig` whose `soft_char_budget` is exceeded by older small observations
- **WHEN** `project_memory` projects the session
- **THEN** older small observations degrade to `Tier1Summary` until `total_bytes <= soft_char_budget`

### Requirement: Delimited harness events separated from user prompts

The system SHALL frame non-compaction `system` memory entries in `[system-event]\n…\n[/system-event]\n\n` blocks (prefixed with `\n\n` when immediately preceded by a user turn not ending in a newline) while keeping separate `ProjectedTurn::User` entries so provider block/part merging is preserved and harness notices (`[step]`, `[time-branch]`, `[/fork]`, `[/cancel]`) are never concatenated directly onto the same line as user text on any LLM provider.

#### Scenario: Fork notice followed by a user question

- **GIVEN** a `system` memory entry `[/fork] Branched snapshots (preserved).` immediately followed by a `user` memory entry `how many crates have?`
- **WHEN** `project_memory` projects the session and serializes for Gemini, OpenAI, or Anthropic
- **THEN** the projected `[system-event]` block ends with `\n\n` before `how many crates have?`, so combined text reads `[system-event]\n[/fork] Branched snapshots (preserved).\n[/system-event]\n\nhow many crates have?` and never `preserved).how many`

### Requirement: Tier-2 compaction checkpoint template

`build_compaction_summary` SHALL always emit five sections in fixed order: `goal`, `decisions`, `done`, `pending` and `files`; empty sections render as `(none)` and multiline items (e.g. `active_plan`) keep their indented block.

#### Scenario: Summary contains the five sections in order

- **GIVEN** a conversation memory with user, call, observe and say entries plus an active plan
- **WHEN** `build_compaction_summary` builds the `[session_summary]`
- **THEN** the lines starting with `goal:`, `decisions:`, `done:`, `pending:` and `files:` appear in that order
- **AND** an empty input renders each section as `(none)` and multiline items are not glued with ` | `

### Requirement: Structured grouped-bullet system instruction

`system_instruction_text` SHALL format the base agent instructions as concise grouped Markdown bullet sections rather than a single prose paragraph, while preserving all navigation, tool-boundary, editing, planning, and delegation rules and appending the host OS hint and optional project instructions.

#### Scenario: Grouped bullet structure across providers

- **WHEN** `system_instruction_text("")` is built
- **THEN** it contains multiple section headings (`## `) and bullet items (`- `) covering `scent_outline`, `fs_read`, `shell_exec`, `plan_update`, `fs_edit`, `load_skill`, and `spawn_agent`

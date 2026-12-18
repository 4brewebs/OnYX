# Proposal: harden harness release blockers

**Owner:** Lince (server/sandbox/workspace). **Release:** 0.2.1. **Source:** post-merge audit of proposal1/proposal2 harness behavior on Windows `serve`/`chat` (2026-12-17).

## Why

The guided/free harness modes and the unknown-cost rule are about to ship, but the audit found contract gaps: `free` is only enforced in request projection, `free` plus read-only workspace modes leaves the agent with no executable tool, guided validation reports PASS without any `[verify]` rules, harness switches mutate in-flight turns, and the built-in pricing table applies Gemini Flash rates to any model containing `flash`. Fix these before `release/0.2.1`.

## What Changes

- **`free` runtime boundary:** the soul runtime rejects any tool other than `shell_exec` in `free` mode with a recoverable one-line `tool_error`.
- **`free` + read-only workspace mode:** switching to `free` in `Plan`/`Explore` is rejected, and switching to `Plan`/`Explore` while `free` is active or pending is rejected, naming the mode and `shell_exec`.
- **Guided validation without rules:** no-rule validation is reported as `[verify: SKIPPED] no verify rules configured`, never `PASS`; `Done` keeps the marker and the repair summary.
- **Turn-boundary harness switches:** harness changes are stored as pending while a request/tool/approval is in flight and applied when the agent reaches Idle/Done/Failed; the current turn finishes under the previous mode.
- **Known pricing families:** built-in `flash`/`flash-lite` rates apply only to `gemini-*`; models such as `deepseek-v4.1-flash` report `unknown` cost.

## Capabilities

### New Capabilities
- `harness-release-hardening`: runtime/tool boundaries, workspace-mode compatibility, validation reporting, turn-boundary switching, and unknown-cost classification for optional harness modes.

### Modified Capabilities

## Out of scope

- Harness/phase badges in TUI/PWA.
- Documentation files `ONYX.md`/`AGENTS.md`.
- Test-harness environment flakiness (`opencode`/`agy` version-probe timeouts) and checkpoint handling of untracked `e2e-tests/`.
- New dependencies or changes to `onyx-core`.

## Impact

- Code: `onyx-soul-agents/src/{harness.rs, runtime.rs, vocab.rs, lib.rs}`, `onyx-workspace/src/{policy.rs, tools.rs}`, `open-onyx/src/{command.rs, context.rs}`, tests in `onyx-soul-agents/tests/runtime.rs` and `open-onyx/src/main.rs`.
- Dependencies: builds on `proposal1` (`agent-free-profile`) and `proposal2` (`agent-guided-profile`, `agent-harness-switch`, `llm-model-limits`).
- Compatibility: deterministic graph/replay behavior is preserved; a new internal `harness_pending` attribute is written only while a switch is pending or empty-cleared after applying.

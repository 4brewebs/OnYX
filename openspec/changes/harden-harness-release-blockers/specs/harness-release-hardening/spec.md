## ADDED Requirements

### Requirement: Free harness enforces shell_exec in the soul runtime

The system SHALL allow the `free` harness to dispatch only `shell_exec`; any call to another tool with a declared tool entry SHALL NOT dispatch and SHALL append a one-line recoverable `tool_error` naming `free`, the rejected tool, and `shell_exec`.

#### Scenario: Non-shell tool in free is rejected without dispatch

- **GIVEN** an agent in `free` harness with `fs_write` and `shell_exec` declared
- **WHEN** the model replies with a call to `fs_write`
- **THEN** no `ev_tool_call` is emitted, a `tool_error` memory entry names `free`, `fs_write` and `shell_exec`, and the agent returns to Idle for the next request

#### Scenario: Shell tool remains allowed in free

- **GIVEN** the same agent after the rejected call
- **WHEN** the model replies with a call to `shell_exec`
- **THEN** one `ev_tool_call` is emitted for `shell_exec`

### Requirement: Free harness requires a writable workspace mode

The system SHALL reject `/harness free` when the current workspace mode is `Plan` or `Explore`, and SHALL reject `/mode plan` or `/mode explore` when the effective or pending harness is `free`; the mode/harness remains unchanged and the reply names `free`, `shell_exec`, and the read-only mode.

#### Scenario: Free rejected in Plan

- **GIVEN** an agent in `classic` mode and workspace mode `Plan`
- **WHEN** the user sends `/harness free`
- **THEN** the harness stays `classic`, the workspace mode stays `Plan`, and the reply names `free`, `PLAN`, and `shell_exec`

#### Scenario: Plan rejected while free is active or pending

- **GIVEN** an agent with `free` harness active (or a pending switch to `free`)
- **WHEN** the user sends `/mode plan`
- **THEN** the workspace mode stays `BUILD` and the reply reports the rejection naming `free`, `PLAN`, and `shell_exec`

#### Scenario: Build allows free and classic allows Plan

- **GIVEN** an agent in `classic` mode in `BUILD`
- **WHEN** the user sends `/harness free`, then `/harness classic`, then `/mode plan`
- **THEN** `free` is accepted in `BUILD`, `classic` is accepted, and `Plan` is accepted once the harness is no longer `free`

### Requirement: Guided validation without verify rules reports skipped

The system SHALL report validation with no configured `[verify]` rules as `[verify: SKIPPED] no verify rules configured` and SHALL NOT emit `[verify: PASS]`; completing `Done` SHALL retain the skipped marker and any repair summary.

#### Scenario: Validate phase without rules finishes skipped

- **GIVEN** a guided agent in `validate` phase and no `[verify]` rules configured
- **WHEN** the validate step runs
- **THEN** the agent finishes `Done` with `[verify: SKIPPED] no verify rules configured` and no memory or result containing `[verify: PASS]`

#### Scenario: Repair refusal keeps skipped marker plus summary

- **GIVEN** a guided agent whose repair turn ends with the text `no pude arreglarlo` and no `[verify]` rules
- **WHEN** validation completes
- **THEN** the `Done` result contains `[verify: SKIPPED] no verify rules configured` and `no pude arreglarlo`

### Requirement: Harness switches apply at the turn boundary

Harness mode changes SHALL apply only when no request/tool/approval is in flight; an in-flight reply and its subsequent tool result SHALL finish under the previous mode, and the next request SHALL use the new mode. Pending changes SHALL be recorded in the graph and cleared when applied.

#### Scenario: Reply before event and tool result after event

- **GIVEN** a `classic` agent with a pending request
- **WHEN** the inbox contains a tool-call reply, then `ev_harness_set guided`, then the matching tool result
- **THEN** the tool call dispatches under `classic`, the pending switch is stored, and after the tool result the next request opens under `guided` with phase `localise`

#### Scenario: Switch while a tool call is in flight

- **GIVEN** an agent in `classic` waiting for a tool result
- **WHEN** `ev_harness_set free` is processed
- **THEN** the harness remains `classic` until the tool result returns, then becomes `free` before the next request

#### Scenario: Idle or terminal switch applies immediately

- **GIVEN** an agent in `Idle`, `Done` or `Failed`
- **WHEN** `ev_harness_set` arrives
- **THEN** the harness changes immediately and, when entering `guided`, the stored phase is preserved or initialized to `localise`

### Requirement: Built-in pricing is restricted to known model families

Built-in cost estimation SHALL apply Gemini Flash/Flash-Lite rates only to `gemini-*` models and SHALL report cost as `unknown` (`None`) for models outside known pricing families, including non-Gemini models whose names contain `flash` such as `deepseek-v4.1-flash`.

#### Scenario: DeepSeek Flash reports unknown cost

- **GIVEN** usage tokens for `deepseek-v4.1-flash` and no profile price
- **WHEN** cost is estimated or recorded in telemetry
- **THEN** the estimate is `None` and telemetry reports `estimated_cost_usd = null` / `cost unknown`

#### Scenario: Gemini Flash remains known

- **GIVEN** usage tokens for `gemini-2.5-flash` or `gemini-2.5-flash-lite`
- **WHEN** cost is estimated
- **THEN** a positive cost is returned and `gemini-2.5-flash-lite` is cheaper than `gemini-2.5-flash`

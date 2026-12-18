# llm-setup-manager Specification

## Purpose
Allow `openonyx chat` and `openonyx serve` to start without a preconfigured LLM provider and provide a centralized, zero-telemetry, zero-secret-persistence setup and profile manager across the Web PWA and TUI.

## Requirements

### Requirement: Unconfigured interactive startup with no default provider
Interactive sessions (`openonyx chat` and `openonyx serve`) SHALL start cleanly in an `unconfigured` state when no CLI provider, environment credentials, or available config profile are provided, without defaulting to Gemini or failing at startup. Headless modes (`openonyx run`, `openonyx bench`) MUST continue requiring a resolved LLM target at startup.

#### Scenario: Serve starts without any API keys or flags
- **GIVEN** an environment with no `GEMINI_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `ONYX_API_KEY`, or `ONYX_PROVIDER` and no available profiles in `config.toml`
- **WHEN** `openonyx serve` starts
- **THEN** the server binds and serves `/` cleanly with `state.llm.configured === false`
- **AND** no outbound LLM network request is attempted while `unconfigured`

#### Scenario: Prompt rejected cleanly while unconfigured
- **GIVEN** a running session with `configured === false`
- **WHEN** the user submits a chat prompt
- **THEN** the runtime reports an actionable message directing the user to configure an LLM target and makes zero outbound API calls

#### Scenario: Subagent spawn while unconfigured
- **GIVEN** a running session with `configured === false`
- **WHEN** the user runs `/spawn <task>`
- **THEN** no outbound LLM request is attempted and the subagent receives the actionable "No LLM provider is configured yet" response

### Requirement: Zero secret persistence and zero timeline leakage
An API key entered through the interactive setup form (Web PWA or TUI) SHALL live exclusively in session RAM (`LlmKeySource::SessionMemory`), MUST NEVER be written to any file on disk, MUST NEVER be returned by `/api/v1/state` or any HTTP endpoint, and MUST NEVER pass through `/api/v1/command`, ticks, `WorldGraph`, `ONYXTR2` transcripts, or snapshots.

#### Scenario: Configure session via dedicated endpoint without leaking key
- **GIVEN** an authenticated Web PWA session
- **WHEN** the client submits `POST /api/v1/llm/config` with `provider`, `model`, and an `api_key`
- **THEN** the active session target becomes `configured === true` in RAM
- **AND** `GET /api/v1/state` JSON contains `"configured":true` and NEVER contains the submitted `api_key` or any `api_key_env`

#### Scenario: Saving a profile persists metadata only to user global config
- **GIVEN** the user chooses to save a profile from the setup form with an `api_key` filled in
- **WHEN** the profile is written to `~/.onyx/config.toml`
- **THEN** the file contains only non-secret profile metadata (`id`, `provider`, `model`, `effort`, `api_base`, optional `api_key_env` name)
- **AND** the file NEVER contains the `api_key` value and the repository `.onyx/config.toml` is untouched

### Requirement: Host validation and zero telemetry preserved
Configuring a custom `api_base` through the setup manager SHALL apply `validate_api_base` identically to CLI and config profiles, rejecting credential exfiltration to unofficial remote hosts unless the user explicitly enables the custom-host opt-in. Opening or using the setup UI MUST NOT emit telemetry or external network requests.

#### Scenario: Remote custom endpoint with API key requires explicit opt-in
- **GIVEN** a user enters `https://evil.example/v1` with a non-empty `api_key` and `allow_custom_auth_host: false`
- **WHEN** `POST /api/v1/llm/config` is called
- **THEN** the server rejects the request with HTTP 400 and keeps the previous target intact

### Requirement: Auto-detected profile honors CLI overrides
When `chat` or `serve` start without an explicit `--provider` and auto-select an available `[[llm_profiles]]` profile, explicit CLI `--thinking-budget` / `ANTHROPIC_THINKING_BUDGET` and `--api-base` SHALL still apply to the resolved session target, with `api_base` re-validated by `validate_api_base`.

#### Scenario: Auto-detected profile honors CLI overrides
- **GIVEN** an available `[[llm_profiles]]` profile and no explicit `--provider`
- **WHEN** `openonyx chat --thinking-budget 4096 --api-base http://127.0.0.1:12345/v1` starts
- **THEN** the resolved session target uses the CLI thinking budget and the CLI `api_base` (re-validated with `validate_api_base`) over the profile values

### Requirement: Centralized Web PWA and TUI LLM setup UI
The Web PWA (`#llm-modal`) and the TUI (`/llm` overlay and `Ctrl+K`) SHALL provide a unified form to select existing profiles or configure provider, model, optional endpoint (`api_base`), RAM-only API key (`type="password"` / masked), optional env-var name (`api_key_env`), and effort, opening automatically once when starting `unconfigured`, while preserving existing CLI/env and `config.toml` configuration paths.

#### Scenario: Unconfigured PWA opens setup form under strict CSP
- **GIVEN** the Web PWA receives `state.llm.configured === false`
- **WHEN** the page renders under strict CSP and Trusted Types
- **THEN** `#llm-config-value` displays `"Not configured"`, the setup form controls (`#llm-provider-select`, `#llm-model-input`, `#llm-api-base-input`, `#llm-api-key-input`) are reachable, and zero CSP violations occur

## Why

Starting `openonyx chat` or `openonyx serve` currently requires a preconfigured provider/API key and silently defaults to Gemini (`GEMINI_API_KEY`). Users who want to pick a provider, endpoint, model, or profile interactively—without exporting shell variables first or editing TOML by hand—hit an immediate startup failure.

## What Changes

- Interactive modes (`openonyx chat` and `openonyx serve`) MAY start with no LLM configured (`unconfigured` state) instead of defaulting to Gemini or failing when no CLI/env/profile target is set. Headless modes (`openonyx run`, `openonyx bench`) keep requiring a resolved LLM at startup.
- Keep existing CLI/env flags and `[[llm_profiles]]` config files unchanged, and add a third, guided path: a centralized LLM Setup & Profile Manager in both the Web PWA (`#llm-modal`) and the TUI (`/llm` overlay + `Ctrl+K`), which opens automatically when starting `unconfigured`.
- Add an authenticated, CSRF-protected `POST /api/v1/llm/config` endpoint (never routed through `/api/v1/command`) so session LLM settings and optional API keys never enter ticks, `WorldGraph`, `ONYXTR2` transcripts, snapshots, or logs.
- Enforce zero secret persistence: an API key typed in the form lives **exclusively in session RAM** (`LlmKeySource::SessionMemory`) and is never written to disk or echoed back in `/api/v1/state`. Optional "Save profile to `~/.onyx/config.toml`" writes non-secret metadata only (`id`, `provider`, `model`, `effort`, `api_base`, optional `api_key_env` variable name) and never touches repository `.onyx/config.toml`.
- Keep all existing security gates intact: `validate_api_base` blocks credential exfiltration to unofficial remote hosts unless the user explicitly opts in, zero telemetry, and zero external requests while `unconfigured`.

## Impact

- Capability: `llm-setup-manager` (new).
- Files: `open-onyx/src/llm_profile.rs`, `open-onyx/src/main.rs`, `open-onyx/src/web.rs`, `open-onyx/src/tui.rs`, `open-onyx/src/command.rs`, `open-onyx/web/index.html`, `open-onyx/web/app.js`, `open-onyx/web/styles.css`, `open-onyx/web/tests/pwa-ux.{html,js}`, `open-onyx/tests/web_browser.rs`.
- No new crates, no `unsafe`, zero changes to `ONYXTR2` or snapshot formats.

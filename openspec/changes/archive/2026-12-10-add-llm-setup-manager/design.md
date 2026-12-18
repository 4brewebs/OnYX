## Design Notes

### Startup Resolution (`resolve_llm_config_interactive`)
- Precedence remains: explicit CLI/env (`--provider` / `ONYX_PROVIDER` / `--model` / explicit `*_API_KEY`) > first available `[[llm_profiles]]` entry if present > `unconfigured` (no default provider assumed).
- When `unconfigured`, `LlmProfileHandle::new_unconfigured(profiles, allow_custom_auth_host, project_instructions, timeouts)` initializes `configured: false`.
- Before dispatching any LLM turn (`AsyncLlmDriver` / `execute_llm_turn`), the runtime checks `profile_handle.is_configured()`. If false, it emits a clean, actionable user-facing notice without performing any network I/O or advancing LLM state.

### Security & Zero-Secret Persistence
- `LlmKeySource::SessionMemory(String)` stores an interactively provided key solely inside the in-memory `Mutex<LlmRegistryState>` of the running process.
- `WebLlmSnapshot` exposes `{ configured, active_profile, provider, model, effort, api_base, has_api_key, is_local_endpoint, profiles }` — **never** `api_key` and **never** `api_key_env`.
- `POST /api/v1/llm/config` requires session authentication (`AuthLayer`) and same-origin CSRF checks, and mutates `LlmProfileHandle` directly without pushing to `/api/v1/command` or recording ticks.
- Optional profile save (`save_profile`) writes strictly to the user-level global config (`~/.onyx/config.toml`, never workspace `.onyx/config.toml`), persisting only `id`, `provider`, `model`, `effort`, `api_base`, and optional `api_key_env` (environment variable **name**). Any `api_key` value is strictly stripped and never serialized.

### UI & TUI Surfaces
- **Web PWA:** `#llm-modal` adds endpoint (`#llm-api-base-input`), RAM-only API key (`#llm-api-key-input`, `type="password"`), optional env-var name (`#llm-api-key-env-input`), custom-host opt-in checkbox (`#llm-allow-custom-host`), optional profile name (`#llm-profile-id-input`), *"Apply to session"* and *"Save profile (~/.onyx/config.toml)"* buttons, plus clear *"RAM only — never saved to disk"* notice. When `state.llm.configured === false`, a non-blocking banner prompts setup and `#llm-modal` opens automatically once on initial load.
- **TUI:** `/llm` (and `Ctrl+K` entry) opens a keyboard-navigable modal overlay showing registered profiles and an inline setup form (provider, model, endpoint, masked RAM-only API key, env var name, effort, optional save-profile to `~/.onyx/config.toml`). Opens automatically once on startup if `unconfigured`.

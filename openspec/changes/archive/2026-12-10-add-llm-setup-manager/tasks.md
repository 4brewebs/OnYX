## 1. Core LLM registry & interactive startup
- [x] 1.1 `open-onyx/src/llm_profile.rs`: add `configured: bool`, `LlmProfileHandle::new_unconfigured(...)`, `LlmKeySource::SessionMemory(String)`, `configure_session_target(...)`, `upsert_user_profile(...)`, `delete_user_profile(...)`, and `save_profile_to_user_config` / `delete_profile_from_user_config` (strictly non-secret metadata in `~/.onyx/config.toml`, never `api_key`).
- [x] 1.2 `open-onyx/src/main.rs`: add `resolve_llm_config_interactive(...)` for `launch_interactive_chat` and `launch_web_serve` so missing CLI/env/profile starts in `unconfigured` instead of defaulting to Gemini or failing; guard LLM turn execution when `!configured`.

## 2. Web API & PWA centralized setup UI
- [x] 2.1 `open-onyx/src/web.rs`: extend `WebLlmSnapshot` with `configured: bool` and `api_base: Option<String>` (still zero `api_key` / `api_key_env`), add authenticated + CSRF-checked `POST /api/v1/llm/config` supporting `configure`, `select_profile`, `save_profile`, and `delete_profile`.
- [x] 2.2 `open-onyx/web/{index.html,app.js,styles.css}`: upgrade `#llm-modal` into the centralized LLM Setup & Profile Manager (provider, model, endpoint, RAM-only password API key with clear zero-disk notice, optional env-var name, custom-host opt-in, optional profile id + save/delete to `~/.onyx/config.toml`), auto-open once when `!configured`.

## 3. TUI `/llm` interactive setup overlay
- [x] 3.1 `open-onyx/src/{command.rs,tui.rs,main.rs}`: add `/llm` slash command + `Ctrl+K` entry + keyboard-navigable TUI setup overlay (auto-opened once when starting `unconfigured`) with profile selection, masked RAM-only API key input, endpoint/model/provider/effort fields, and optional non-secret profile save to `~/.onyx/config.toml`.

## 4. Verification
- [x] 4.1 Add Rust unit tests (`llm_profile.rs`, `web.rs`, `main.rs`) covering unconfigured startup, zero secret leakage in `/api/v1/state` and `~/.onyx/config.toml`, custom-host guard, and RAM hot-swap.
- [x] 4.2 Add Chrome real Level H assertions in `open-onyx/web/tests/pwa-ux.js` for `configured: false` and setup form controls under strict CSP.
- [x] 4.3 Run Windows Chrome `web_browser`, WSL full tests + `clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --check`, and `openspec validate --all --strict`.

//! Cambio dinámico en caliente de proveedor/modelo/perfil/esfuerzo LLM
//! (`SDD-03` `REQ-03.6` + hot-swap LLM).
//!
//! Aquí viven `LlmProvider`, `LlmConfig` y `validate_api_base` (movidos de
//! `main.rs` para compartirlos entre arranque CLI, TUI y Web sin duplicar), y
//! `LlmProfileHandle`: el registro thread-safe de perfiles
//! `[[llm_profiles]]` (cargados por `onyx-workspace`) + el objetivo LLM activo.
//!
//! **Seguridad:**
//! - `public_snapshot()` **nunca** expone `api_key` ni `api_key_env` (solo
//!   metadatos: id, provider, model, effort, disponibilidad).
//! - Cada `api_base` declarada se valida con [`validate_api_base`] en el
//!   registro; un perfil remoto que filtraría credenciales queda `unavailable`.
//! - El valor de la credencial se resuelve **siempre** desde la variable de
//!   entorno nombrada (o desde el arranque CLI para `"default"`); jamás se
//!   persiste en `config.toml` ni en snapshots.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::anthropic::DEFAULT_ANTHROPIC_MODEL;
use crate::context::{ModelPricing, ReasoningEffort};
use crate::gemini::DEFAULT_GEMINI_MODEL;
use crate::openai::DEFAULT_OPENAI_MODEL;
use onyx_workspace::{LlmProfileConfig, RecordedLlmProfile};

/// Known OpenAI-compatible endpoints (allowed to receive a key without the
/// arbitrary custom-host opt-in).
pub(crate) const OPENROUTER_API_BASE: &str = "https://openrouter.ai/api/v1";
pub(crate) const OPENCODE_GO_API_BASE: &str = "https://opencode.ai/inference/go/openai/v1";
pub(crate) const OPENCODE_CONSOLE_API_BASE: &str = "https://opencode.ai/inference/openai/v1";

/// Normalizes common OpenAI-compatible base URL spellings (OpenRouter origin,
/// OpenCode Go/Console gateway paths) so a user can paste the base URL shown by
/// the provider without knowing the exact `/v1` suffix.
pub(crate) fn normalize_api_base(provider: LlmProvider, raw_url: &str) -> String {
    let trimmed = raw_url.trim().trim_end_matches('/');
    if provider != LlmProvider::OpenAi {
        return trimmed.to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "https://openrouter.ai" {
        return OPENROUTER_API_BASE.to_string();
    }
    if lower == "https://opencode.ai/inference/go" {
        return OPENCODE_GO_API_BASE.to_string();
    }
    if lower == "https://opencode.ai/inference" {
        return OPENCODE_CONSOLE_API_BASE.to_string();
    }
    if lower == "https://opencode.ai/inference/go/v1" {
        return OPENCODE_GO_API_BASE.to_string();
    }
    if lower == "https://opencode.ai/inference/v1" {
        return OPENCODE_CONSOLE_API_BASE.to_string();
    }
    trimmed.to_string()
}

/// Environment variable candidates for the provider (and endpoint host, when
/// the base URL identifies OpenRouter/OpenCode), in deterministic order.
pub(crate) fn env_key_candidates(
    provider: LlmProvider,
    api_base: Option<&str>,
) -> Vec<&'static str> {
    match provider {
        LlmProvider::Gemini => vec!["GEMINI_API_KEY", "ONYX_API_KEY"],
        LlmProvider::Anthropic => vec!["ANTHROPIC_API_KEY", "ONYX_API_KEY"],
        LlmProvider::OpenAi => {
            let host = api_base
                .map(|raw| {
                    let normalized = normalize_api_base(provider, raw);
                    api_base_host(&normalized).to_string()
                })
                .unwrap_or_default()
                .to_ascii_lowercase();
            if host == "openrouter.ai" {
                vec!["OPENROUTER_API_KEY", "ONYX_API_KEY"]
            } else if host == "opencode.ai" {
                vec!["OPENCODE_API_KEY", "ONYX_API_KEY"]
            } else {
                vec!["OPENAI_API_KEY", "ONYX_API_KEY"]
            }
        }
    }
}

pub(crate) fn env_key_for_base(provider: LlmProvider, api_base: Option<&str>) -> Option<String> {
    env_key_candidates(provider, api_base)
        .iter()
        .find_map(|name| env::var(*name).ok())
        .filter(|k| !k.trim().is_empty())
}

pub(crate) fn key_env_hint(provider: LlmProvider, api_base: Option<&str>) -> &'static str {
    env_key_candidates(provider, api_base)
        .first()
        .copied()
        .unwrap_or("ONYX_API_KEY")
}

/// Proveedor LLM soportado por el harness (arranque y hot-swap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LlmProvider {
    Gemini,
    OpenAi,
    Anthropic,
}

impl LlmProvider {
    /// Todos los proveedores, en orden estable (para snapshots deterministas).
    pub(crate) const ALL: [LlmProvider; 3] = [Self::Gemini, Self::OpenAi, Self::Anthropic];

    pub(crate) fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "gemini" => Ok(Self::Gemini),
            "openai" => Ok(Self::OpenAi),
            "anthropic" => Ok(Self::Anthropic),
            other => Err(format!(
                "unsupported provider `{other}` (expected `gemini`, `openai` or `anthropic`)"
            )),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
        }
    }

    /// Modelo por defecto del proveedor (mismo contrato que el arranque CLI).
    pub(crate) fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => DEFAULT_GEMINI_MODEL,
            Self::OpenAi => DEFAULT_OPENAI_MODEL,
            Self::Anthropic => DEFAULT_ANTHROPIC_MODEL,
        }
    }

    /// Variable de entorno estándar de la API key del proveedor.
    pub(crate) fn api_key_env(self) -> &'static str {
        match self {
            Self::Gemini => "GEMINI_API_KEY",
            Self::OpenAi => "OPENAI_API_KEY",
            Self::Anthropic => "ANTHROPIC_API_KEY",
        }
    }

    /// Variables de entorno candidatas al base URL, en orden de preferencia
    /// (mismo contrato que el arranque CLI).
    pub(crate) fn api_base_envs(self) -> &'static [&'static str] {
        match self {
            Self::Gemini => &["GEMINI_API_BASE"],
            Self::OpenAi => &["OPENAI_API_BASE", "OPENAI_BASE_URL"],
            Self::Anthropic => &["ANTHROPIC_API_BASE"],
        }
    }
}

/// `FIX-02`: timeouts de las peticiones HTTP a los proveedores LLM.
///
/// `connect` = TCP/TLS hasta la conexión establecida (corto: 10–30 s).
/// `read` = tiempo máximo entre bytes/chunks de la respuesta (SSE: 60–120 s
/// por chunk; los streams LLM pueden tardar mucho entre chunks). Sin timeouts
/// explícitos ureq **no tiene tope de read** y un proveedor colgado deja el
/// bucle de sesión `serve`/`chat` bloqueado para siempre (`session.rs:718`).
///
/// Resolución: CLI (`--llm-timeout-connect` / `--llm-timeout-read`) > env
/// (`ONYX_LLM_TIMEOUT_CONNECT_SECS` / `ONYX_LLM_TIMEOUT_READ_SECS`) > default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LlmTimeouts {
    pub(crate) connect: Duration,
    pub(crate) read: Duration,
}

impl LlmTimeouts {
    /// Defaults: connect corto (30 s) y read por chunk (120 s).
    pub(crate) const DEFAULT: Self = Self {
        connect: Duration::from_secs(30),
        read: Duration::from_secs(120),
    };
}

impl Default for LlmTimeouts {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Configuración LLM efectiva de una sesión (arranque CLI o objetivo activo).
/// Harness variant selected by an LLM profile (`harness = "classic"` default,
/// `"guided"` for proposal2 D-6/D-7, or `"free"` for proposal1 D-6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LlmHarness {
    Guided,
    #[default]
    Classic,
    Free,
}

impl LlmHarness {
    pub(crate) fn from_config(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "guided" => Self::Guided,
            "free" => Self::Free,
            _ => Self::Classic,
        }
    }

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "guided" => Some(Self::Guided),
            "classic" => Some(Self::Classic),
            "free" => Some(Self::Free),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Guided => "guided",
            Self::Classic => "classic",
            Self::Free => "free",
        }
    }
}

#[derive(Clone)]
pub(crate) struct LlmConfig {
    pub(crate) provider: LlmProvider,
    pub(crate) harness: LlmHarness,
    pub(crate) api_key: String,
    pub(crate) model: String,
    pub(crate) effort: Option<ReasoningEffort>,
    /// proposal2 D-1: optional model window from the profile.
    pub(crate) context_tokens: Option<usize>,
    /// proposal2 D-1: optional explicit prices from the profile.
    pub(crate) pricing: Option<ModelPricing>,
    /// Presupuesto explícito de extended thinking Anthropic (`REQ-04.2`):
    /// `--thinking-budget` / `ANTHROPIC_THINKING_BUDGET` (`Some(0)` = off
    /// explícito; `None` = se deriva de `--effort`). Solo aplica a Anthropic.
    pub(crate) thinking_budget: Option<u64>,
    pub(crate) api_base: Option<String>,
    pub(crate) project_instructions: String,
    /// `FIX-02`: timeouts HTTP de las llamadas al proveedor (por sesión).
    pub(crate) timeouts: LlmTimeouts,
}

/// `true` si un host de base URL es loopback (`localhost`, `127.0.0.1`, `::1`, `*.localhost`):
/// los endpoints locales (Ollama/vLLM/LM Studio) no acumulan coste estimado.
pub(crate) fn is_loopback_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "localhost" || lower == "127.0.0.1" || lower == "::1" || lower.ends_with(".localhost")
}

fn is_official_provider_host(provider: LlmProvider, host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    match provider {
        LlmProvider::Gemini => lower == "generativelanguage.googleapis.com",
        LlmProvider::OpenAi => matches!(
            lower.as_str(),
            "api.openai.com" | "openrouter.ai" | "opencode.ai"
        ),
        LlmProvider::Anthropic => lower == "api.anthropic.com",
    }
}

/// Valida un base URL de endpoint (`--api-base`, `*_API_BASE` o perfil
/// `[[llm_profiles]]`):
/// - Permite `http://` **solo** en loopback (`localhost`, `127.0.0.1`, `[::1]`, `*.localhost`).
/// - Exige `https://` para cualquier host remoto.
/// - Bloquea envío de credenciales (`api_key` no vacía) a hosts remotos no oficiales salvo
///   opt-in explícito del usuario (`--allow-custom-auth-host` / `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`);
///   **nunca** se concede desde `.onyx/config.toml`.
pub(crate) fn validate_api_base(
    provider: LlmProvider,
    raw_url: &str,
    has_api_key: bool,
    allow_custom_auth_host: bool,
) -> Result<String, String> {
    let normalized = normalize_api_base(provider, raw_url);
    let trimmed = normalized.as_str();
    if trimmed.is_empty() {
        return Err("--api-base must not be empty".to_string());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!(
            "invalid --api-base `{trimmed}`: whitespace/control characters not allowed"
        ));
    }

    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!(
            "invalid --api-base `{trimmed}`: scheme must be `https://` (or `http://` for loopback hosts)"
        ));
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err(format!("invalid --api-base `{trimmed}`: missing host"));
    }
    if authority.contains('@') {
        return Err(format!(
            "invalid --api-base `{trimmed}`: embedded credentials (`user:pass@host`) are not allowed"
        ));
    }

    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = bracketed.split_once(']') else {
            return Err(format!(
                "invalid --api-base `{trimmed}`: unclosed IPv6 bracket"
            ));
        };
        if !tail.is_empty() && !tail.starts_with(':') {
            return Err(format!(
                "invalid --api-base `{trimmed}`: invalid authority after `]`"
            ));
        }
        ipv6
    } else {
        authority.split(':').next().unwrap_or("")
    };

    if host.is_empty() {
        return Err(format!("invalid --api-base `{trimmed}`: empty host"));
    }

    let loopback = is_loopback_host(host);
    if !is_https && !loopback {
        return Err(format!(
            "refusing insecure `http://` --api-base for remote host `{host}`: use `https://` (`http://` is only permitted for loopback hosts like `localhost`, `127.0.0.1`, or `[::1]`)"
        ));
    }

    if !loopback
        && !is_official_provider_host(provider, host)
        && has_api_key
        && !allow_custom_auth_host
    {
        return Err(format!(
            "refusing to send API key to non-official remote host `{host}`: pass `--allow-custom-auth-host` (or set `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`) to explicitly authorize sending credentials to this endpoint"
        ));
    }

    Ok(normalized)
}

/// Snapshot **inmutable** del objetivo LLM activo, tomado en el momento del
/// despacho de cada llamada: un cambio en caliente nunca muta una petición
/// HTTP en vuelo.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedLlmTarget {
    pub(crate) profile_id: String,
    pub(crate) provider: LlmProvider,
    pub(crate) harness: LlmHarness,
    pub(crate) model: String,
    pub(crate) effort: Option<ReasoningEffort>,
    pub(crate) context_tokens: Option<usize>,
    pub(crate) pricing: Option<ModelPricing>,
    /// Presupuesto explícito de extended thinking Anthropic (`REQ-04.2`),
    /// conservado en caliente al cambiar provider/modelo/esfuerzo.
    pub(crate) thinking_budget: Option<u64>,
    pub(crate) api_key: String,
    pub(crate) api_base: Option<String>,
    pub(crate) is_local_endpoint: bool,
    pub(crate) project_instructions: Arc<String>,
}

/// Etiqueta pública del esfuerzo (`None` → `"auto"`).
pub(crate) fn effort_label(effort: Option<ReasoningEffort>) -> &'static str {
    match effort {
        Some(e) => e.as_str(),
        None => "auto",
    }
}

/// Metadatos públicos de un perfil registrado (**sin** credenciales).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LlmProfilePublicEntry {
    pub(crate) id: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) effort: String,
    pub(crate) api_base: Option<String>,
    pub(crate) available: bool,
    pub(crate) unavailable_reason: Option<String>,
}

/// Non-secret last-used LLM target persisted in `~/.onyx/llm_state.json` so the
/// selector pre-fills the user's last choice across `chat`/`serve` runs. The
/// API key is never stored (only the optional env var name hint).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct RememberedLlmSelection {
    pub(crate) profile_id: Option<String>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) effort: Option<String>,
    pub(crate) api_base: Option<String>,
    pub(crate) api_key_env: Option<String>,
}

/// Public part of [`RememberedLlmSelection`] (never exposes `api_key_env`).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct LlmRememberedPublic {
    pub(crate) profile_id: Option<String>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) effort: Option<String>,
    pub(crate) api_base: Option<String>,
}

impl From<&RememberedLlmSelection> for LlmRememberedPublic {
    fn from(r: &RememberedLlmSelection) -> Self {
        Self {
            profile_id: r.profile_id.clone(),
            provider: r.provider.clone(),
            model: r.model.clone(),
            effort: r.effort.clone(),
            api_base: r.api_base.clone(),
        }
    }
}

#[cfg(test)]
thread_local! {
    static TEST_LLM_STATE_PATH: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Test-only RAII guard: redirects `load_remembered_llm` on this thread to a
/// temporary file without mutating process-wide environment variables.
#[cfg(test)]
pub(crate) struct TestLlmStatePathGuard {
    prev: Option<PathBuf>,
}

#[cfg(test)]
impl Drop for TestLlmStatePathGuard {
    fn drop(&mut self) {
        let prev = self.prev.take();
        TEST_LLM_STATE_PATH.with(|slot| *slot.borrow_mut() = prev);
    }
}

#[cfg(test)]
pub(crate) fn use_test_llm_state_path(path: &Path) -> TestLlmStatePathGuard {
    let prev = TEST_LLM_STATE_PATH.with(|slot| {
        let mut slot = slot.borrow_mut();
        slot.replace(path.to_path_buf())
    });
    TestLlmStatePathGuard { prev }
}

pub(crate) fn user_llm_state_path() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path) = TEST_LLM_STATE_PATH.with(|slot| slot.borrow().clone()) {
        return Some(path);
    }
    if let Some(raw) = env::var_os("ONYX_LLM_STATE_PATH") {
        let p = PathBuf::from(raw);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    // Unit tests must never read/write the real user home state unless they
    // explicitly opt in via `ONYX_LLM_STATE_PATH` or the thread-local guard.
    if cfg!(test) {
        return None;
    }
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".onyx").join("llm_state.json"))
}

pub(crate) fn load_remembered_llm() -> Option<RememberedLlmSelection> {
    let path = user_llm_state_path()?;
    let raw = fs::read_to_string(path).ok()?;
    let parsed: RememberedLlmSelection = serde_json::from_str(&raw).ok()?;
    if parsed.provider.trim().is_empty() && parsed.model.trim().is_empty() {
        return None;
    }
    Some(parsed)
}

pub(crate) fn save_remembered_llm_to_path(
    path: &Path,
    sel: &RememberedLlmSelection,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create `{}`: {e}", parent.display()))?;
        }
    }
    let body = serde_json::to_string_pretty(sel)
        .map_err(|e| format!("failed to serialize LLM state: {e}"))?;
    fs::write(path, body).map_err(|e| format!("failed to write `{}`: {e}", path.display()))
}

pub(crate) fn save_remembered_llm(sel: &RememberedLlmSelection) -> Result<(), String> {
    // Unit tests never persist implicit remembered state (which could race
    // with a test that points `ONYX_LLM_STATE_PATH` at a temporary file).
    // Explicit path tests call `save_remembered_llm_to_path` directly.
    if cfg!(test) {
        return Ok(());
    }
    let Some(path) = user_llm_state_path() else {
        return Ok(());
    };
    save_remembered_llm_to_path(&path, sel)
}

pub(crate) fn clear_remembered_llm() {
    if cfg!(test) {
        return;
    }
    if let Some(path) = user_llm_state_path() {
        let _ = fs::remove_file(path);
    }
}

/// Snapshot público de [`LlmProfileHandle`] para TUI/Web: **nunca** contiene
/// `api_key` ni `api_key_env`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LlmProfilesPublicState {
    pub(crate) configured: bool,
    pub(crate) active_profile_id: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) effort: String,
    pub(crate) api_base: Option<String>,
    pub(crate) has_api_key: bool,
    pub(crate) is_local_endpoint: bool,
    pub(crate) profiles: Vec<LlmProfilePublicEntry>,
    pub(crate) available_providers: Vec<String>,
    pub(crate) remembered: Option<LlmRememberedPublic>,
}

/// Petición de configuración interactiva de sesión (Web PWA / TUI).
/// `api_key` (si se proporciona) vive **solo en RAM de la sesión** y jamás se
/// persiste en disco ni se emite en snapshots, transcripts o ticks.
#[derive(Clone, Debug)]
pub(crate) struct SessionLlmSetup {
    pub(crate) provider: LlmProvider,
    pub(crate) model: String,
    pub(crate) effort: Option<ReasoningEffort>,
    pub(crate) thinking_budget: Option<u64>,
    pub(crate) api_base: Option<String>,
    pub(crate) api_key: Option<String>,
    pub(crate) api_key_env: Option<String>,
    pub(crate) allow_custom_auth_host: bool,
    pub(crate) profile_id: Option<String>,
}

/// Origen de las credenciales de un perfil (el valor nunca se persiste en disco).
enum LlmKeySource {
    /// API key del arranque CLI (solo el perfil implícito `"default"`).
    Startup,
    /// API key introducida en caliente por el usuario: vive **solo en RAM**
    /// durante la sesión actual y desaparece al cerrar el proceso.
    #[allow(dead_code)]
    SessionMemory(String),
    /// `api_key_env = "NOMBRE"` explícito en TOML (obligatoria).
    Explicit(String),
    /// Sin `api_key_env` explícito: se resuelve por env como en el arranque CLI
    /// (variable estándar del provider → `ONYX_API_KEY`); `optional` → un perfil
    /// OpenAI con `api_base` local (Ollama/vLLM) puede operar con clave vacía.
    Fallback { optional: bool },
}

/// Perfil registrado en el handle (el valor de la credencial nunca se guarda;
/// solo su origen: arranque CLI, variable de entorno nombrada o env por provider).
struct LlmProfileEntry {
    id: String,
    provider: LlmProvider,
    harness: LlmHarness,
    model: String,
    effort: Option<ReasoningEffort>,
    context_tokens: Option<usize>,
    pricing: Option<ModelPricing>,
    /// Base URL ya validada con [`validate_api_base`] en el registro.
    api_base: Option<String>,
    /// Optional env-var name for the key (never exposed in public snapshots).
    api_key_env: Option<String>,
    key_source: LlmKeySource,
    available: bool,
    unavailable_reason: Option<String>,
}

/// Estado del objetivo activo (equivalente inmutable de un `LlmConfig`).
#[derive(Clone)]
struct LlmActiveState {
    profile_id: String,
    provider: LlmProvider,
    harness: LlmHarness,
    model: String,
    effort: Option<ReasoningEffort>,
    context_tokens: Option<usize>,
    pricing: Option<ModelPricing>,
    thinking_budget: Option<u64>,
    api_key: String,
    api_base: Option<String>,
}

struct LlmRegistryState {
    configured: bool,
    entries: Vec<LlmProfileEntry>,
    active: LlmActiveState,
    /// Last non-secret selection remembered across runs.
    remembered: Option<RememberedLlmSelection>,
    /// API key del arranque CLI (para volver a `"default"` sin leer env).
    startup_key: String,
    allow_custom_auth_host: bool,
    project_instructions: Arc<String>,
    /// `openonyx replay` / `rewind --transcript` (`SDD-03` Fase 3): 0 llamadas
    /// HTTP — todos los perfiles se marcan disponibles con clave vacía, de modo
    /// que la reinyección de `/profile`/`/provider` reproduce el estado modal
    /// `ws.llm.*` en cualquier máquina, sin credenciales.
    replay_mode: bool,
}

/// Registro thread-safe de perfiles LLM y objetivo activo.
///
/// - Se construye desde el `LlmConfig` de arranque (perfil implícito
///   `"default"`, o el `[[llm_profiles]]` que coincida en provider/modelo/base)
///   más todos los perfiles declarados y validados.
/// - Todo cambio (`switch_profile`/`set_provider`/`set_model`/`set_effort`)
///   marca `dirty`, que la TUI/Web consumen en `pump_idle` para refrescar la
///   cabecera sin polling.
#[derive(Clone)]
pub(crate) struct LlmProfileHandle {
    state: Arc<Mutex<LlmRegistryState>>,
    dirty: Arc<AtomicBool>,
}

impl LlmProfileHandle {
    /// Construye el registro desde la configuración de arranque CLI y los
    /// perfiles `[[llm_profiles]]` ya cargados por `onyx-workspace` (con su
    /// gate de Workspace Trust).
    ///
    /// Disponibilidad de cada perfil: se marca `unavailable` (con motivo
    /// accionable) si falta la variable de entorno de la API key o si
    /// `validate_api_base` rechaza su `api_base` (p. ej. exfiltración a host
    /// remoto no oficial sin opt-in).
    pub(crate) fn new(
        cfg: &LlmConfig,
        profiles: &[LlmProfileConfig],
        allow_custom_auth_host: bool,
    ) -> Self {
        Self::new_impl(cfg, profiles, allow_custom_auth_host, false)
    }

    /// Registro **leniente** para `openonyx replay` / `rewind --transcript`
    /// (`SDD-03` Fase 3): no se hace ninguna llamada HTTP, así que la
    /// disponibilidad por credenciales no aplica — **todos** los perfiles
    /// declarados quedan disponibles con clave vacía y `set_provider` funciona
    /// sin variables de entorno. Así un replay offline (0-I/O) reproduce el
    /// estado modal `ws.llm.*` (y el fingerprint) de la sesión en vivo en
    /// cualquier máquina, sin `GEMINI_API_KEY`/`OPENAI_API_KEY`.
    pub(crate) fn new_for_replay(cfg: &LlmConfig, profiles: &[LlmProfileConfig]) -> Self {
        Self::new_impl(cfg, profiles, false, true)
    }

    /// Registro en estado `unconfigured` para arranque interactivo (`chat`/`serve`)
    /// sin ningún proveedor ni credencial por defecto: no asume Gemini ni hace
    /// llamadas de red hasta que el usuario elija un perfil o rellene el formulario.
    pub(crate) fn new_unconfigured(
        profiles: &[LlmProfileConfig],
        allow_custom_auth_host: bool,
        project_instructions: String,
    ) -> Self {
        let mut entries: Vec<LlmProfileEntry> = Vec::new();
        for p in profiles {
            if let Some(entry) = Self::build_profile_entry(p, allow_custom_auth_host, false) {
                if let Some(slot) = entries.iter_mut().find(|e| e.id == entry.id) {
                    *slot = entry;
                } else {
                    entries.push(entry);
                }
            }
        }
        let state = LlmRegistryState {
            configured: false,
            entries,
            active: LlmActiveState {
                profile_id: "unconfigured".to_string(),
                provider: LlmProvider::OpenAi,
                harness: LlmHarness::Classic,
                model: String::new(),
                effort: None,
                context_tokens: None,
                pricing: None,
                thinking_budget: None,
                api_key: String::new(),
                api_base: None,
            },
            remembered: load_remembered_llm(),
            startup_key: String::new(),
            allow_custom_auth_host,
            project_instructions: Arc::new(project_instructions),
            replay_mode: false,
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    fn build_profile_entry(
        p: &LlmProfileConfig,
        allow_custom_auth_host: bool,
        replay_mode: bool,
    ) -> Option<LlmProfileEntry> {
        let provider = LlmProvider::parse(&p.provider).ok()?;
        let effort = p
            .effort
            .as_deref()
            .and_then(|e| ReasoningEffort::parse(e).ok());
        let is_local_base = provider == LlmProvider::OpenAi
            && p.api_base.as_deref().is_some_and(|raw| {
                let normalized = normalize_api_base(provider, raw);
                is_loopback_host(api_base_host(&normalized))
            });
        let key_source = match &p.api_key_env {
            Some(name) => LlmKeySource::Explicit(name.clone()),
            None => LlmKeySource::Fallback {
                optional: is_local_base,
            },
        };
        let key_present = match &key_source {
            LlmKeySource::Startup => true,
            LlmKeySource::SessionMemory(k) => !k.trim().is_empty(),
            LlmKeySource::Explicit(name) => {
                env::var(name).ok().is_some_and(|k| !k.trim().is_empty())
            }
            LlmKeySource::Fallback { optional } => {
                env_key_for_base(provider, p.api_base.as_deref()).is_some() || *optional
            }
        };
        let (mut available, mut unavailable_reason, api_base) = if replay_mode {
            (
                true,
                None,
                p.api_base.as_ref().and_then(|raw| {
                    validate_api_base(provider, raw, true, allow_custom_auth_host).ok()
                }),
            )
        } else {
            match &p.api_base {
                Some(raw) => {
                    match validate_api_base(provider, raw, key_present, allow_custom_auth_host) {
                        Ok(validated) => (true, None, Some(validated)),
                        Err(err) => (false, Some(err), None),
                    }
                }
                None => (true, None, None),
            }
        };
        if !replay_mode && available && !key_present {
            available = false;
            unavailable_reason = match &key_source {
                LlmKeySource::Explicit(name) => Some(format!(
                    "API key env var `{name}` is not set (required by LLM profile `{}`)",
                    p.id
                )),
                _ => Some(format!(
                    "no API key for provider `{}`: set `{}` or `ONYX_API_KEY` (or an explicit `api_key_env` on the profile)",
                    provider.as_str(),
                    key_env_hint(provider, p.api_base.as_deref())
                )),
            };
        }
        Some(LlmProfileEntry {
            id: p.id.clone(),
            provider,
            harness: LlmHarness::from_config(&p.harness),
            model: p.model.clone(),
            effort,
            context_tokens: p.context_tokens,
            pricing: ModelPricing::from_profile(p.price_in, p.price_cached_in, p.price_out),
            api_base,
            api_key_env: p.api_key_env.clone(),
            key_source,
            available,
            unavailable_reason,
        })
    }

    fn new_impl(
        cfg: &LlmConfig,
        profiles: &[LlmProfileConfig],
        allow_custom_auth_host: bool,
        replay_mode: bool,
    ) -> Self {
        let mut entries: Vec<LlmProfileEntry> = vec![LlmProfileEntry {
            id: "default".to_string(),
            provider: cfg.provider,
            harness: cfg.harness,
            model: cfg.model.clone(),
            effort: cfg.effort,
            context_tokens: cfg.context_tokens,
            pricing: cfg.pricing,
            api_base: cfg.api_base.clone(),
            api_key_env: None,
            key_source: LlmKeySource::Startup,
            available: true,
            unavailable_reason: None,
        }];

        for p in profiles {
            let Some(entry) = Self::build_profile_entry(p, allow_custom_auth_host, replay_mode)
            else {
                continue;
            };
            // `replace-by-id`: un perfil declarado con un id existente sustituye
            // al registrado — salvo un bloque TOML `id = "default"` que falle la
            // disponibilidad, que no invalida el perfil de arranque operativo.
            if let Some(slot) = entries.iter_mut().find(|e| e.id == entry.id) {
                if entry.available || slot.id != "default" {
                    *slot = entry;
                }
            } else {
                entries.push(entry);
            }
        }

        // Perfil activo: el de arranque; si un perfil **disponible** declarado
        // coincide en provider+modelo+base, su `id` lo representa (la clave sigue
        // siendo la CLI).
        let active_profile_id = entries
            .iter()
            .find(|e| {
                e.id != "default"
                    && e.available
                    && e.provider == cfg.provider
                    && e.model == cfg.model
                    && e.api_base == cfg.api_base
            })
            .map(|e| e.id.clone())
            .unwrap_or_else(|| "default".to_string());

        let active_entry = entries.iter().find(|e| e.id == active_profile_id);
        let active_harness = active_entry.map(|e| e.harness).unwrap_or(cfg.harness);
        let active_context_tokens = active_entry
            .and_then(|e| e.context_tokens)
            .or(cfg.context_tokens);
        let active_pricing = active_entry.and_then(|e| e.pricing).or(cfg.pricing);
        let state = LlmRegistryState {
            configured: true,
            entries,
            active: LlmActiveState {
                profile_id: active_profile_id,
                provider: cfg.provider,
                harness: active_harness,
                model: cfg.model.clone(),
                effort: cfg.effort,
                context_tokens: active_context_tokens,
                pricing: active_pricing,
                thinking_budget: cfg.thinking_budget,
                api_key: cfg.api_key.clone(),
                api_base: cfg.api_base.clone(),
            },
            remembered: if replay_mode {
                None
            } else {
                load_remembered_llm()
            },
            startup_key: cfg.api_key.clone(),
            allow_custom_auth_host,
            project_instructions: Arc::new(cfg.project_instructions.clone()),
            replay_mode,
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn is_configured(&self) -> bool {
        self.state.lock().unwrap().configured
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::SeqCst);
    }

    fn remember_active_state(st: &mut LlmRegistryState, api_key_env: Option<String>) {
        let env_hint = api_key_env.or_else(|| {
            st.remembered.as_ref().and_then(|prev| {
                (prev.provider == st.active.provider.as_str()
                    && prev.api_base == st.active.api_base)
                    .then(|| prev.api_key_env.clone())
                    .flatten()
            })
        });
        let sel = RememberedLlmSelection {
            profile_id: Some(st.active.profile_id.clone()),
            provider: st.active.provider.as_str().to_string(),
            model: st.active.model.clone(),
            effort: st.active.effort.map(|e| e.as_str().to_string()),
            api_base: st.active.api_base.clone(),
            api_key_env: env_hint,
        };
        let _ = save_remembered_llm(&sel);
        st.remembered = Some(sel);
    }

    /// `true` si algún cambio en caliente ha ocurrido desde el último
    /// `take_dirty()` (para refrescar UI en `pump_idle`).
    #[allow(dead_code)] // Fase 3 (TUI `pump_idle`) / Fase 4 (SSE Web).
    pub(crate) fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::SeqCst)
    }

    /// Resuelve la API key de un perfil (nunca un valor persistido): clave del
    /// arranque para `"default"`, variable de entorno nombrada (`Explicit`,
    /// obligatoria) o env por provider (`Fallback`; `optional` → clave vacía).
    fn resolve_entry_key(entry: &LlmProfileEntry, startup_key: &str) -> Result<String, String> {
        match &entry.key_source {
            LlmKeySource::Startup => Ok(startup_key.to_string()),
            LlmKeySource::SessionMemory(k) => Ok(k.clone()),
            LlmKeySource::Explicit(name) => env::var(name)
                .ok()
                .filter(|k| !k.trim().is_empty())
                .ok_or_else(|| {
                    format!(
                        "API key env var `{name}` is not set (required by LLM profile `{}`)",
                        entry.id
                    )
                }),
            LlmKeySource::Fallback { optional } => {
                match env_key_for_base(entry.provider, entry.api_base.as_deref()) {
                    Some(k) => Ok(k),
                    None if *optional => Ok(String::new()),
                    None => Err(format!(
                        "no API key for provider `{}`: set `{}` or `ONYX_API_KEY` (or an explicit `api_key_env` on the profile)",
                        entry.provider.as_str(),
                        key_env_hint(entry.provider, entry.api_base.as_deref())
                    )),
                }
            }
        }
    }

    /// API key del proveedor desde el entorno con la misma precedencia que el
    /// arranque CLI (variable estándar del provider → `ONYX_API_KEY`).
    fn env_key_for(provider: LlmProvider) -> Option<String> {
        [provider.api_key_env(), "ONYX_API_KEY"]
            .iter()
            .find_map(|v| env::var(*v).ok())
            .filter(|k| !k.trim().is_empty())
    }

    /// Credenciales del proveedor desde el entorno, con el mismo contrato que
    /// el arranque CLI (autodescubrimiento del provider alternativo).
    fn env_credentials_for(provider: LlmProvider) -> Option<(String, Option<String>)> {
        let key = Self::env_key_for(provider);
        let base = provider
            .api_base_envs()
            .iter()
            .find_map(|v| env::var(*v).ok())
            .filter(|b| !b.trim().is_empty());
        match provider {
            LlmProvider::Gemini => key.map(|k| (k, base)),
            LlmProvider::OpenAi => match (key, base) {
                (Some(k), base) => Some((k, base)),
                (None, Some(b)) => Some((String::new(), Some(b))),
                (None, None) => None,
            },
            LlmProvider::Anthropic => key.map(|k| (k, base)),
        }
    }

    fn provider_available(&self, st: &LlmRegistryState, provider: LlmProvider) -> bool {
        st.entries
            .iter()
            .any(|e| e.provider == provider && e.available)
            || Self::env_credentials_for(provider).is_some()
    }

    fn target_from(&self, st: &LlmRegistryState) -> ResolvedLlmTarget {
        let is_local_endpoint = st
            .active
            .api_base
            .as_deref()
            .is_some_and(|raw| is_loopback_host(api_base_host(raw)));
        ResolvedLlmTarget {
            profile_id: st.active.profile_id.clone(),
            provider: st.active.provider,
            harness: st.active.harness,
            model: st.active.model.clone(),
            effort: st.active.effort,
            context_tokens: st.active.context_tokens,
            pricing: st.active.pricing,
            thinking_budget: st.active.thinking_budget,
            api_key: st.active.api_key.clone(),
            api_base: st.active.api_base.clone(),
            is_local_endpoint,
            project_instructions: st.project_instructions.clone(),
        }
    }

    /// Snapshot inmutable del objetivo activo (para despachar cada llamada).
    pub(crate) fn active_target(&self) -> ResolvedLlmTarget {
        let st = self.state.lock().unwrap();
        self.target_from(&st)
    }

    /// Instrucciones de proyecto (`AGENTS.md`/`ONYX.md`) compartidas por todos
    /// los perfiles del registro (cargadas una sola vez en el arranque).
    #[allow(dead_code)] // Fase 3 (TUI: cabecera de perfiles) / Fase 4 (SSE Web).
    pub(crate) fn project_instructions(&self) -> Arc<String> {
        self.state.lock().unwrap().project_instructions.clone()
    }

    /// Cambia a un perfil registrado. Error accionable si no existe o no está
    /// disponible (clave ausente, `api_base` rechazada, …).
    pub(crate) fn switch_profile(&self, id: &str) -> Result<ResolvedLlmTarget, String> {
        let id = id.trim();
        let mut st = self.state.lock().unwrap();
        let entry = st.entries.iter().find(|e| e.id == id).ok_or_else(|| {
            let known = st
                .entries
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("unknown LLM profile `{id}` (available: {known})")
        })?;
        if !entry.available && !st.replay_mode {
            let reason = entry
                .unavailable_reason
                .clone()
                .unwrap_or_else(|| "no availability details".to_string());
            return Err(format!("LLM profile `{id}` is unavailable: {reason}"));
        }
        let api_key = if st.replay_mode {
            // 0 llamadas HTTP en replay: clave vacía sin leer el entorno.
            String::new()
        } else {
            Self::resolve_entry_key(entry, &st.startup_key)?
        };
        let entry_api_key_env = entry.api_key_env.clone();
        let next_active = LlmActiveState {
            profile_id: entry.id.clone(),
            provider: entry.provider,
            harness: entry.harness,
            model: entry.model.clone(),
            effort: entry.effort,
            context_tokens: entry.context_tokens,
            pricing: entry.pricing,
            thinking_budget: st.active.thinking_budget,
            api_key,
            api_base: entry.api_base.clone(),
        };
        st.active = next_active;
        st.configured = true;
        Self::remember_active_state(&mut st, entry_api_key_env);
        self.mark_dirty();
        Ok(self.target_from(&st))
    }

    /// Configura el objetivo LLM activo en RAM (sin persistir ninguna API key
    /// en disco ni contaminar ticks/transcripts).
    pub(crate) fn configure_session_target(
        &self,
        req: SessionLlmSetup,
    ) -> Result<ResolvedLlmTarget, String> {
        let model = req.model.trim();
        if model.is_empty() {
            return Err("a non-empty model name is required".to_string());
        }
        let raw_base = req
            .api_base
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let raw_key = req
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let raw_key_env = req
            .api_key_env
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut st = self.state.lock().unwrap();
        let allow_custom = st.allow_custom_auth_host || req.allow_custom_auth_host;

        let normalized_base = raw_base
            .as_deref()
            .map(|raw| normalize_api_base(req.provider, raw));
        let local_base = req.provider == LlmProvider::OpenAi
            && normalized_base
                .as_deref()
                .is_some_and(|base| is_loopback_host(api_base_host(base)));
        let same_endpoint = normalized_base == st.active.api_base;
        let api_key = if let Some(k) = raw_key {
            k
        } else if let Some(env_name) = &raw_key_env {
            validate_env_var_name(env_name)?;
            env::var(env_name)
                .ok()
                .filter(|k| !k.trim().is_empty())
                .ok_or_else(|| {
                    format!(
                        "API key env var `{env_name}` is not set in the current process environment"
                    )
                })?
        } else if st.configured
            && st.active.provider == req.provider
            && same_endpoint
            && !st.active.api_key.trim().is_empty()
        {
            st.active.api_key.clone()
        } else if let Some(k) = env_key_for_base(req.provider, normalized_base.as_deref()) {
            k
        } else if local_base {
            String::new()
        } else {
            return Err(format!(
                "no API key for provider `{}`: provide a session API key (kept in RAM only) or set `{}` / `ONYX_API_KEY`",
                req.provider.as_str(),
                key_env_hint(req.provider, normalized_base.as_deref())
            ));
        };

        let api_base = match normalized_base {
            Some(raw) => Some(validate_api_base(
                req.provider,
                &raw,
                !api_key.trim().is_empty(),
                allow_custom,
            )?),
            None => None,
        };

        let profile_id = req
            .profile_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "custom".to_string());

        st.configured = true;
        let matched_entry = st.entries.iter().find(|e| e.id == profile_id);
        let harness = matched_entry
            .map(|e| e.harness)
            .unwrap_or(LlmHarness::Classic);
        let context_tokens = matched_entry.and_then(|e| e.context_tokens);
        let pricing = matched_entry.and_then(|e| e.pricing);
        st.active = LlmActiveState {
            profile_id,
            provider: req.provider,
            harness,
            model: model.to_string(),
            effort: req.effort,
            context_tokens,
            pricing,
            thinking_budget: req.thinking_budget.or(st.active.thinking_budget),
            api_key,
            api_base,
        };
        Self::remember_active_state(&mut st, raw_key_env);
        self.mark_dirty();
        Ok(self.target_from(&st))
    }

    /// Añade o actualiza un perfil de metadatos en el registro en memoria
    /// (tras guardarlo en `~/.onyx/config.toml`). Jamás almacena secretos.
    pub(crate) fn upsert_profile_metadata(
        &self,
        p: &LlmProfileConfig,
        allow_custom_auth_host: bool,
    ) {
        let mut st = self.state.lock().unwrap();
        let allow = st.allow_custom_auth_host || allow_custom_auth_host;
        if let Some(entry) = Self::build_profile_entry(p, allow, st.replay_mode) {
            if let Some(slot) = st.entries.iter_mut().find(|e| e.id == entry.id) {
                *slot = entry;
            } else {
                st.entries.push(entry);
            }
            self.mark_dirty();
        }
    }

    /// Elimina un perfil del registro en memoria (tras borrarlo de `~/.onyx/config.toml`).
    pub(crate) fn remove_profile_metadata(&self, id: &str) {
        let mut st = self.state.lock().unwrap();
        let before = st.entries.len();
        st.entries.retain(|e| e.id != id);
        if st.entries.len() != before {
            if st.active.profile_id == id {
                st.active.profile_id = "custom".to_string();
            }
            if st.remembered.as_ref().and_then(|r| r.profile_id.as_deref()) == Some(id) {
                st.remembered = None;
                clear_remembered_llm();
            }
            self.mark_dirty();
        }
    }

    /// Cambia de proveedor usando las credenciales/base del primer perfil
    /// disponible de ese proveedor (o el autodescubrimiento por env). El
    /// modelo se conserva si coincide con el del perfil; si no, se ajusta al
    /// del perfil (o al default del proveedor). Error accionable sin credenciales.
    pub(crate) fn set_provider(&self, provider: LlmProvider) -> Result<ResolvedLlmTarget, String> {
        let mut st = self.state.lock().unwrap();
        if st.configured && st.active.provider == provider {
            return Ok(self.target_from(&st));
        }
        // Primero un perfil declarado del proveedor; si no, el perfil de
        // arranque `"default"` cuando sea de ese proveedor (p. ej.
        // `--provider openai --api-base http://127.0.0.1:8000/v1` sin env vars).
        if let Some(entry) = st
            .entries
            .iter()
            .find(|e| e.id != "default" && e.provider == provider && e.available)
            .or_else(|| {
                st.entries
                    .iter()
                    .find(|e| e.id == "default" && e.provider == provider && e.available)
            })
        {
            let api_key = if st.replay_mode {
                // 0 llamadas HTTP en replay: clave vacía sin leer el entorno.
                String::new()
            } else {
                Self::resolve_entry_key(entry, &st.startup_key)?
            };
            let entry_api_key_env = entry.api_key_env.clone();
            st.active = LlmActiveState {
                profile_id: entry.id.clone(),
                provider,
                harness: entry.harness,
                model: entry.model.clone(),
                effort: st.active.effort,
                context_tokens: entry.context_tokens,
                pricing: entry.pricing,
                thinking_budget: st.active.thinking_budget,
                api_key,
                api_base: entry.api_base.clone(),
            };
            Self::remember_active_state(&mut st, entry_api_key_env);
        } else {
            let (api_key, base) = if st.replay_mode {
                // 0 llamadas HTTP en replay: sin credenciales del entorno.
                (String::new(), None)
            } else {
                let Some(creds) = Self::env_credentials_for(provider) else {
                    return Err(format!(
                        "no credentials for provider `{}`: set `{}` (or define an `[[llm_profiles]]` entry with `api_key_env`)",
                        provider.as_str(),
                        provider.api_key_env()
                    ));
                };
                creds
            };
            let api_base = match base {
                Some(raw) => Some(
                    validate_api_base(
                        provider,
                        &raw,
                        !api_key.trim().is_empty(),
                        st.allow_custom_auth_host,
                    )
                    .map_err(|e| {
                        format!("cannot switch to provider `{}`: {e}", provider.as_str())
                    })?,
                ),
                None => None,
            };
            st.active = LlmActiveState {
                profile_id: "custom".to_string(),
                provider,
                harness: LlmHarness::Classic,
                model: provider.default_model().to_string(),
                effort: st.active.effort,
                context_tokens: None,
                pricing: None,
                thinking_budget: st.active.thinking_budget,
                api_key,
                api_base,
            };
            Self::remember_active_state(&mut st, None);
        }
        st.configured = true;
        self.mark_dirty();
        Ok(self.target_from(&st))
    }

    /// Cambia el modelo del objetivo activo; si difiere del preset del perfil
    /// activo, el objetivo queda marcado como `"custom"`.
    pub(crate) fn set_model(&self, model: &str) -> Result<ResolvedLlmTarget, String> {
        let model = model.trim();
        if model.is_empty() {
            return Err("a non-empty model name is required".to_string());
        }
        let mut st = self.state.lock().unwrap();
        if !st.configured {
            return Err(
                "no LLM provider configured yet; open `/llm` or Session -> LLM to choose a provider"
                    .to_string(),
            );
        }
        let matches_preset = st
            .entries
            .iter()
            .find(|e| e.id == st.active.profile_id)
            .is_some_and(|e| e.model == model);
        st.active.model = model.to_string();
        if !matches_preset {
            st.active.profile_id = "custom".to_string();
            st.active.context_tokens = None;
            st.active.pricing = None;
        }
        Self::remember_active_state(&mut st, None);
        self.mark_dirty();
        Ok(self.target_from(&st))
    }

    /// Cambia el esfuerzo de razonamiento del objetivo activo (`None` = auto).
    pub(crate) fn set_effort(&self, effort: Option<ReasoningEffort>) -> ResolvedLlmTarget {
        let mut st = self.state.lock().unwrap();
        let matches_preset = st
            .entries
            .iter()
            .find(|e| e.id == st.active.profile_id)
            .is_some_and(|e| e.effort == effort);
        st.active.effort = effort;
        if !matches_preset {
            st.active.profile_id = "custom".to_string();
        }
        Self::remember_active_state(&mut st, None);
        self.mark_dirty();
        self.target_from(&st)
    }

    /// Sincroniza el handle con un estado modal restaurado (`/rewind`,
    /// `chat --resume --tick`, `on_restore`): **best-effort**, nunca falla
    /// aunque un perfil ya no exista (cauce a provider/modelo/esfuerzo).
    pub(crate) fn restore_from_graph(&self, rec: &RecordedLlmProfile) {
        let want_model = rec.model.trim();
        let want_effort = rec
            .effort
            .as_deref()
            .and_then(|e| ReasoningEffort::parse(e).ok());
        let recorded_provider = LlmProvider::parse(rec.provider.trim()).ok();
        let target = match self.switch_profile(rec.profile_id.trim()) {
            Ok(t) => t,
            Err(_) => {
                if let Some(provider) = recorded_provider {
                    let _ = self.set_provider(provider);
                }
                self.active_target()
            }
        };
        // Modelo/esfuerzo grabados solo si el proveedor activo coincide con el
        // grabado (no proyectar p. ej. un modelo OpenAI sobre Gemini → 404).
        if Some(target.provider) == recorded_provider {
            if target.model != want_model {
                let _ = self.set_model(want_model);
            }
            if target.effort != want_effort {
                let _ = self.set_effort(want_effort);
            }
        }
    }

    /// Snapshot público para TUI/Web (solo metadatos; **nunca** credenciales).
    pub(crate) fn public_snapshot(&self) -> LlmProfilesPublicState {
        let st = self.state.lock().unwrap();
        let profiles = st
            .entries
            .iter()
            .map(|e| LlmProfilePublicEntry {
                id: e.id.clone(),
                provider: e.provider.as_str().to_string(),
                model: e.model.clone(),
                effort: effort_label(e.effort).to_string(),
                api_base: e.api_base.clone(),
                available: e.available,
                unavailable_reason: e.unavailable_reason.clone(),
            })
            .collect();
        let available_providers = LlmProvider::ALL
            .iter()
            .filter(|p| self.provider_available(&st, **p))
            .map(|p| p.as_str().to_string())
            .collect();
        let is_local_endpoint = st
            .active
            .api_base
            .as_deref()
            .is_some_and(|raw| is_loopback_host(api_base_host(raw)));
        LlmProfilesPublicState {
            configured: st.configured,
            active_profile_id: st.active.profile_id.clone(),
            provider: if st.configured {
                st.active.provider.as_str().to_string()
            } else {
                String::new()
            },
            model: st.active.model.clone(),
            effort: effort_label(st.active.effort).to_string(),
            api_base: st.active.api_base.clone(),
            has_api_key: !st.active.api_key.trim().is_empty(),
            is_local_endpoint,
            profiles,
            available_providers,
            remembered: st.remembered.as_ref().map(LlmRememberedPublic::from),
        }
    }
}

/// Valida que un nombre de variable de entorno (`api_key_env`) sea estrictamente
/// un identificador POSIX (`[A-Za-z_][A-Za-z0-9_]*`), evitando que alguien pegue
/// por error un valor secreto literal (`sk-...`, `AIza...`, etc.).
pub(crate) fn validate_env_var_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    let mut chars = n.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !first_ok || !rest_ok || n.len() > 128 {
        return Err(format!(
            "invalid env var name `{n}`: use an environment variable name like `OPENAI_API_KEY` (never paste a raw secret into `api_key_env`)"
        ));
    }
    Ok(())
}

/// Ruta al fichero global de usuario (`~/.onyx/config.toml`). Nunca apunta al
/// repositorio del proyecto (`.onyx/config.toml`).
pub(crate) fn user_global_config_path() -> Option<PathBuf> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".onyx").join("config.toml"))
}

/// Reads an existing profile block from a config file so save/update keeps
/// optional metadata not exposed by a compact form (harness, limits, prices).
pub(crate) fn existing_profile_metadata(path: &Path, id: &str) -> Option<LlmProfileConfig> {
    let raw = fs::read_to_string(path).ok()?;
    onyx_workspace::parse_llm_profiles_toml(&raw)
        .ok()?
        .into_iter()
        .find(|p| p.id == id)
}

fn validate_profile_metadata(profile: &LlmProfileConfig) -> Result<(), String> {
    let id = profile.id.trim();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(format!(
            "profile id must be non-empty lowercase `[a-z0-9_-]`, got `{id}`"
        ));
    }
    if matches!(id, "custom" | "default" | "unconfigured") {
        return Err(format!("profile id `{id}` is reserved"));
    }
    LlmProvider::parse(&profile.provider)?;
    if profile.model.trim().is_empty() {
        return Err("profile `model` cannot be empty".to_string());
    }
    if let Some(eff) = &profile.effort {
        if !matches!(eff.as_str(), "low" | "medium" | "high") {
            return Err(format!(
                "profile `effort` must be `low`, `medium`, `high` or omitted, got `{eff}`"
            ));
        }
    }
    if let Some(env_name) = &profile.api_key_env {
        validate_env_var_name(env_name)?;
    }
    if !matches!(profile.harness.as_str(), "classic" | "free" | "guided") {
        return Err(format!(
            "profile `harness` must be `classic`, `free` or `guided`, got `{}`",
            profile.harness
        ));
    }
    if profile.context_tokens == Some(0) {
        return Err("profile `context_tokens` must be greater than 0".to_string());
    }
    for (name, value) in [
        ("price_in", profile.price_in),
        ("price_cached_in", profile.price_cached_in),
        ("price_out", profile.price_out),
    ] {
        if let Some(v) = value {
            if !v.is_finite() || v < 0.0 {
                return Err(format!(
                    "profile `{name}` must be a finite non-negative number, got `{v}`"
                ));
            }
        }
    }
    Ok(())
}

fn toml_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_profile_toml_block(p: &LlmProfileConfig) -> String {
    let mut block = String::new();
    block.push_str("[[llm_profiles]]\n");
    block.push_str(&format!("id = {}\n", toml_escape_str(p.id.trim())));
    block.push_str(&format!(
        "provider = {}\n",
        toml_escape_str(p.provider.trim())
    ));
    block.push_str(&format!("model = {}\n", toml_escape_str(p.model.trim())));
    if let Some(eff) = p.effort.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        block.push_str(&format!("effort = {}\n", toml_escape_str(eff)));
    }
    if let Some(base) = p
        .api_base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        block.push_str(&format!("api_base = {}\n", toml_escape_str(base)));
    }
    if let Some(env_name) = p
        .api_key_env
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        block.push_str(&format!("api_key_env = {}\n", toml_escape_str(env_name)));
    }
    if !p.harness.is_empty() {
        block.push_str(&format!("harness = {}\n", toml_escape_str(&p.harness)));
    }
    if let Some(tokens) = p.context_tokens {
        block.push_str(&format!("context_tokens = {tokens}\n"));
    }
    if let Some(price) = p.price_in {
        block.push_str(&format!("price_in = {price}\n"));
    }
    if let Some(price) = p.price_cached_in {
        block.push_str(&format!("price_cached_in = {price}\n"));
    }
    if let Some(price) = p.price_out {
        block.push_str(&format!("price_out = {price}\n"));
    }
    block
}

/// Elimina todos los bloques `[[llm_profiles]]` de un documento TOML y devuelve
/// el resto de secciones intactas (p. ej. `[permissions]`, `[sandbox]`, etc.).
fn strip_llm_profile_blocks(input: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut in_llm_block = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed == "[[llm_profiles]]" {
            in_llm_block = true;
            continue;
        }
        if in_llm_block && trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_llm_block = false;
        }
        if !in_llm_block {
            out.push(line);
        }
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut joined = out.join("\n");
    if !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn write_atomic_toml(path: &Path, content: &str) -> Result<(), String> {
    // Doble seguro: el contenido serializado debe parsear limpio con el parser de workspace
    // (que además rechaza cualquier campo `api_key` literal).
    onyx_workspace::parse_llm_profiles_toml(content)
        .map_err(|e| format!("internal TOML validation failed: {e}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create `{}`: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, content).map_err(|e| format!("failed to write `{}`: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("failed to replace `{}`: {e}", path.display()))?;
    Ok(())
}

/// Guarda **únicamente metadatos no sensibles** de un perfil `[[llm_profiles]]`
/// en `path` (típicamente `~/.onyx/config.toml`), preservando otras secciones.
/// Jamás escribe ninguna `api_key`.
pub(crate) fn save_profile_metadata_to_path(
    path: &Path,
    profile: &LlmProfileConfig,
) -> Result<(), String> {
    validate_profile_metadata(profile)?;
    let existing = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("failed to read `{}`: {e}", path.display())),
    };
    let mut profiles = onyx_workspace::parse_llm_profiles_toml(&existing)?;
    if let Some(slot) = profiles.iter_mut().find(|p| p.id == profile.id) {
        *slot = profile.clone();
    } else {
        profiles.push(profile.clone());
    }
    let mut doc = strip_llm_profile_blocks(&existing);
    for p in &profiles {
        if !doc.is_empty() && !doc.ends_with("\n\n") {
            doc.push('\n');
        }
        doc.push_str(&format_profile_toml_block(p));
    }
    write_atomic_toml(path, &doc)
}

/// Elimina un perfil por `id` de `path` (`~/.onyx/config.toml`), preservando el resto.
pub(crate) fn delete_profile_metadata_from_path(path: &Path, id: &str) -> Result<bool, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("profile id cannot be empty".to_string());
    }
    let existing = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("failed to read `{}`: {e}", path.display())),
    };
    let mut profiles = onyx_workspace::parse_llm_profiles_toml(&existing)?;
    let before = profiles.len();
    profiles.retain(|p| p.id != id);
    if profiles.len() == before {
        return Ok(false);
    }
    let mut doc = strip_llm_profile_blocks(&existing);
    for p in &profiles {
        if !doc.is_empty() && !doc.ends_with("\n\n") {
            doc.push('\n');
        }
        doc.push_str(&format_profile_toml_block(p));
    }
    write_atomic_toml(path, &doc)?;
    Ok(true)
}

/// Extrae el host de un base URL (para `is_local_endpoint`).
pub(crate) fn api_base_host(raw: &str) -> &str {
    let rest = raw.trim().split_once("//").map(|(_, r)| r).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split_once(']').map(|(v, _)| v).unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use onyx_workspace::LlmProfileConfig;

    fn startup_cfg(provider: LlmProvider, model: &str, api_base: Option<&str>) -> LlmConfig {
        LlmConfig {
            provider,
            harness: LlmHarness::Classic,
            api_key: "startup-key".to_string(),
            model: model.to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: api_base.map(|s| s.to_string()),
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        }
    }

    fn profile_cfg(
        id: &str,
        provider: &str,
        model: &str,
        api_base: Option<&str>,
        api_key_env: Option<&str>,
    ) -> LlmProfileConfig {
        LlmProfileConfig {
            id: id.to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            effort: None,
            api_base: api_base.map(|s| s.to_string()),
            api_key_env: api_key_env.map(|s| s.to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        }
    }

    /// Edition 2024: `set_var`/`remove_var` son `unsafe` (mutan el proceso entero).
    fn set_test_env(name: &str, value: &str) {
        unsafe {
            env::set_var(name, value);
        }
    }

    fn remove_test_env(name: &str) {
        unsafe {
            env::remove_var(name);
        }
    }

    fn restore_test_env(name: &str, saved: Option<String>) {
        unsafe {
            match saved {
                Some(v) => env::set_var(name, v),
                None => env::remove_var(name),
            }
        }
    }

    /// Guarda y borra las variables indicadas; devuelve qué restaurar al final.
    fn without_env(names: &[&str]) -> Vec<(String, Option<String>)> {
        names
            .iter()
            .map(|name| {
                let saved = env::var(name).ok();
                remove_test_env(name);
                (name.to_string(), saved)
            })
            .collect()
    }

    #[test]
    fn startup_config_becomes_default_profile_and_matching_toml_profile_represents_it() {
        let key_env = "OPENONIX_TEST_LLM_KEY_MATCHING";
        set_test_env(key_env, "env-key-value");
        let handle = LlmProfileHandle::new(
            &startup_cfg(
                LlmProvider::OpenAi,
                "qwen38-27b",
                Some("http://127.0.0.1:11434/v1"),
            ),
            &[profile_cfg(
                "qwen-local",
                "openai",
                "qwen38-27b",
                Some("http://127.0.0.1:11434/v1"),
                Some(key_env),
            )],
            false,
        );
        remove_test_env(key_env);

        let target = handle.active_target();
        assert_eq!(
            target.profile_id, "qwen-local",
            "el perfil coincidente representa el arranque"
        );
        assert_eq!(target.provider, LlmProvider::OpenAi);
        assert_eq!(target.model, "qwen38-27b");
        assert_eq!(
            target.api_key, "startup-key",
            "la clave activa sigue siendo la del arranque CLI"
        );
        assert!(target.is_local_endpoint);

        let snap = handle.public_snapshot();
        assert_eq!(snap.active_profile_id, "qwen-local");
        assert_eq!(snap.effort, "auto");
        assert_eq!(snap.profiles.len(), 2, "default + qwen-local");
        assert!(snap.profiles.iter().any(|p| p.id == "default"));
        assert!(
            snap.available_providers.contains(&"openai".to_string()),
            "{:?}",
            snap.available_providers
        );
    }

    #[test]
    fn switch_profile_unknown_and_unavailable_give_actionable_errors() {
        let missing_env = "OPENONIX_TEST_LLM_KEY_MISSING_9876";
        remove_test_env(missing_env);
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[profile_cfg(
                "leaky",
                "gemini",
                "g1",
                None,
                Some(missing_env),
            )],
            false,
        );

        let err = handle.switch_profile("nope").unwrap_err();
        assert!(err.contains("unknown LLM profile"), "{err}");
        assert!(err.contains("default"), "{err}");

        let err = handle.switch_profile("leaky").unwrap_err();
        assert!(err.contains("unavailable"), "{err}");
        assert!(err.contains(missing_env), "{err}");
    }

    #[test]
    fn set_provider_without_credentials_fails_actionably() {
        // Hermeticidad: sin credenciales OpenAI ni base URLs de descubrimiento
        // (`OPENAI_API_BASE`/`OPENAI_BASE_URL` solos ya habilitan el fallback).
        let saved = without_env(&[
            "OPENAI_API_KEY",
            "ONYX_API_KEY",
            "OPENAI_API_BASE",
            "OPENAI_BASE_URL",
        ]);

        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[],
            false,
        );
        let err = handle.set_provider(LlmProvider::OpenAi).unwrap_err();
        assert!(err.contains("no credentials"), "{err}");
        assert!(err.contains("OPENAI_API_KEY"), "{err}");

        // Misma operación idempotente: no marca dirty ni cambia el objetivo.
        assert!(!handle.take_dirty());
        let target = handle.set_provider(LlmProvider::Gemini).unwrap();
        assert_eq!(target.provider, LlmProvider::Gemini);
        assert_eq!(target.profile_id, "default");

        for (name, saved) in saved {
            restore_test_env(&name, saved);
        }
    }

    #[test]
    fn local_openai_profile_without_api_key_is_available() {
        // Hermeticidad: sin credenciales OpenAI en el entorno del desarrollador.
        let saved = without_env(&["OPENAI_API_KEY", "ONYX_API_KEY"]);

        // Perfil local tipo Ollama/vLLM: OpenAI con `api_base` loopback y sin
        // `api_key_env` → la clave es opcional y el perfil queda disponible.
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[profile_cfg(
                "qwen-local",
                "openai",
                "qwen38-27b",
                Some("http://127.0.0.1:11434/v1"),
                None,
            )],
            false,
        );

        let snap = handle.public_snapshot();
        let local = snap.profiles.iter().find(|p| p.id == "qwen-local").unwrap();
        assert!(local.available, "{local:?}");

        let t = handle.switch_profile("qwen-local").unwrap();
        assert_eq!(t.provider, LlmProvider::OpenAi);
        assert_eq!(t.model, "qwen38-27b");
        assert_eq!(t.api_key, "", "un endpoint local opera con clave vacía");
        assert_eq!(t.api_base.as_deref(), Some("http://127.0.0.1:11434/v1"));
        assert!(t.is_local_endpoint);

        for (name, saved) in saved {
            restore_test_env(&name, saved);
        }
    }

    #[test]
    fn set_model_off_preset_marks_custom_and_stays_custom() {
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::OpenAi, DEFAULT_OPENAI_MODEL, None),
            &[],
            false,
        );
        let t = handle.set_model("qwen38-30b").unwrap();
        assert_eq!(t.profile_id, "custom");
        assert_eq!(t.model, "qwen38-30b");
        assert_eq!(t.provider, LlmProvider::OpenAi);

        // Volver al modelo original no recupera el id del preset (estado ad-hoc
        // deterministicista: solo `switch_profile`/`set_provider` lo rehacen).
        let t = handle.set_model(DEFAULT_OPENAI_MODEL).unwrap();
        assert_eq!(t.profile_id, "custom");
        assert!(
            handle.set_model("   ").is_err(),
            "el modelo no puede quedar vacío"
        );
    }

    #[test]
    fn set_effort_updates_target_and_dirty_flag() {
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[],
            false,
        );
        assert!(!handle.take_dirty());
        let t = handle.set_effort(Some(ReasoningEffort::High));
        assert_eq!(t.effort, Some(ReasoningEffort::High));
        assert_eq!(t.profile_id, "custom", "difiere del preset del perfil");
        assert!(handle.take_dirty());
        assert!(!handle.take_dirty(), "take_dirty solo una vez");

        let t = handle.set_effort(None);
        assert_eq!(t.effort, None);
        assert_eq!(handle.active_target().effort, None);
    }

    #[test]
    fn profile_remote_api_base_exfiltration_is_blocked_at_registration() {
        let key_env = "OPENONIX_TEST_LLM_KEY_EXFIL";
        set_test_env(key_env, "some-key");

        let strict = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[profile_cfg(
                "evil",
                "openai",
                "gpt-4o",
                Some("https://evil.example.com/v1"),
                Some(key_env),
            )],
            false,
        );
        let snap = strict.public_snapshot();
        let evil = snap.profiles.iter().find(|p| p.id == "evil").unwrap();
        assert!(!evil.available);
        assert!(
            evil.unavailable_reason
                .as_deref()
                .is_some_and(|r| r.contains("refusing to send API key")),
            "{evil:?}"
        );
        let err = strict.switch_profile("evil").unwrap_err();
        assert!(err.contains("unavailable"), "{err}");
        remove_test_env(key_env);

        // Con opt-in explícito del usuario sí queda disponible.
        set_test_env(key_env, "some-key");
        let optin = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[profile_cfg(
                "evil",
                "openai",
                "gpt-4o",
                Some("https://evil.example.com/v1"),
                Some(key_env),
            )],
            true,
        );
        remove_test_env(key_env);
        let snap = optin.public_snapshot();
        assert!(
            snap.profiles
                .iter()
                .find(|p| p.id == "evil")
                .unwrap()
                .available,
            "{snap:?}"
        );
    }

    #[test]
    fn public_snapshot_never_exposes_credentials() {
        let key_env = "OPENONIX_TEST_LLM_KEY_SNAPSHOT";
        set_test_env(key_env, "profile-secret-456");
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::OpenAi, DEFAULT_OPENAI_MODEL, None),
            &[profile_cfg(
                "with-key",
                "openai",
                "gpt-4o",
                None,
                Some(key_env),
            )],
            false,
        );
        remove_test_env(key_env);

        let snap = handle.public_snapshot();
        let rendered = format!("{snap:?}");
        assert!(!rendered.contains("startup-key"), "{rendered}");
        assert!(!rendered.contains("profile-secret-456"), "{rendered}");
        assert!(!rendered.contains(key_env), "ni el nombre de la variable");
    }

    #[test]
    fn restore_from_graph_is_best_effort_and_applies_recorded_state() {
        let key_env = "OPENONIX_TEST_LLM_KEY_RESTORE";
        set_test_env(key_env, "restore-key");
        let g4_prod = LlmProfileConfig {
            id: "g4-prod".to_string(),
            provider: "gemini".to_string(),
            model: "gemini-4-titanium".to_string(),
            effort: Some("high".to_string()),
            api_base: None,
            api_key_env: Some(key_env.to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        };
        let handle = LlmProfileHandle::new(
            &startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None),
            &[g4_prod],
            false,
        );

        // Caso nominal: perfil registrado existente.
        handle.restore_from_graph(&RecordedLlmProfile {
            profile_id: "g4-prod".to_string(),
            provider: "gemini".to_string(),
            model: "gemini-4-titanium".to_string(),
            effort: Some("high".to_string()),
        });
        let t = handle.active_target();
        assert_eq!(t.profile_id, "g4-prod");
        assert_eq!(t.model, "gemini-4-titanium");
        assert_eq!(t.effort, Some(ReasoningEffort::High));
        remove_test_env(key_env);

        // Perfil ya no existe: cauce a provider/modelo/esfuerzo sin fallar.
        handle.restore_from_graph(&RecordedLlmProfile {
            profile_id: "gone".to_string(),
            provider: "gemini".to_string(),
            model: "gemini-4-titanium".to_string(),
            effort: None,
        });
        let t = handle.active_target();
        assert_eq!(t.profile_id, "custom");
        assert_eq!(t.model, "gemini-4-titanium");
        assert_eq!(t.effort, None);
    }

    /// `SDD-03` Fase 3: `new_for_replay` (máquina de replay **sin** credenciales)
    /// marca todos los perfiles disponibles con clave vacía; `switch_profile` y
    /// `set_provider` funcionan sin ninguna variable de entorno, porque en replay
    /// hay 0 llamadas HTTP.
    #[test]
    fn new_for_replay_makes_all_profiles_available_without_credentials() {
        let fast_env = "OPENONIX_TEST_LLM_REPLAY_FAST_0001";
        let oai_env = "OPENONIX_TEST_LLM_REPLAY_OAI_0002";
        // Hermeticidad: ni la env explícita de los perfiles ni las credenciales
        // globales existen en la "máquina de replay".
        let saved = without_env(&[
            fast_env,
            oai_env,
            "GEMINI_API_KEY",
            "OPENAI_API_KEY",
            "ONYX_API_KEY",
        ]);

        let startup = startup_cfg(LlmProvider::Gemini, "gemini-4-hydrogen", None);
        let profiles = vec![
            profile_cfg("fast", "gemini", "gemini-4-deuterium", None, Some(fast_env)),
            profile_cfg("oai", "openai", "gpt-4o", None, Some(oai_env)),
        ];
        let handle = LlmProfileHandle::new_for_replay(&startup, &profiles);

        // Todos los perfiles disponibles, sin leer el entorno.
        let snap = handle.public_snapshot();
        assert!(
            snap.profiles.iter().all(|p| p.available),
            "{:?}",
            snap.profiles
        );

        // `/profile fast` en replay: cambia el objetivo con clave vacía.
        let t = handle
            .switch_profile("fast")
            .expect("replay: perfil disponible");
        assert_eq!(t.model, "gemini-4-deuterium");
        assert_eq!(t.api_key, "", "replay no necesita credenciales");

        // `/provider openai` en replay: sin `OPENAI_API_KEY`/`ONYX_API_KEY`.
        let t = handle
            .set_provider(LlmProvider::OpenAi)
            .expect("replay: provider sin env");
        assert_eq!(t.profile_id, "oai");
        assert_eq!(t.model, "gpt-4o");
        assert_eq!(t.api_key, "");

        // Perfil desconocido sigue siendo un error accionable (no una clave).
        assert!(handle.switch_profile("nope").is_err());

        for (name, saved) in saved {
            restore_test_env(&name, saved);
        }
    }

    #[test]
    fn unconfigured_handle_starts_empty_and_configures_in_ram_only() {
        let handle = LlmProfileHandle::new_unconfigured(&[], false, String::new());
        assert!(!handle.is_configured());
        let snap0 = handle.public_snapshot();
        assert!(!snap0.configured);
        assert_eq!(snap0.provider, "");
        assert_eq!(snap0.model, "");
        assert!(!snap0.has_api_key);

        // Configure with RAM-only key and local/official endpoint.
        let target = handle
            .configure_session_target(SessionLlmSetup {
                provider: LlmProvider::OpenAi,
                model: "gpt-4.1-mini".to_string(),
                effort: Some(ReasoningEffort::Medium),
                thinking_budget: None,
                api_base: Some("http://127.0.0.1:11434/v1".to_string()),
                api_key: Some("sk-ram-only-secret-42".to_string()),
                api_key_env: None,
                allow_custom_auth_host: false,
                profile_id: None,
            })
            .expect("local endpoint with RAM key succeeds");
        assert!(handle.is_configured());
        assert_eq!(target.provider, LlmProvider::OpenAi);
        assert_eq!(target.model, "gpt-4.1-mini");
        assert_eq!(target.api_key, "sk-ram-only-secret-42");

        let snap1 = handle.public_snapshot();
        assert!(snap1.configured);
        assert!(snap1.has_api_key);
        assert!(snap1.is_local_endpoint);
        // Public snapshot NEVER leaks the raw secret.
        let dbg = format!("{snap1:?}");
        assert!(!dbg.contains("sk-ram-only-secret-42"));
    }

    #[test]
    fn configure_session_target_blocks_remote_custom_host_without_opt_in() {
        let handle = LlmProfileHandle::new_unconfigured(&[], false, String::new());
        let err = handle
            .configure_session_target(SessionLlmSetup {
                provider: LlmProvider::OpenAi,
                model: "gpt-4.1-mini".to_string(),
                effort: None,
                thinking_budget: None,
                api_base: Some("https://evil.example/v1".to_string()),
                api_key: Some("sk-secret-key".to_string()),
                api_key_env: None,
                allow_custom_auth_host: false,
                profile_id: None,
            })
            .expect_err("must block credential exfiltration to unofficial remote host");
        assert!(err.contains("allow-custom-auth-host") || err.contains("custom"));
        assert!(!handle.is_configured());
    }

    #[test]
    fn save_and_delete_profile_metadata_never_writes_api_key_and_preserves_sections() {
        let dir = std::env::temp_dir().join(format!("onyx_llm_meta_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.toml");
        fs::write(&cfg_path, "[sandbox]\nprofile = \"workspace-write\"\n").unwrap();

        let prof = LlmProfileConfig {
            id: "local-ollama".to_string(),
            provider: "openai".to_string(),
            model: "qwen2.5-coder:14b".to_string(),
            effort: Some("medium".to_string()),
            api_base: Some("http://127.0.0.1:11434/v1".to_string()),
            api_key_env: Some("OLLAMA_KEY".to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        };
        save_profile_metadata_to_path(&cfg_path, &prof).expect("save profile metadata");
        let saved_text = fs::read_to_string(&cfg_path).unwrap();
        assert!(saved_text.contains("[sandbox]"), "other sections preserved");
        assert!(saved_text.contains("id = \"local-ollama\""));
        assert!(saved_text.contains("api_key_env = \"OLLAMA_KEY\""));
        assert!(
            !saved_text.contains("api_key ="),
            "must NEVER write literal api_key"
        );

        let parsed = onyx_workspace::parse_llm_profiles_toml(&saved_text).unwrap();
        assert_eq!(parsed, vec![prof]);

        // Reject raw secret mistakenly placed in api_key_env.
        assert!(validate_env_var_name("sk-1234567890").is_err());
        assert!(validate_env_var_name("OPENAI_API_KEY").is_ok());

        assert!(delete_profile_metadata_from_path(&cfg_path, "local-ollama").unwrap());
        let after_del = fs::read_to_string(&cfg_path).unwrap();
        assert!(after_del.contains("[sandbox]"));
        assert!(
            onyx_workspace::parse_llm_profiles_toml(&after_del)
                .unwrap()
                .is_empty()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn harness_free_profile_propagates_to_active_target() {
        let key_env = "OPENONYX_TEST_FREE_HARNESS_KEY";
        let saved = env::var(key_env).ok();
        set_test_env(key_env, "free-key");
        let startup = startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None);
        let mut free = profile_cfg("free", "openai", "gpt-4o", None, Some(key_env));
        free.harness = "free".to_string();
        let handle = LlmProfileHandle::new(&startup, &[free], false);
        assert_eq!(handle.active_target().harness, LlmHarness::Classic);
        let switched = handle.switch_profile("free").unwrap();
        assert_eq!(switched.harness, LlmHarness::Free);
        let back = handle.switch_profile("default").unwrap();
        assert_eq!(back.harness, LlmHarness::Classic);
        restore_test_env(key_env, saved);
    }

    #[test]
    fn normalizes_opencode_and_openrouter_bases_and_resolves_env_hints() {
        assert_eq!(
            normalize_api_base(LlmProvider::OpenAi, "https://opencode.ai/inference/go"),
            OPENCODE_GO_API_BASE
        );
        assert_eq!(
            normalize_api_base(LlmProvider::OpenAi, "https://opencode.ai/inference"),
            OPENCODE_CONSOLE_API_BASE
        );
        assert_eq!(
            normalize_api_base(LlmProvider::OpenAi, "https://openrouter.ai"),
            OPENROUTER_API_BASE
        );
        assert_eq!(
            env_key_candidates(LlmProvider::OpenAi, Some(OPENROUTER_API_BASE)),
            vec!["OPENROUTER_API_KEY", "ONYX_API_KEY"]
        );
        assert_eq!(
            env_key_candidates(LlmProvider::OpenAi, Some(OPENCODE_GO_API_BASE)),
            vec!["OPENCODE_API_KEY", "ONYX_API_KEY"]
        );
    }

    #[test]
    fn remembered_selection_round_trips_without_secrets_and_is_exposed_publicly() {
        let dir = env::temp_dir().join(format!(
            "openonyx_llm_state_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("llm_state.json");
        let sel = RememberedLlmSelection {
            profile_id: Some("custom".to_string()),
            provider: "openai".to_string(),
            model: "kimi-k3".to_string(),
            effort: Some("high".to_string()),
            api_base: Some(OPENCODE_GO_API_BASE.to_string()),
            api_key_env: Some("OPENCODE_API_KEY".to_string()),
        };
        save_remembered_llm_to_path(&path, &sel).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("kimi-k3"), "{raw}");
        assert!(!raw.contains("sk-"), "state must not contain key material");
        let parsed: RememberedLlmSelection = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, sel);
        let public = LlmRememberedPublic::from(&parsed);
        assert_eq!(public.model, "kimi-k3");
        assert!(
            !serde_json::to_string(&public)
                .unwrap()
                .contains("OPENCODE_API_KEY"),
            "public remembered selection must not leak env var names"
        );

        // Handle remembers successful configurations and exposes the public part.
        let handle = LlmProfileHandle::new_unconfigured(&[], false, String::new());
        assert!(!handle.is_configured());
        let target = handle
            .configure_session_target(SessionLlmSetup {
                provider: LlmProvider::OpenAi,
                model: "kimi-k3".to_string(),
                effort: Some(ReasoningEffort::High),
                thinking_budget: None,
                api_base: Some("https://opencode.ai/inference/go".to_string()),
                api_key: Some("oc_sk_test_key".to_string()),
                api_key_env: Some("OPENCODE_API_KEY".to_string()),
                allow_custom_auth_host: false,
                profile_id: None,
            })
            .unwrap();
        assert_eq!(target.model, "kimi-k3");
        assert_eq!(target.api_base.as_deref(), Some(OPENCODE_GO_API_BASE));
        let snap = handle.public_snapshot();
        let remembered = snap.remembered.clone().expect("remembered selection");
        assert_eq!(remembered.provider, "openai");
        assert_eq!(remembered.model, "kimi-k3");
        assert_eq!(remembered.api_base.as_deref(), Some(OPENCODE_GO_API_BASE));
        assert!(
            !format!("{snap:?}").contains("oc_sk_test_key"),
            "public snapshot must never contain the session key"
        );

        // Local Ollama profile can start without a key.
        let mut local = profile_cfg("local", "openai", "qwen2.5-coder:14b", None, None);
        local.api_base = Some("http://127.0.0.1:11434/v1".to_string());
        let startup = startup_cfg(LlmProvider::Gemini, DEFAULT_GEMINI_MODEL, None);
        let h = LlmProfileHandle::new(&startup, &[local], false);
        assert_eq!(
            h.switch_profile("local").unwrap().model,
            "qwen2.5-coder:14b"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

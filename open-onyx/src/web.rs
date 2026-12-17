//! Servidor web HTTP/1.1 + SSE determinista y driver `WebDriver` para `openonyx serve`.
//!
//! Implementación pura sobre `std::net::TcpListener`, `std::thread`, `Condvar`, `serde_json`
//! y `blake3` (**0 `tokio`**, **0 crates externos nuevos**):
//! - Sirve la PWA mobile-first Vanilla HTML/CSS/JS embebida con `include_str!` (`open-onyx/web/`).
//! - Expone la API REST + SSE versionada (`/api/v1/...`) lista para clientes externos (p. ej. Svelte).
//! - Autenticación obligatoria por API key (`Authorization: Bearer` o cookie `HttpOnly` tras
//!   `POST /api/v1/auth/login`), bind seguro `127.0.0.1:8787` por defecto y rechazo automático de
//!   binds no loopback sin clave explícita (`>= 16` chars).
//! - Cabeceras de seguridad modernas (CSP estricto con `require-trusted-types-for 'script'`,
//!   `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `CORP`, `COOP`, `Sec-Fetch-Site`
//!   CSRF guard y `Clear-Site-Data` en logout).

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use onyx_soul_agents::{
    AgentGraph, ConceptId, EventBus, Graph, GraphView, IngressEvent, OnyxEvent, PlatformDriver,
    Reply, SnapshotStore, SurfaceBinding, Value, Vocab, pending_approvals,
};
use onyx_workspace::{
    ImpactAssessment, PermissionDecision, SandboxDriverKind, SproutSupervisor, WorkspaceModeHandle,
    WorkspacePolicy, WorkspaceTools, WorkspaceVocab, detect_sandbox_capabilities,
    graph_subagent_records, graph_workspace_plan, graph_workspace_services,
    is_secret_like_rel_path, preview_tool_diff,
};
use serde::{Deserialize, Serialize};

use crate::context::{ReasoningEffort, SessionTelemetryHandle};
use crate::gemini::StreamPreviewHandle;
use crate::graph_proj::{CachedGraphProjection, project_graph};
use crate::llm_profile::{
    LlmProfileHandle, LlmProvider, SessionLlmSetup, delete_profile_metadata_from_path,
    existing_profile_metadata, save_profile_metadata_to_path, user_global_config_path,
    validate_api_base,
};
use crate::pack::SharedPackStore;
use crate::session::UiIdlePump;
use crate::subagent::{
    MergePreviewState, SUBAGENT_PROPOSAL_CMD_PREFIX, SubagentHandle, effective_merge_decision,
};
use crate::time_debug::TimeDebugState;
use crate::tui_input::WorkspaceFileIndex;
use crate::vault::session_display_label;
use crate::workspace_view::{
    DiffError, GitRunner, StatusResult, TickResolution, WS_FRESH_WAIT_MS, WS_REDACTION_MARK,
    WorkspaceWatch, WsCause, WsView, compute_diff, compute_status, resolve_tick_view,
    serialize_live_diff, serialize_live_status, serialize_tick_diff, serialize_tick_status,
    serialize_tick_unavailable, validate_rel_path,
};

pub const DEFAULT_WEB_BIND: &str = "127.0.0.1:8787";
pub const MIN_EXPLICIT_API_KEY_LEN: usize = 16;
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 64 * 1024;
const MAX_SSE_CLIENTS: usize = 32;
/// `SDD-12` Fase 2: tope duro de suscriptores simultáneos de `/graph`
/// (5.ª pestaña → `429 Too Many Requests`).
pub const MAX_GRAPH_SUBSCRIBERS: usize = 4;
/// `SDD-12` Fase 2: keepalive del stream SSE del Glass-Box (segundos).
const GRAPH_SSE_KEEPALIVE_SECS: u64 = 15;
const STREAM_SSE_THROTTLE_MS: u64 = 120;
const MAX_STREAM_THOUGHT_BYTES: usize = 4 * 1024;
/// FIX-09: tope de hilos de conexión simultáneas (una conexión aparcada sin datos
/// pendientes NO cuenta: no tiene hilo). Dimensionado para el peor caso legítimo
/// conocido: 150 slowloris con datos pendientes + cliente legítimo + SSE
/// long-lived (`MAX_SSE_CLIENTS + margen`). El exceso recibe `503` sin crear hilo.
const MAX_CONCURRENT_CONNECTIONS: usize = 160;
/// FIX-10: tope de sesiones web vivas (evita DoS de memoria con logins válidos).
const MAX_LIVE_SESSIONS: usize = 16;
/// FIX-08/FIX-09: presupuesto TOTAL de lectura de la petición (línea + cabeceras +
/// cuerpo) desde que se acepta la conexión. El timeout de 10 s por `read` no basta:
/// un byte goteado cada <10 s lo renueva para siempre (slowloris).
const TOTAL_REQUEST_READ_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);
/// FIX-14: ventana deslizante del rate limit de login (por IP y global).
const LOGIN_FAIL_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);
const LOGIN_MAX_FAILURES_PER_IP: usize = 5;
const LOGIN_MAX_FAILURES_GLOBAL: usize = 20;
/// FIX-36: HSTS en modo expuesto (bind no loopback o `--behind-tls`).
const HSTS_VALUE: &str = "max-age=31536000; includeSubDomains";

const ASSET_INDEX_HTML: &str = include_str!("../web/index.html");
const ASSET_STYLES_CSS: &str = include_str!("../web/styles.css");
const ASSET_APP_JS: &str = include_str!("../web/app.js");
const ASSET_WORKSPACE_PANEL_JS: &str = include_str!("../web/workspace-panel.js");
const ASSET_GRAPH_HTML: &str = include_str!("../web/graph.html");
const ASSET_GRAPH_LAYOUT_JS: &str = include_str!("../web/graph-layout.js");
const ASSET_GRAPH_CLASSIC_JS: &str = include_str!("../web/graph-classic.js");
const ASSET_GRAPH_JS: &str = include_str!("../web/graph.js");
const ASSET_GRAPH_CSS: &str = include_str!("../web/graph.css");
const ASSET_MANIFEST: &str = include_str!("../web/manifest.webmanifest");
const ASSET_ICON_SVG: &str = include_str!("../web/icon.svg");
const ASSET_LOGO_JPG: &[u8] = include_bytes!("../web/logo.jpg");

const CSP_HEADER: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'; require-trusted-types-for 'script'";

// ── Ctrl+C limpio en `serve` (4C-audit) ───────────────────────────────────────

/// 1er pulso de Ctrl+C/SIGTERM: el handler de señal la levanta (solo atomics,
/// async-signal-safe) y un watcher ([`WebDriver::spawn_shutdown_watcher`]) la
/// propaga a `WebHub::quit` + `notify_all` sobre los condvars para que
/// `run_session` (`StopPolicy::Quit`) termine el bucle y guarde snapshot y
/// transcript en menos de ~35 ms, sin deadlock.
static SERVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);

/// Simula el 1er pulso de Ctrl+C/SIGTERM para tests: misma semántica que el
/// handler de señal (store `Release` sobre `SERVE_SHUTDOWN`).
#[cfg(test)]
pub(crate) fn mark_serve_shutdown_request() {
    SERVE_SHUTDOWN.store(true, Ordering::Release);
}

/// Solo para tests: restablece la bandera tras una prueba.
#[cfg(test)]
pub(crate) fn reset_serve_shutdown_request() {
    SERVE_SHUTDOWN.store(false, Ordering::Relaxed);
}

/// RAII: instala el handler de Ctrl+C/SIGTERM para `openonyx serve`.
///
/// - 1er pulso: levanta `SERVE_SHUTDOWN`; el proceso sigue vivo (apago limpio).
/// - 2º pulso: comportamiento por defecto (el SO termina el proceso).
/// - `Drop` restaura el handler previo; nunca hace `std::process::exit`.
#[cfg(windows)]
pub struct CtrlCGuard;

#[cfg(unix)]
pub struct CtrlCGuard {
    prev_sigint: usize,
    prev_sigterm: usize,
}

#[cfg(windows)]
mod ctrl_c {
    use std::sync::atomic::Ordering;

    type CtrlHandler = unsafe extern "system" fn(u32) -> i32;

    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<CtrlHandler>, add_handler: i32) -> i32;
    }

    const CTRL_C_EVENT: u32 = 0;
    const CTRL_BREAK_EVENT: u32 = 1;
    const CTRL_CLOSE_EVENT: u32 = 2;

    /// Solo `CTRL_C_EVENT`/`CTRL_BREAK_EVENT`/`CTRL_CLOSE_EVENT`: 1er pulso →
    /// flag + `1` (manejado); 2º → `0` (default: terminar). Cualquier otro
    /// evento (p. ej. `CTRL_LOGOFF_EVENT`) se delega al default (`0`).
    unsafe extern "system" fn handler(ctrl_type: u32) -> i32 {
        if !matches!(
            ctrl_type,
            CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT
        ) {
            return 0;
        }
        if super::SERVE_SHUTDOWN.swap(true, Ordering::AcqRel) {
            0
        } else {
            1
        }
    }

    pub(super) fn attach() {
        unsafe {
            SetConsoleCtrlHandler(Some(handler), 1);
        }
    }

    pub(super) fn detach() {
        unsafe {
            SetConsoleCtrlHandler(Some(handler), 0);
        }
    }
}

#[cfg(unix)]
mod ctrl_c {
    use std::sync::atomic::Ordering;

    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    const SIG_DFL: usize = 0;

    // FFI directo a libc (sin añadir la crate `libc`: el `Cargo.lock` es
    // invariante de SDD-04).
    unsafe extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }

    /// Handler async-signal-safe: solo un store atómico (`Release`,
    /// emparejado con los `Acquire` del watcher) + restaurar `SIG_DFL` para
    /// que el 2º pulso termine el proceso por defecto.
    extern "C" fn handler(sig: i32) {
        super::SERVE_SHUTDOWN.store(true, Ordering::Release);
        unsafe {
            signal(sig, SIG_DFL);
        }
    }

    pub(super) fn attach() -> (usize, usize) {
        unsafe {
            (
                signal(SIGINT, handler as usize),
                signal(SIGTERM, handler as usize),
            )
        }
    }

    pub(super) fn detach(prev_sigint: usize, prev_sigterm: usize) {
        unsafe {
            signal(SIGINT, prev_sigint);
            signal(SIGTERM, prev_sigterm);
        }
    }
}

impl CtrlCGuard {
    pub fn new() -> Self {
        // `SDD-04` 4C-audit: parte de estado limpio por si una `serve` previa
        // en el mismo proceso (p. ej. tests) dejó la bandera levantada.
        SERVE_SHUTDOWN.store(false, Ordering::Release);
        #[cfg(windows)]
        {
            ctrl_c::attach();
            Self
        }
        #[cfg(unix)]
        {
            let (prev_sigint, prev_sigterm) = ctrl_c::attach();
            Self {
                prev_sigint,
                prev_sigterm,
            }
        }
    }
}

impl Drop for CtrlCGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        ctrl_c::detach();
        #[cfg(unix)]
        ctrl_c::detach(self.prev_sigint, self.prev_sigterm);
    }
}

/// Configuración validada para arrancar `openonyx serve`.
#[derive(Clone, Debug)]
pub struct WebServerConfig {
    pub bind_addr: SocketAddr,
    pub api_key: String,
    pub generated_key: bool,
    pub cors_origin: Option<String>,
    /// FIX-16/FIX-36: modo explícito «detrás de proxy TLS» (`--behind-tls`).
    /// Es la única vía (junto con el propio bind no loopback) para el modo
    /// seguro: cookie `__Host-…; Secure` + HSTS. La cabecera `X-Forwarded-Proto`
    /// del cliente **nunca** se usa para decidirlo (FIX-16).
    pub behind_tls: bool,
    /// FIX-17: lista de `Host` permitidos (`--allowed-hosts a,b`). `None` =
    /// sin validación (comportamiento por defecto; el Host del cliente solo se
    /// compara, nunca se usa para generar URLs).
    pub allowed_hosts: Option<Vec<String>>,
}

impl WebServerConfig {
    /// FIX-36: el modo seguro es explícito — o el bind no es loopback (VPS),
    /// o el arranque declara `--behind-tls`.
    pub fn secure_mode(&self) -> bool {
        !self.bind_addr.ip().is_loopback() || self.behind_tls
    }
}

impl WebServerConfig {
    /// Resuelve dirección de escucha y política de API key:
    /// - En loopback (`127.0.0.1`, `[::1]`), genera clave aleatoria de 256 bits si no se provee.
    /// - En interfaces no loopback (`0.0.0.0`, IP pública VPS), exige clave explícita `>= 16` chars.
    pub fn resolve(
        raw_bind: &str,
        explicit_api_key: Option<String>,
        cors_origin: Option<String>,
    ) -> Result<Self, String> {
        let bind_addr: SocketAddr = raw_bind.trim().parse().map_err(|e| {
            format!("invalid --bind address `{raw_bind}` (expected `ip:port`, e.g. `127.0.0.1:8787`): {e}")
        })?;

        let is_loopback = bind_addr.ip().is_loopback();
        let trimmed_key = explicit_api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());

        let (api_key, generated_key) = match trimmed_key {
            Some(k) => {
                if !is_loopback && k.len() < MIN_EXPLICIT_API_KEY_LEN {
                    return Err(format!(
                        "refusing to bind non-loopback address `{bind_addr}` with an API key shorter than {MIN_EXPLICIT_API_KEY_LEN} characters"
                    ));
                }
                (k, false)
            }
            None => {
                if !is_loopback {
                    return Err(format!(
                        "refusing to bind non-loopback address `{bind_addr}` without an explicit API key: pass `--api-key <key>` or set `ONYX_WEB_API_KEY` (at least {MIN_EXPLICIT_API_KEY_LEN} characters)"
                    ));
                }
                (generate_ephemeral_api_key()?, true)
            }
        };

        let clean_cors = cors_origin
            .map(|o| o.trim().trim_end_matches('/').to_string())
            .filter(|o| !o.is_empty());
        if let Some(ref origin) = clean_cors {
            if origin == "*" || !(origin.starts_with("http://") || origin.starts_with("https://")) {
                return Err(format!(
                    "invalid --cors-origin `{origin}`: must be an explicit `http://` or `https://` origin (wildcard `*` is not allowed)"
                ));
            }
            // FIX-37: fuera de loopback un origen `http://` no protege la cookie
            // `Secure`: se rechaza al arrancar (solo `https://` o sin CORS).
            if !is_loopback && origin.starts_with("http://") {
                return Err(format!(
                    "refusing to bind non-loopback address `{bind_addr}` with `--cors-origin {origin}`: only `https://` origins are allowed in exposed mode (or omit `--cors-origin`)"
                ));
            }
        }

        Ok(Self {
            bind_addr,
            api_key,
            generated_key,
            cors_origin: clean_cors,
            behind_tls: false,
            allowed_hosts: None,
        })
    }

    /// FIX-16/FIX-36: declare que hay un proxy que termina TLS delante (la cookie
    /// sale con `__Host-…; Secure` y la respuesta con HSTS, sin depender de la
    /// cabecera `X-Forwarded-Proto` del cliente).
    pub fn behind_tls(mut self) -> Self {
        self.behind_tls = true;
        self
    }

    /// FIX-17: lista de hosts `Host` permitidos (comparación exacta, minúsculas).
    pub fn with_allowed_hosts(mut self, hosts: Vec<String>) -> Self {
        let hosts = hosts
            .into_iter()
            .map(|h| h.trim().trim_end_matches('/').to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        self.allowed_hosts = Some(hosts);
        self
    }
}

/// Genera una API key aleatoria de 256 bits usando el CSPRNG del sistema operativo.
pub fn generate_ephemeral_api_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    fill_os_random(&mut bytes)?;
    let mut hex = String::with_capacity(69);
    hex.push_str("onyx_");
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

#[cfg(windows)]
pub(crate) fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut std::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom failed (status 0x{status:08x})"))
    }
}

#[cfg(not(windows))]
pub(crate) fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("failed to open /dev/urandom: {e}"))?;
    f.read_exact(buf)
        .map_err(|e| format!("failed to read OS random bytes: {e}"))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let ha = blake3::hash(a);
    let hb = blake3::hash(b);
    let mut diff = 0u8;
    for (x, y) in ha.as_bytes().iter().zip(hb.as_bytes().iter()) {
        diff |= x ^ y;
    }
    diff == 0 && a.len() == b.len()
}

// ---------------------------------------------------------------------------
// Proyección JSON del estado de sesión (`onyx.web.state.v1`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct WebMemoryEntry {
    pub seq: i64,
    pub tick: i64,
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebAgentSnapshot {
    pub id: u64,
    pub name: String,
    pub is_root: bool,
    pub state: String,
    pub goal: String,
    pub steps: i64,
    pub max_steps: i64,
    pub memory: Vec<WebMemoryEntry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebStreamPreview {
    pub agent_id: u64,
    pub text: String,
    pub thought: String,
    pub thought_chars: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebImpactSnapshot {
    pub summary_line: String,
    pub hard_threshold_hit: bool,
    pub max_heat_bp: u32,
    pub callers: usize,
    pub hops: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebApprovalSnapshot {
    pub agent_id: u64,
    pub agent_name: String,
    pub request: u64,
    pub tool: String,
    pub args: String,
    pub diff: Option<String>,
    pub impact: Option<WebImpactSnapshot>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebTelemetrySnapshot {
    pub context_fill_pct: u8,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub thinking_tokens: u64,
    pub estimated_cost_usd: Option<f64>,
}

/// Metadatos públicos de un perfil LLM registrado (**SDD-03** Fase 4).
///
/// **Invariante de seguridad:** solo metadatos — `api_key`/`api_key_env`
/// nunca salen del handle; este struct no puede contenerlos por construcción.
#[derive(Clone, Debug, Serialize)]
pub struct WebLlmProfileSnapshot {
    pub id: String,
    pub provider: String,
    pub model: String,
    pub effort: String,
    pub api_base: Option<String>,
    pub available: bool,
    pub unavailable_reason: Option<String>,
}

/// Provider preset shown by the LLM setup manager (no secrets).
#[derive(Clone, Debug, Serialize)]
pub struct WebLlmPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: &'static str,
    pub api_base: Option<&'static str>,
    pub default_model: Option<&'static str>,
    pub env_hint: Option<&'static str>,
    pub requires_key: bool,
    pub list_models: bool,
    pub notes: &'static str,
    pub available: bool,
}

/// Last non-secret LLM target remembered across sessions (never contains keys).
#[derive(Clone, Debug, Serialize)]
pub struct WebLlmRemembered {
    pub profile_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
    pub api_base: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebSubagentSnapshot {
    pub job_id: String,
    pub name: String,
    /// Backend que ejecuta el job: `"native"` o el `id` del harness CLI externo (`SDD-10`).
    pub driver: String,
    pub status: String,
    pub ok: Option<bool>,
    pub spawn_tick: u64,
    pub branch: String,
    pub goal: String,
    pub touched_files: Vec<String>,
    pub summary: String,
}

/// `SDD-07` Fase 4A: proyección web del depurador temporal (`TimeFreeze`).
/// `pending_revert_files` sale de `live_effects` (grafo vivo, 0 I/O): es
/// exacto aunque `agents` proyecte el `preview_graph(cursor)`.
#[derive(Clone, Debug, Serialize)]
pub struct WebTimeDebugSnapshot {
    pub frozen: bool,
    pub cursor_tick: u64,
    pub present_tick: u64,
    pub available_ticks: Vec<u64>,
    pub pending_revert_files: Vec<String>,
    /// Sinergia `SDD-05` §9.4: comando copiable `openonyx bench --snapshot-dir <dir> --tick <cursor> --models <provider>:<model>` (solo si hay store de snapshots y objetivo LLM vivo con provider+modelo).
    pub bench_hint: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WebStateSnapshot {
    pub schema: &'static str,
    pub version: u64,
    pub tick: u64,
    pub mode: String,
    pub sandbox_badge: String,
    pub untrusted: bool,
    pub model: String,
    /// Drivers disponibles para `/spawn` (`"native"` + ids de `[[external_drivers]]`, `SDD-10`).
    pub drivers: Vec<String>,
    pub effort: String,
    /// `SDD-03` Fase 4: objetivo LLM vivo (selector en Web) — salen del
    /// `LlmProfileHandle` (hot-swap en frontera de tick); sin handle, el
    /// arranque estático y listas vacías.
    pub profile_id: String,
    pub provider: String,
    /// `add-llm-setup-manager`: `false` cuando `serve` arrancó sin credenciales/perfil
    /// (sin proveedor por defecto). Solo metadatos; **jamás** incluye `api_key`.
    pub llm_configured: bool,
    pub llm_api_base: Option<String>,
    pub llm_has_key: bool,
    pub profiles: Vec<WebLlmProfileSnapshot>,
    pub available_providers: Vec<String>,
    /// Provider presets (OpenRouter, OpenCode Go, Ollama, custom OpenAI-compatible, ...).
    pub llm_presets: Vec<WebLlmPreset>,
    /// Last non-secret selection remembered across `chat`/`serve` runs.
    pub llm_remembered: Option<WebLlmRemembered>,
    pub vault_label: Option<String>,
    pub focused_agent_id: Option<u64>,
    pub agents: Vec<WebAgentSnapshot>,
    pub subagents: Vec<WebSubagentSnapshot>,
    pub stream_preview: Option<WebStreamPreview>,
    pub pending_approval: Option<WebApprovalSnapshot>,
    pub plan: Option<String>,
    pub services: Option<String>,
    pub telemetry: WebTelemetrySnapshot,
    pub queued_prompts: Vec<String>,
    /// `SDD-07` Fase 4A: paridad TimeFreeze (TUI F1): `None` si la sesión no
    /// tiene depurador temporal (p. ej. `run`/`replay` headless).
    pub time_debug: Option<WebTimeDebugSnapshot>,
    /// `add-last-run-state` (D-4/D-11/D-13): último test o comando del agente raíz
    /// derivado de la memoria del grafo proyectado (`null` si aún no hay ninguno).
    pub last_run: Option<WebLastRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WebLastRun {
    pub run_id: i64,
    pub source: &'static str,
    pub is_test: bool,
    pub state: &'static str,
    pub command: String,
    pub exit_code: Option<i32>,
    pub tick: i64,
    pub excerpt: Vec<String>,
}

const LAST_RUN_EXCERPT_MAX_LINES: usize = 12;
const LAST_RUN_EXCERPT_MAX_CHARS: usize = 200;

/// Elimina secuencias de escape ANSI (CSI / OSC / ESC sueltos) y controles C0/C1 salvo `\t`.
fn strip_ansi_and_controls(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut cleaned = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x1b {
            i += 1;
            if i < bytes.len() && bytes[i] == b'[' {
                // CSI: ESC [ params intermediates final(0x40..=0x7e)
                i += 1;
                while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
            } else if i < bytes.len() && bytes[i] == b']' {
                // OSC: ESC ] ... (BEL | ESC \)
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
            }
            continue;
        }
        cleaned.push(b);
        i += 1;
    }
    let s = String::from_utf8_lossy(&cleaned);
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let cp = ch as u32;
        let is_ctrl = (cp <= 0x1f && ch != '\t') || (0x7f..=0x9f).contains(&cp);
        if !is_ctrl {
            out.push(ch);
        }
    }
    out
}

fn sanitize_excerpt_lines<'a, I: IntoIterator<Item = &'a str>>(lines: I) -> Vec<String> {
    let mut out = Vec::new();
    for raw in lines {
        let stripped = strip_ansi_and_controls(raw);
        let trimmed_end = stripped.trim_end_matches('\r');
        if trimmed_end.trim().is_empty() {
            continue;
        }
        let scrubbed = onyx_workspace::scrub_secrets(trimmed_end);
        let marked = scrubbed.replace("[REDACTED]", WS_REDACTION_MARK);
        let bounded: String = marked.chars().take(LAST_RUN_EXCERPT_MAX_CHARS).collect();
        out.push(bounded);
        if out.len() >= LAST_RUN_EXCERPT_MAX_LINES {
            break;
        }
    }
    out
}

fn build_shell_excerpt(obs: &str) -> Vec<String> {
    let mut content_lines: Vec<&str> = Vec::new();
    let mut saw_structured = false;
    for line in obs.lines() {
        let t = line.trim();
        if t.starts_with("exit_code:") || t == "stdout:" || t == "stderr:" {
            saw_structured = true;
            continue;
        }
        content_lines.push(line);
    }
    if saw_structured && !content_lines.is_empty() {
        sanitize_excerpt_lines(content_lines)
    } else {
        sanitize_excerpt_lines(obs.lines())
    }
}

fn parse_call_tool_and_args(text: &str) -> Option<(&str, &str)> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.find(char::is_whitespace) {
        Some(pos) => Some((&trimmed[..pos], trimmed[pos..].trim())),
        None => Some((trimmed, "")),
    }
}

fn extract_shell_command(args: &str) -> String {
    let trimmed = args.trim();
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(cmd) = val.get("command").and_then(|v| v.as_str()) {
                return cmd.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

fn parse_shell_exit_code(obs: &str) -> Option<i32> {
    for line in obs.lines() {
        let t = line.trim();
        if let Some(rest) = t
            .strip_prefix("exit_code:")
            .or_else(|| t.strip_prefix("exit code:"))
        {
            let token = rest.split_whitespace().next().unwrap_or("");
            if let Ok(n) = token
                .trim_end_matches(|c: char| !c.is_ascii_digit() && c != '-')
                .parse::<i32>()
            {
                return Some(n);
            }
        }
        if let Some(pos) = t.find("(exit ") {
            let after = &t[pos + 6..];
            if let Some(end) = after.find(')') {
                if let Ok(n) = after[..end].trim().parse::<i32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn parse_verify_marker(obs: &str) -> Option<(&'static str, String, Option<i32>, Vec<String>)> {
    let lines: Vec<&str> = obs.lines().collect();
    let mut last_idx: Option<(usize, &'static str, &str)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("[verify: PASS]") {
            last_idx = Some((idx, "pass", rest.trim()));
        } else if let Some(rest) = t.strip_prefix("[verify: FAIL]") {
            last_idx = Some((idx, "fail", rest.trim()));
        } else if let Some(rest) = t.strip_prefix("[verify: BLOCKED]") {
            last_idx = Some((idx, "blocked", rest.trim()));
        }
    }
    let (idx, state, rest) = last_idx?;

    let exit_code = if state == "pass" {
        Some(0)
    } else if let Some(pos) = rest.find("(exit ") {
        let after = &rest[pos + 6..];
        after
            .find(')')
            .and_then(|end| after[..end].trim().parse::<i32>().ok())
    } else {
        None
    };

    let command = if state == "pass" {
        // Format: `<N> rule(s) succeeded (<cmds>)` or `<cmd>`
        if let (Some(open), Some(close)) = (rest.rfind('('), rest.rfind(')')) {
            if close > open + 1 && rest[..open].contains("succeeded") {
                rest[open + 1..close].trim().to_string()
            } else {
                rest.to_string()
            }
        } else {
            rest.to_string()
        }
    } else if let Some(pos) = rest.find(" (") {
        rest[..pos].trim().to_string()
    } else {
        rest.to_string()
    };

    let diag_lines: Vec<&str> = lines[idx + 1..]
        .iter()
        .copied()
        .take_while(|l| {
            let t = l.trim();
            !t.starts_with("[verify:") && t != "(Fix the error before finishing the turn.)"
        })
        .collect();
    let excerpt = if diag_lines.iter().any(|l| !l.trim().is_empty()) {
        sanitize_excerpt_lines(diag_lines)
    } else {
        sanitize_excerpt_lines([lines[idx]])
    };

    Some((state, command, exit_code, excerpt))
}

/// Deriva `last_run` únicamente de la memoria del agente raíz (puro, 0 I/O, determinista).
pub fn compute_last_run(
    memory: &[WebMemoryEntry],
    verify_cmds: &[String],
    trusted: bool,
) -> Option<WebLastRun> {
    let declared: std::collections::HashSet<&str> = if trusted {
        verify_cmds
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    let has_declared = !declared.is_empty();

    let mut latest: Option<WebLastRun> = None;
    let mut consumed_observe: std::collections::HashSet<usize> = std::collections::HashSet::new();

    for (i, entry) in memory.iter().enumerate() {
        if entry.kind == "call" {
            let Some((tool, args)) = parse_call_tool_and_args(&entry.text) else {
                continue;
            };
            // Terminal entry for this call: first observe/tool_error/denied before the next call.
            let mut term: Option<(usize, &WebMemoryEntry)> = None;
            for (j, next) in memory.iter().enumerate().skip(i + 1) {
                if next.kind == "call" {
                    break;
                }
                if matches!(next.kind.as_str(), "observe" | "tool_error" | "denied") {
                    term = Some((j, next));
                    break;
                }
            }

            if tool == "shell_exec" {
                let cmd = extract_shell_command(args);
                if cmd.is_empty() {
                    continue;
                }
                let is_declared = declared.contains(cmd.as_str());
                if has_declared && !is_declared {
                    continue;
                }
                let (state, exit_code, tick, excerpt) = match term {
                    Some((_, t)) if t.kind == "observe" => {
                        let code = parse_shell_exit_code(&t.text);
                        let st = if code == Some(0) { "pass" } else { "fail" };
                        (st, code, t.tick, build_shell_excerpt(&t.text))
                    }
                    Some((_, t)) => (
                        "blocked",
                        None,
                        t.tick,
                        sanitize_excerpt_lines(t.text.lines()),
                    ),
                    None => ("running", None, entry.tick, Vec::new()),
                };
                latest = Some(WebLastRun {
                    run_id: entry.seq,
                    source: "shell",
                    is_test: is_declared,
                    state,
                    command: cmd,
                    exit_code,
                    tick,
                    excerpt,
                });
            } else if matches!(tool, "fs_write" | "fs_edit") {
                if let Some((j, t)) = term {
                    if t.kind == "observe" {
                        if let Some((state, command, exit_code, excerpt)) =
                            parse_verify_marker(&t.text)
                        {
                            consumed_observe.insert(j);
                            latest = Some(WebLastRun {
                                run_id: entry.seq,
                                source: "verify",
                                is_test: true,
                                state,
                                command,
                                exit_code,
                                tick: t.tick,
                                excerpt,
                            });
                        }
                    }
                }
            }
        } else if entry.kind == "observe" && !consumed_observe.contains(&i) {
            if let Some((state, command, exit_code, excerpt)) = parse_verify_marker(&entry.text) {
                latest = Some(WebLastRun {
                    run_id: entry.seq,
                    source: "verify",
                    is_test: true,
                    state,
                    command,
                    exit_code,
                    tick: entry.tick,
                    excerpt,
                });
            }
        }
    }

    latest
}

// ---------------------------------------------------------------------------
// Hub compartido entre hilos HTTP/SSE y el motor determinista (`WebDriver`)
// ---------------------------------------------------------------------------

struct HubState {
    version: u64,
    snapshot_json: String,
    stream_version: u64,
    stream_json: String,
    ws_version: u64,
    ws_event_json: String,
    state_dirty: bool,
    incoming_events: VecDeque<OnyxEvent>,
    queued_prompts: VecDeque<String>,
    focused_agent_id: Option<u64>,
    last_known_root: Option<u64>,
    active_approval: Option<(ConceptId, u64, String, String)>,
    root_busy: bool,
    tick: u64,
}

/// FIX-14: ventana deslizante de fallos de login, por dirección de origen y global.
/// El global existe porque detrás de un proxy el por-IP se puede distribuir
/// (y el coste de `blake3` de cada intento no se quiere multiplicar).
struct LoginRateLimiter {
    per_ip: BTreeMap<std::net::IpAddr, VecDeque<Instant>>,
    global: VecDeque<Instant>,
}

impl LoginRateLimiter {
    fn new() -> Self {
        Self {
            per_ip: BTreeMap::new(),
            global: VecDeque::new(),
        }
    }

    fn prune(&mut self, now: Instant) {
        while let Some(front) = self.global.front() {
            if now.duration_since(*front) > LOGIN_FAIL_WINDOW {
                self.global.pop_front();
            } else {
                break;
            }
        }
        for v in self.per_ip.values_mut() {
            while let Some(front) = v.front() {
                if now.duration_since(*front) > LOGIN_FAIL_WINDOW {
                    v.pop_front();
                } else {
                    break;
                }
            }
        }
        self.per_ip.retain(|_, v| !v.is_empty());
    }

    /// Devuelve los segundos hasta que la ventana vuelva a permitir (para
    /// `Retry-After`); `None` si no hay límite activo.
    fn limited_for(&mut self, ip: &std::net::IpAddr, now: Instant) -> Option<u64> {
        self.prune(now);
        let per_ip_limited = self
            .per_ip
            .get(ip)
            .is_some_and(|v| v.len() >= LOGIN_MAX_FAILURES_PER_IP);
        let global_limited = self.global.len() >= LOGIN_MAX_FAILURES_GLOBAL;
        if !per_ip_limited && !global_limited {
            return None;
        }
        let oldest = self
            .global
            .front()
            .copied()
            .or_else(|| self.per_ip.get(ip).and_then(|v| v.front().copied()));
        let wait = oldest
            .map(|o| {
                (LOGIN_FAIL_WINDOW - now.duration_since(o))
                    .as_secs()
                    .saturating_add(1)
            })
            .unwrap_or(60);
        Some(wait.clamp(1, 120))
    }

    fn record_failure(&mut self, ip: std::net::IpAddr, now: Instant) {
        self.prune(now);
        self.per_ip.entry(ip).or_default().push_back(now);
        self.global.push_back(now);
    }
}

struct WebHub {
    api_key: String,
    /// FIX-10: almacén de sesiones vivas (token aleatorio por login, tope
    /// `MAX_LIVE_SESSIONS`). Reemplaza el token único derivado por proceso:
    /// cada login emite uno nuevo, el logout lo revoca y un token filtrado
    /// deja de valer sin reiniciar `serve`.
    sessions: Mutex<Vec<String>>,
    /// FIX-14: rate limit de `POST /api/v1/auth/login`.
    login_rate: Mutex<LoginRateLimiter>,
    /// FIX-09: conexiones TCP activas (RAII en `ConnectionSlot`).
    conn_active: AtomicUsize,
    /// FIX-16/36: cookie `__Host-…; Secure` + HSTS (explícito, nunca por cabecera).
    secure_mode: bool,
    /// FIX-17: `Host` permitidos (`None` = sin validación).
    allowed_hosts: Option<Vec<String>>,
    cors_origin: Option<String>,
    workspace_root: Option<PathBuf>,
    policy: Option<WorkspacePolicy>,
    file_index: Mutex<WorkspaceFileIndex>,
    state: Arc<Mutex<HubState>>,
    state_cv: Arc<Condvar>,
    input_cv: Condvar,
    quit: Arc<AtomicBool>,
    sse_clients: Arc<AtomicUsize>,
    /// `SDD-07` Fase 4A: depurador temporal (mismo estado del bucle de
    /// sesión): `POST /api/v1/time/scrub` y el 409 de `POST /api/v1/command`
    /// bajo freeze lo leen directamente del hub. `Mutex` porque el
    /// `WebDriver` se construye **antes** del bucle de sesión: el
    /// `TimeDebugState` se inyecta en caliente vía `with_time_debug`
    /// (wiring diferido, 0 reconstrucción del hub).
    time_debug: Mutex<Option<TimeDebugState>>,
    /// `SDD-07` Fase 4A: scrub pendiente de republicar. El endpoint lo
    /// levanta (+`input_cv`); `pump_idle` lo consume **solo** cuando el
    /// `graph` recibido ya refleja el nuevo cursor (véase la lógica de
    /// defer dentro de `pump_idle`).
    time_scrub_dirty: AtomicBool,
    // ── `SDD-12` Fase 2: Glass-Box Graph (estado aislado de `HubState`/
    // `state_cv`, mismo patrón de `sse_clients`/`time_scrub_dirty`). ──
    /// Suscriptores activos de `/api/v1/graph/events` (RAII, tope 4).
    graph_subscribers: AtomicUsize,
    /// Cold-start pendiente: lo levanta `GraphSubscriberGuard::try_acquire`
    /// (+`input_cv`) y lo consume `pump_idle`/`present` sin avanzar ticks.
    graph_needs_snapshot: AtomicBool,
    /// Última proyección cacheada (live + 1 ranura histórica). El `Mutex`
    /// solo se adquiere para clonar/intercambiar `Arc<str>`; la proyección
    /// (recorrido del grafo) ocurre **fuera** del lock.
    graph_state: Mutex<GraphHubState>,
    graph_cv: Condvar,
    /// Tick real del motor (lo refresa `run_session`; seed inicial en
    /// `main.rs` tras un `--resume`). 0 bloqueo sobre el host.
    session_tick: Arc<AtomicU64>,
    /// Store de hitos para `/milestones` + `/tick/{n}` (inyectado en
    /// caliente vía `with_session_storage`; `Mutex` porque el `WebDriver`
    /// se construye antes del vault).
    graph_snapshot_store: Mutex<Option<SharedPackStore>>,
    /// `add-llm-setup-manager`: handle vivo del objetivo LLM y telemetría para
    /// `POST /api/v1/llm/config` (fuera de `/api/v1/command` y del grafo).
    llm_profile: Mutex<Option<LlmProfileHandle>>,
    telemetry: Mutex<Option<SessionTelemetryHandle>>,
    /// Watcher de solo lectura de cambios del workspace (`onyx.web.workspace.v1`).
    workspace_watch: Arc<WorkspaceWatch>,
}

/// `SDD-12` Fase 2: proyección cacheada del Glass-Box. `live` es la última
/// foto publicada por `present`/`pump_idle` (coherente con el último frame
/// SSE); `historical_cache` es la ranura única de inspección del scrubber.
struct GraphHubState {
    version: u64,
    live: Option<Arc<CachedGraphProjection>>,
    historical_cache: Option<(u64, Arc<CachedGraphProjection>)>,
}

/// `SDD-12` Fase 2: suscripción RAII del Glass-Box. `try_acquire` usa un CAS
/// sobre `graph_subscribers` (rechazo duro en `MAX_GRAPH_SUBSCRIBERS`) y
/// levanta `graph_needs_snapshot` + `input_cv` (mismo patrón que
/// `time_scrub_dirty`): el bucle de sesión proyecta en reposo sin avanzar
/// `host.ticks()`. `Drop` limpia la caché solo cuando el contador cae de
/// `1` a `0`, **re-verificado bajo lock** (evita limpiar una caché recién
/// publicada por otro suscriptor).
struct GraphSubscriberGuard(Arc<WebHub>);

impl GraphSubscriberGuard {
    /// `None` si el tope de `MAX_GRAPH_SUBSCRIBERS` ya está alcanzado.
    fn try_acquire(hub: &Arc<WebHub>) -> Option<Self> {
        let mut current = hub.graph_subscribers.load(Ordering::Acquire);
        loop {
            if current >= MAX_GRAPH_SUBSCRIBERS {
                return None;
            }
            match hub.graph_subscribers.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        hub.graph_needs_snapshot.store(true, Ordering::Release);
        hub.input_cv.notify_all();
        Some(Self(Arc::clone(hub)))
    }
}

impl Drop for GraphSubscriberGuard {
    fn drop(&mut self) {
        let prev = self.0.graph_subscribers.fetch_sub(1, Ordering::AcqRel);
        if prev == 1 {
            if let Ok(mut g) = self.0.graph_state.lock() {
                if self.0.graph_subscribers.load(Ordering::Acquire) == 0 {
                    g.live = None;
                    g.historical_cache = None;
                }
            }
        }
    }
}

/// Rechazo de `POST /api/v1/command`. `BadRequest` → `400`; `TimeFrozen` →
/// `409 Conflict` (paridad TimeFreeze, `SDD-07` Fase 4A).
enum WebCommandRejection {
    BadRequest(String),
    TimeFrozen(String),
}

impl WebHub {
    fn new(
        config: &WebServerConfig,
        workspace_root: Option<PathBuf>,
        policy: Option<WorkspacePolicy>,
    ) -> Result<Arc<Self>, String> {
        let quit = Arc::new(AtomicBool::new(false));
        let sse_clients = Arc::new(AtomicUsize::new(0));
        let state = Arc::new(Mutex::new(HubState {
            version: 0,
            snapshot_json: "{}".to_string(),
            stream_version: 0,
            stream_json: "null".to_string(),
            ws_version: 0,
            ws_event_json: String::new(),
            state_dirty: false,
            incoming_events: VecDeque::new(),
            queued_prompts: VecDeque::new(),
            focused_agent_id: None,
            last_known_root: None,
            active_approval: None,
            root_busy: false,
            tick: 0,
        }));
        let state_cv = Arc::new(Condvar::new());
        let ws_state = Arc::clone(&state);
        let ws_cv = Arc::clone(&state_cv);
        let workspace_watch = WorkspaceWatch::spawn_live_with_sink(
            workspace_root.clone(),
            policy.clone(),
            Arc::clone(&quit),
            Arc::clone(&sse_clients),
            Some(Arc::new(move |event_json: String| {
                if let Ok(mut g) = ws_state.lock() {
                    g.ws_event_json = event_json;
                    g.ws_version = g.ws_version.saturating_add(1);
                }
                ws_cv.notify_all();
            })),
        )?;
        Ok(Arc::new(Self {
            api_key: config.api_key.clone(),
            sessions: Mutex::new(Vec::new()),
            login_rate: Mutex::new(LoginRateLimiter::new()),
            conn_active: AtomicUsize::new(0),
            secure_mode: config.secure_mode(),
            allowed_hosts: config.allowed_hosts.clone(),
            cors_origin: config.cors_origin.clone(),
            workspace_root,
            policy,
            file_index: Mutex::new(WorkspaceFileIndex::default()),
            state,
            state_cv,
            input_cv: Condvar::new(),
            quit,
            sse_clients,
            time_debug: Mutex::new(None),
            time_scrub_dirty: AtomicBool::new(false),
            graph_subscribers: AtomicUsize::new(0),
            graph_needs_snapshot: AtomicBool::new(false),
            graph_state: Mutex::new(GraphHubState {
                version: 0,
                live: None,
                historical_cache: None,
            }),
            graph_cv: Condvar::new(),
            session_tick: Arc::new(AtomicU64::new(0)),
            graph_snapshot_store: Mutex::new(None),
            llm_profile: Mutex::new(None),
            telemetry: Mutex::new(None),
            workspace_watch,
        }))
    }

    /// `SDD-12` Fase 2 + `harden-graph-sse-stream` (R-G6): proyecta el grafo **fuera**
    /// del `Mutex` (coste acotado por `project_graph`) e intercambia el `Arc` bajo lock
    /// breve. Si el JSON proyectado es byte-a-byte idéntico al marco vivo actual (solo
    /// puede ocurrir en repeticiones del mismo tick; L-13), no incrementa `version` ni
    /// despierta a los suscriptores SSE.
    fn publish_live_graph(&self, graph: &dyn GraphView) {
        let tick = self.session_tick.load(Ordering::Acquire);
        let projection = project_graph(graph, tick, "live");
        let changed = if let Ok(mut g) = self.graph_state.lock() {
            let same = g.live.as_ref().is_some_and(|prev| {
                prev.topology_json.as_ref() == projection.topology_json.as_ref()
            });
            if same {
                false
            } else {
                g.version = g.version.saturating_add(1);
                g.live = Some(Arc::new(projection));
                true
            }
        } else {
            false
        };
        if changed {
            self.graph_cv.notify_all();
        }
    }

    fn take_state_dirty(&self) -> bool {
        self.state
            .lock()
            .map(|mut g| std::mem::replace(&mut g.state_dirty, false))
            .unwrap_or(false)
    }

    fn verify_api_key(&self, candidate: &str) -> bool {
        constant_time_eq(candidate.as_bytes(), self.api_key.as_bytes())
    }

    /// FIX-10: emite un token de sesión aleatorio de 256 bits. Si el almacén está
    /// a tope (`MAX_LIVE_SESSIONS`), rechaza en vez de expulsar (no se rompe una
    /// sesión legítima por llegar otra).
    fn create_session(&self) -> Result<String, String> {
        let mut bytes = [0u8; 32];
        fill_os_random(&mut bytes).map_err(|e| format!("failed to generate session token: {e}"))?;
        let mut token = String::with_capacity(64);
        for b in bytes {
            use std::fmt::Write as _;
            let _ = write!(token, "{b:02x}");
        }
        let mut sessions = self.sessions.lock().unwrap();
        if sessions.len() >= MAX_LIVE_SESSIONS {
            return Err(format!(
                "too many active web sessions (max {MAX_LIVE_SESSIONS}); log out a browser and retry"
            ));
        }
        sessions.push(token.clone());
        Ok(token)
    }

    /// FIX-10: revoca una sesión (logout). `false` si no estaba viva.
    fn revoke_session(&self, token: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        let before = sessions.len();
        sessions.retain(|t| !constant_time_eq(t.as_bytes(), token.as_bytes()));
        sessions.len() != before
    }

    /// FIX-10: comparación en tiempo constante contra el almacén (se recorren
    /// TODAS las sesiones aunque una casa, para no filtrar posición por timing).
    fn verify_session_cookie(&self, candidate: &str) -> bool {
        let sessions = self.sessions.lock().unwrap();
        sessions
            .iter()
            .any(|t| constant_time_eq(t.as_bytes(), candidate.as_bytes()))
    }

    /// `SDD-07` Fase 4A: paridad TimeFreeze en Web (igual que el `F1 Chat`
    /// del TUI). Bajo congelación (o con el cursor anclado en el pasado) un
    /// prompt **plano** no se encola al bus — un turno desordenado rompería la
    /// bit-a-bit del replay. Los comandos `/…` y `!…` sí se encolan (vías de
    /// escape: `/go`, `/inject`, `/graph`, `/step`, `/step-llm`).
    ///
    /// Devuelve `Err(TimeFrozenRejection)` si el prompt plano está bloqueado
    /// (el handler lo mapea a `409 Conflict`); el resto de rechazos (prefix
    /// reservado, vacío) siguen siendo `400`.
    fn push_web_command(&self, raw_cmd: &str) -> Result<(), WebCommandRejection> {
        let cmd = raw_cmd.trim();
        if cmd.is_empty() {
            return Err(WebCommandRejection::BadRequest(
                "command cannot be empty".to_string(),
            ));
        }
        if cmd.starts_with(SUBAGENT_PROPOSAL_CMD_PREFIX.trim_end()) || cmd.starts_with("/__onyx_") {
            return Err(WebCommandRejection::BadRequest(
                "reserved internal command prefix".to_string(),
            ));
        }
        // `SDD-07` Fase 4A: el handle se clona bajo lock breve (Arcs baratos);
        // el resto de la lectura es thread-safe en `TimeDebugState` (atomics).
        let td = self
            .time_debug
            .lock()
            .map(|guard| guard.as_ref().cloned())
            .unwrap_or(None);
        if let Some(td) = td {
            if (td.is_frozen() || td.cursor() < td.present())
                && !cmd.starts_with('/')
                && !cmd.starts_with('!')
            {
                return Err(WebCommandRejection::TimeFrozen(
                    "Paused in TIME FROZEN: use /go to resume or /inject to stage memory (or return to present)"
                        .to_string(),
                ));
            }
        }
        let mut guard = self
            .state
            .lock()
            .map_err(|_| WebCommandRejection::BadRequest("web hub lock poisoned".to_string()))?;
        if guard.root_busy && !crate::command::is_immediate_session_command(cmd) {
            guard.queued_prompts.push_back(cmd.to_string());
            guard.state_dirty = true;
        } else {
            let lower = cmd.to_ascii_lowercase();
            if lower == "/cancel"
                || lower.starts_with("/cancel ")
                || lower == "/stop"
                || lower.starts_with("/stop ")
            {
                guard.queued_prompts.clear();
                guard.active_approval = None;
                guard.state_dirty = true;
            }
            guard
                .incoming_events
                .push_back(OnyxEvent::Ingress(IngressEvent::Command(cmd.to_string())));
        }
        self.input_cv.notify_all();
        Ok(())
    }

    /// `SDD-07` Fase 4A: aplica un scrub efímero al depurador temporal y
    /// levanta `time_scrub_dirty` + `input_cv` para el push SSE inmediato.
    ///
    /// Payload flexible (JSON):
    /// - `{ "action": "freeze" | "unfreeze" | "return_to_present" |
    ///   "scrub_to" | "scrub_delta", "tick"?: u64, "delta"?: i64 }`
    /// - Shorthands: `{ "freeze": true }`, `{ "tick": 5 }`, `{ "delta": -1 }`.
    ///
    /// **100% efímero**: solo muta `TimeDebugState`; nunca escribe en
    /// `ONYXTR2` ni avanza ticks. Devuelve el snapshot `time_debug` actualizado
    /// (para el body `{"ok":true,"time_debug":...}`) o `Err` accionable
    /// (p. ej. tick purgado/futuro → `400`).
    fn apply_time_scrub(&self, body: &[u8]) -> Result<WebTimeDebugSnapshot, String> {
        let td = self
            .time_debug
            .lock()
            .map_err(|_| "web hub time_debug lock poisoned".to_string())?
            .as_ref()
            .cloned()
            .ok_or_else(|| "time debug is not available in this session".to_string())?;
        let v: serde_json::Value = serde_json::from_slice(body)
            .map_err(|_| "expected a JSON object for time/scrub".to_string())?;
        if !v.is_object() {
            return Err("expected a JSON object for time/scrub".to_string());
        }
        let action = v
            .get("action")
            .and_then(|a| a.as_str())
            .map(|a| a.to_ascii_lowercase());
        let tick = v.get("tick").and_then(|t| t.as_u64());
        let delta = v.get("delta").and_then(|d| d.as_i64());

        match action.as_deref() {
            // `action` explícito (forma canónica).
            Some(a) => match a {
                "freeze" => td.freeze(),
                "unfreeze" => td.unfreeze(),
                "return_to_present" => td.return_to_present(),
                "scrub_to" => {
                    let t = tick.ok_or("scrub_to requires `tick`")?;
                    td.scrub_to(t).map_err(|e| e.0.clone())?;
                }
                "scrub_delta" => {
                    let d = delta.ok_or("scrub_delta requires `delta`")?;
                    td.scrub_delta(d).map_err(|e| e.0.clone())?;
                }
                other => {
                    return Err(format!(
                        "unknown time/scrub action `{other}` (expected freeze | unfreeze | \
                         return_to_present | scrub_to | scrub_delta)"
                    ));
                }
            },
            // Shorthands: `{ "freeze": true }` / `{ "tick": N }` / `{ "delta": N }`.
            None => {
                if v.get("freeze").and_then(|f| f.as_bool()) == Some(true) {
                    td.freeze();
                } else if v.get("unfreeze").and_then(|f| f.as_bool()) == Some(true) {
                    td.unfreeze();
                } else if v.get("return_to_present").and_then(|f| f.as_bool()) == Some(true) {
                    td.return_to_present();
                } else if let Some(t) = tick {
                    td.scrub_to(t).map_err(|e| e.0.clone())?;
                } else if let Some(d) = delta {
                    td.scrub_delta(d).map_err(|e| e.0.clone())?;
                } else {
                    return Err(
                        "time/scrub needs an `action` (or shorthand `freeze`/`tick`/`delta`)"
                            .to_string(),
                    );
                }
            }
        };

        // Push SSE inmediato: despierta `pump_idle`, que republica el
        // `WebStateSnapshot` con el nuevo `preview_graph(cursor)` (0 ticks,
        // 0 `ONYXTR2`).
        self.time_scrub_dirty.store(true, Ordering::Release);
        self.input_cv.notify_all();

        Ok(web_time_debug_snapshot(&td, None))
    }

    fn push_web_approval(
        &self,
        agent_id: u64,
        request: u64,
        approve: bool,
        reason: &str,
    ) -> Result<(), String> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "web hub lock poisoned".to_string())?;
        let Some((active_agent, active_req, _, _)) = guard.active_approval.as_ref() else {
            return Err("no pending approval".to_string());
        };
        if active_agent.0 != agent_id || *active_req != request {
            return Err(format!(
                "approval mismatch (expected agent={} req={}, got agent={} req={})",
                active_agent.0, active_req, agent_id, request
            ));
        }
        let ev = if approve {
            Reply::approve(*active_agent, *active_req).to_event()
        } else {
            let msg = if reason.trim().is_empty() {
                "denied by user in Web UI"
            } else {
                reason.trim()
            };
            Reply::deny(*active_agent, *active_req, msg).to_event()
        };
        guard.active_approval = None;
        guard.incoming_events.push_back(ev);
        self.input_cv.notify_all();
        Ok(())
    }

    fn set_focused_agent(&self, agent_id: u64) -> Result<(), String> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "web hub lock poisoned".to_string())?;
        // `FIX-21`: validar el id contra el snapshot actual del hub: si no
        // existe, no hay efecto real y el endpoint responde 404 (antes
        // `{"ok":true}` con cualquier entero).
        let snapshot: serde_json::Value =
            serde_json::from_str(&guard.snapshot_json).unwrap_or(serde_json::Value::Null);
        let exists = snapshot
            .get("agents")
            .and_then(|a| a.as_array())
            .is_some_and(|agents| {
                agents
                    .iter()
                    .any(|a| a.get("id").and_then(|i| i.as_u64()) == Some(agent_id))
            });
        if !exists {
            return Err(format!("unknown agent_id {agent_id}"));
        }
        guard.focused_agent_id = Some(agent_id);
        guard.state_dirty = true;
        drop(guard);
        self.input_cv.notify_all();
        Ok(())
    }

    fn clear_queue(&self) -> Result<(), String> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "web hub lock poisoned".to_string())?;
        guard.queued_prompts.clear();
        guard.state_dirty = true;
        self.input_cv.notify_all();
        Ok(())
    }

    fn search_files(&self, query: &str) -> Vec<String> {
        let q = query.trim().to_ascii_lowercase();
        let Ok(mut idx) = self.file_index.lock() else {
            return Vec::new();
        };
        let all = idx.files(self.workspace_root.as_deref(), self.policy.as_ref());
        let mut matches: Vec<String> = all
            .iter()
            // `FIX-18`: el listado de la PWA no expone control plane ni nombres
            // clásicos de secreto (`.env*`, `id_rsa`, `*.pem`, …) ni en búsqueda
            // vacía ni con `q=`: antes del filtro de query, para que `q=env` no
            // los devuelva.
            .filter(|f| !is_secret_like_rel_path(f))
            .filter(|f| q.is_empty() || f.to_ascii_lowercase().contains(&q))
            .take(12)
            .cloned()
            .collect();
        matches.sort();
        matches
    }
}

// ---------------------------------------------------------------------------
// WebDriver (`PlatformDriver`) y WebHandle (`UiIdlePump`)
// ---------------------------------------------------------------------------

struct WebRuntimeInner {
    vocab: Vocab,
    ws_vocab: Option<WorkspaceVocab>,
    workspace_root: Option<PathBuf>,
    policy: Option<WorkspacePolicy>,
    tools: Option<WorkspaceTools>,
    sprout: Option<SproutSupervisor>,
    subagents: Option<SubagentHandle>,
    mode_handle: WorkspaceModeHandle,
    stream_preview: StreamPreviewHandle,
    telemetry: SessionTelemetryHandle,
    /// `SDD-03` Fase 3: fuente live del objetivo LLM (hot-swap en frontera de
    /// tick). Si existe, `model`/`effort` del snapshot salen de aquí; si no,
    /// del arranque estático (`model_name`/`reasoning_effort`).
    llm_profile: Option<LlmProfileHandle>,
    model_name: String,
    reasoning_effort: Option<ReasoningEffort>,
    session_label: Option<String>,
    snapshot_store: Option<SharedPackStore>,
    /// `SDD-07` Fase 4A: depurador temporal (para `publish_snapshot`:
    /// `WebStateSnapshot.time_debug`, proyección del `preview_graph(cursor)`
    /// + `pending_revert_files` desde `live_effects`).
    time_debug: Option<TimeDebugState>,
    restore_epoch: Option<Arc<AtomicU64>>,
    last_restore_epoch: u64,
    last_ws_session_tick: Option<u64>,
    native_driver: SandboxDriverKind,
    hub: Arc<WebHub>,
    cached_approval_diff: Option<String>,
    cached_approval_impact: Option<ImpactAssessment>,
    cached_approval_key: Option<(ConceptId, u64)>,
    stream_pending: bool,
    last_stream_emit: Instant,
}

/// Handle ligero implementado para `UiIdlePump` (usado por `run_session` en `StopPolicy::Quit`).
#[derive(Clone)]
pub struct WebHandle {
    inner: Arc<Mutex<WebRuntimeInner>>,
    hub: Arc<WebHub>,
}

impl UiIdlePump for WebHandle {
    fn render(&self, graph: &dyn GraphView) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.publish_snapshot(graph, false);
        }
        if self.hub.graph_subscribers.load(Ordering::Acquire) > 0 {
            self.hub
                .graph_needs_snapshot
                .store(false, Ordering::Release);
            self.hub.publish_live_graph(graph);
        }
    }

    fn has_queued_events(&self) -> bool {
        self.hub
            .state
            .lock()
            .map(|g| !g.incoming_events.is_empty())
            .unwrap_or(false)
    }

    fn pump_idle(&self, graph: &dyn GraphView) {
        // `SDD-07` Fase 4A: el `graph` recibido fue calculado por `run_session`
        // justo antes de llamar (puede ser el `preview_graph(cursor)`). Captura
        // el `(frozen, cursor, present)` de `TimeDebugState` en ese momento: si
        // cambia DURANTE el wait, el `graph` queda obsoleto y la republicación
        // debe esperar a la siguiente iteración del bucle (que recalcula el
        // `preview_graph`), no a esta llamada.
        // `TimeDebugState` es clonable (Arcs internos): se clona bajo lock breve
        // y el resto de la lógica opera sobre el handle thread-safe.
        let td = self
            .hub
            .time_debug
            .lock()
            .map(|guard| guard.as_ref().cloned())
            .unwrap_or(None);
        let key_at_call = td
            .as_ref()
            .map(|t| (t.is_frozen(), t.cursor(), t.present()));
        let scrub_pending = self.hub.time_scrub_dirty.load(Ordering::Acquire);

        // Espera breve sobre Condvar (35ms): despierta al instante si llega un comando web,
        // sin consumir CPU y sin avanzar `host.ticks()`. Con un scrub pendiente
        // no se espera: se regresa al bucle para que `run_session` recalculé el
        // `preview_graph` y la siguiente llamada republicá de inmediato.
        if let Ok(guard) = self.hub.state.lock() {
            // `SDD-04` 4C-audit: `Acquire` emparejado con el `Release` del
            // watcher de apago (`spawn_shutdown_watcher`).
            let needs_wait = guard.incoming_events.is_empty()
                && !self.hub.quit.load(Ordering::Acquire)
                && !scrub_pending;
            if needs_wait {
                let _ = self
                    .hub
                    .input_cv
                    .wait_timeout(guard, Duration::from_millis(35));
            }
        }
        // ¿El depurador cambió durante el wait? (scrub/`/go`/`/rewind` en caliente)
        let key_after = td.map(|t| (t.is_frozen(), t.cursor(), t.present()));
        let graph_is_fresh = match (key_at_call, key_after) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };

        // `SDD-12` Fase 2: cold-start del Glass-Box — un suscriptor nuevo en
        // reposo levantó `graph_needs_snapshot`; se proyecta y publica la
        // foto actual **sin avanzar `host.ticks()`** (0 fuga de ticks;
        // mismo patrón que `time_scrub_dirty`).
        if self.hub.graph_needs_snapshot.swap(false, Ordering::AcqRel)
            && self.hub.graph_subscribers.load(Ordering::Acquire) > 0
        {
            self.hub.publish_live_graph(graph);
        }

        if let Ok(mut inner) = self.inner.lock() {
            let stream_dirty = inner.stream_preview.take_dirty();
            let telemetry_dirty = inner.telemetry.take_dirty();
            // `SDD-03` Fase 3: un cambio LLM en caliente marca dirty → la
            // cabecera (model/effort) se actualiza sin tocar el bucle determinista.
            let llm_dirty = inner
                .llm_profile
                .as_ref()
                .is_some_and(LlmProfileHandle::take_dirty);
            let dispatched = inner.dispatch_queued_if_idle(graph);
            let hub_dirty = self.hub.take_state_dirty();

            // `SDD-07` Fase 4A: se consume el flag de scrub SOLO si el `graph`
            // es fresco; si no, se deja puesto para que la siguiente llamada
            // (con el `preview_graph` recalculado) haga el push SSE.
            let scrub_dirty = if graph_is_fresh {
                self.hub.time_scrub_dirty.swap(false, Ordering::AcqRel)
            } else {
                false
            };

            // Solo serializamos y difundimos `event: state` completo cuando realmente cambió
            // el estado de sesión/telemetría/cola/objetivo LLM/TimeFreeze (0 trabajo de grafo en reposo o durante streaming).
            if telemetry_dirty || dispatched || hub_dirty || llm_dirty || scrub_dirty {
                inner.publish_snapshot(graph, true);
            }

            // Los deltas de streaming/pensamiento viajan por `event: stream` ligero con throttle (~120 ms).
            if stream_dirty {
                inner.stream_pending = true;
            }
            if inner.stream_pending
                && inner.last_stream_emit.elapsed() >= Duration::from_millis(STREAM_SSE_THROTTLE_MS)
            {
                inner.stream_pending = false;
                inner.last_stream_emit = Instant::now();
                inner.publish_stream_preview(graph);
            }
        }
    }

    /// `SDD-07` Fase 2: encola el comando sellado; el próximo
    /// `WebDriver::poll` drena `incoming_events` vía `bridge.push`
    /// (queda grabado en `ONYXTR2`).
    fn queue_ingress(&self, event: OnyxEvent) {
        if let Ok(mut guard) = self.hub.state.lock() {
            guard.incoming_events.push_back(event);
            self.hub.input_cv.notify_all();
        }
    }
}

/// Driver determinista para `openonyx serve` que proyecta el grafo a clientes Web/SSE.
pub struct WebDriver {
    inner: Arc<Mutex<WebRuntimeInner>>,
    hub: Arc<WebHub>,
    local_addr: SocketAddr,
}

impl WebDriver {
    pub fn start(
        vocab: Vocab,
        config: &WebServerConfig,
        workspace_root: Option<PathBuf>,
        policy: Option<WorkspacePolicy>,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind(config.bind_addr)
            .map_err(|e| format!("failed to bind `{}`: {e}", config.bind_addr))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read bound address: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to configure listener: {e}"))?;

        let hub = WebHub::new(config, workspace_root.clone(), policy.clone())?;
        let native_driver = detect_sandbox_capabilities().native_driver;
        let inner = Arc::new(Mutex::new(WebRuntimeInner {
            vocab,
            ws_vocab: None,
            workspace_root,
            policy,
            tools: None,
            sprout: None,
            subagents: None,
            mode_handle: WorkspaceModeHandle::default(),
            stream_preview: StreamPreviewHandle::default(),
            telemetry: SessionTelemetryHandle::default(),
            llm_profile: None,
            model_name: String::new(),
            reasoning_effort: None,
            session_label: None,
            snapshot_store: None,
            time_debug: None,
            restore_epoch: None,
            last_restore_epoch: 0,
            last_ws_session_tick: None,
            native_driver,
            hub: Arc::clone(&hub),
            cached_approval_diff: None,
            cached_approval_impact: None,
            cached_approval_key: None,
            stream_pending: false,
            last_stream_emit: Instant::now()
                .checked_sub(Duration::from_secs(1))
                .unwrap_or_else(Instant::now),
        }));

        let accept_hub = Arc::clone(&hub);
        thread::spawn(move || accept_loop(listener, accept_hub));

        Ok(Self {
            inner,
            hub,
            local_addr,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn with_mode_handle(self, mode_handle: WorkspaceModeHandle) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.mode_handle = mode_handle;
        }
        self
    }

    pub fn with_tools(self, tools: WorkspaceTools) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.tools = Some(tools);
        }
        self
    }

    pub fn with_sprout(self, sprout: SproutSupervisor) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.sprout = Some(sprout);
        }
        self
    }

    pub fn with_subagents(self, subagents: SubagentHandle) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.subagents = Some(subagents);
        }
        self
    }

    pub fn with_workspace_vocab(self, ws_vocab: WorkspaceVocab) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.ws_vocab = Some(ws_vocab);
        }
        self
    }

    pub fn with_stream_preview(self, stream_preview: StreamPreviewHandle) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.stream_preview = stream_preview;
        }
        self
    }

    pub fn with_telemetry(self, telemetry: SessionTelemetryHandle) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.telemetry = telemetry.clone();
        }
        if let Ok(mut guard) = self.hub.telemetry.lock() {
            *guard = Some(telemetry);
        }
        self
    }

    pub fn with_model_info(
        self,
        model: impl Into<String>,
        effort: Option<ReasoningEffort>,
    ) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.model_name = model.into();
            inner.reasoning_effort = effort;
        }
        self
    }

    /// `SDD-03` Fase 3: conecta el handle LLM vivo a la cabecera — `model`/
    /// `effort` del snapshot siguen el hot-swap (`/profile`/`/provider`/
    /// `/model`/`/effort` en frontera de tick); sin handle, fallback al
    /// arranque estático de [`WebDriver::with_model_info`].
    pub fn with_llm_profile(self, profile: LlmProfileHandle) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.llm_profile = Some(profile.clone());
        }
        if let Ok(mut guard) = self.hub.llm_profile.lock() {
            *guard = Some(profile);
        }
        self
    }

    pub fn with_session_storage(
        self,
        session_label: Option<String>,
        snapshot_store: Option<SharedPackStore>,
    ) -> Self {
        if let Ok(mut inner) = self.inner.lock() {
            inner.session_label = session_label;
            inner.snapshot_store = snapshot_store.clone();
        }
        // `SDD-12` Fase 2: la misma referencia alimenta `/milestones` y
        // `/tick/{n}` desde el hub (los handlers de `dispatch` no ven `inner`).
        if let Ok(mut guard) = self.hub.graph_snapshot_store.lock() {
            *guard = snapshot_store;
        }
        self
    }

    /// `SDD-12` Fase 2: handle del tick real del motor. `main.rs` lo siembra
    /// tras un `--resume` (el host arranca en el tick objetivo antes de la
    /// primera `step_with` del bucle de sesión).
    /// Conecta la época de restauración del host (`FIX-01`) para disparar
    /// `WsCause::Rewind` al restaurar el workspace con `/rewind`.
    pub fn with_restore_epoch(self, restore_epoch: Arc<AtomicU64>) -> Self {
        let initial = restore_epoch.load(Ordering::Acquire);
        if let Ok(mut inner) = self.inner.lock() {
            inner.restore_epoch = Some(restore_epoch);
            inner.last_restore_epoch = initial;
        }
        self
    }

    pub fn workspace_watch(&self) -> Arc<WorkspaceWatch> {
        Arc::clone(&self.hub.workspace_watch)
    }

    pub fn session_tick(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.hub.session_tick)
    }

    /// `SDD-07` Fase 4A: paridad TimeFreeze en Web. El mismo `TimeDebugState`
    /// del bucle de sesión (clon barato: Arcs internos) alimenta
    /// `WebStateSnapshot.time_debug` (preview + `pending_revert_files` desde
    /// `live_effects`) y el endpoint efímero `POST /api/v1/time/scrub`.
    pub fn with_time_debug(self, time_debug: TimeDebugState) -> Self {
        if let Ok(mut guard) = self.hub.time_debug.lock() {
            *guard = Some(time_debug.clone());
        }
        if let Ok(mut inner) = self.inner.lock() {
            inner.time_debug = Some(time_debug);
        }
        self
    }

    pub fn handle(&self) -> WebHandle {
        WebHandle {
            inner: Arc::clone(&self.inner),
            hub: Arc::clone(&self.hub),
        }
    }

    pub fn quit_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.hub.quit)
    }

    /// Watcher ligero (polling 5 ms) que, al ver `SERVE_SHUTDOWN` (1er Ctrl+C),
    /// propaga el apago a `WebHub::quit` y despierta los condvars para que
    /// `pump_idle` y el bucle `StopPolicy::Quit` terminen sin deadlock.
    /// También termina si `WebHub::quit` ya fue puesto (p. ej. `drop` del
    /// `WebDriver`) sin que haya Ctrl+C: no queda un hilo colgado.
    pub fn spawn_shutdown_watcher(&self) -> thread::JoinHandle<()> {
        let hub = Arc::clone(&self.hub);
        thread::Builder::new()
            .name("onyx-serve-shutdown".into())
            .spawn(move || {
                while !SERVE_SHUTDOWN.load(Ordering::Acquire) && !hub.quit.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(5));
                }
                if SERVE_SHUTDOWN.load(Ordering::Acquire) {
                    hub.quit.store(true, Ordering::Release);
                    hub.state_cv.notify_all();
                    hub.input_cv.notify_all();
                    hub.graph_cv.notify_all();
                    hub.workspace_watch.notify_shutdown();
                }
            })
            .expect("failed to spawn serve shutdown watcher")
    }
}

impl Drop for WebDriver {
    fn drop(&mut self) {
        self.hub.quit.store(true, Ordering::Relaxed);
        self.hub.state_cv.notify_all();
        self.hub.input_cv.notify_all();
        // `SDD-12` Fase 2: despierta los hilos SSE del Glass-Box para que
        // vean `quit` y cierren sin esperar al keepalive.
        self.hub.graph_cv.notify_all();
        self.hub.workspace_watch.notify_shutdown();
    }
}

impl PlatformDriver for WebDriver {
    fn poll(&mut self, bus: &mut dyn EventBus) {
        if let Ok(mut guard) = self.hub.state.lock() {
            while let Some(ev) = guard.incoming_events.pop_front() {
                bus.push(ev);
            }
        }
    }

    fn present(&mut self, graph: &dyn GraphView, _surfaces: &[SurfaceBinding]) {
        if let Ok(mut inner) = self.inner.lock() {
            if let Ok(mut g) = self.hub.state.lock() {
                g.tick = g.tick.saturating_add(1);
            }
            inner.publish_snapshot(graph, true);
        }
        // `SDD-12` Fase 2: solo con suscriptor activo se proyecta el
        // Glass-Box (0 coste en reposo); sin suscriptor, ni caché ni
        // recorrido del grafo.
        if self.hub.graph_subscribers.load(Ordering::Acquire) > 0 {
            self.hub
                .graph_needs_snapshot
                .store(false, Ordering::Release);
            self.hub.publish_live_graph(graph);
        }
    }
}

impl WebRuntimeInner {
    fn active_session_label(&self) -> Option<String> {
        self.snapshot_store
            .as_ref()
            .and_then(|st| {
                let dir = st.current_dir();
                self.workspace_root
                    .as_deref()
                    .and_then(|ws| session_display_label(ws, &dir))
                    .or_else(|| dir.file_name().and_then(|n| n.to_str()).map(str::to_string))
            })
            .or_else(|| self.session_label.clone())
    }

    fn dispatch_queued_if_idle(&self, graph: &dyn GraphView) -> bool {
        let root_busy = is_root_agent_busy(graph, &self.vocab);
        if let Ok(mut guard) = self.hub.state.lock() {
            guard.root_busy = root_busy || guard.active_approval.is_some();
            if !guard.root_busy && guard.incoming_events.is_empty() {
                if let Some(next_prompt) = guard.queued_prompts.pop_front() {
                    guard
                        .incoming_events
                        .push_back(OnyxEvent::Ingress(IngressEvent::Command(next_prompt)));
                    return true;
                }
            }
        }
        false
    }

    /// Difunde solo el delta ligero `event: stream` (~0.5-4 KB) sin recorrer ni serializar
    /// todo el grafo EAV en cada token de streaming o pensamiento.
    fn publish_stream_preview(&self, graph: &dyn GraphView) {
        let preview = self.stream_preview.get().and_then(|sp| {
            let state = prop_text(graph, ConceptId(sp.agent), self.vocab.state);
            if state.as_deref() == Some("thinking")
                && (!sp.text.is_empty() || !sp.thought.is_empty())
            {
                Some(WebStreamPreview {
                    agent_id: sp.agent,
                    text: sp.text,
                    thought_chars: sp.thought.chars().count(),
                    thought: tail_utf8(&sp.thought, MAX_STREAM_THOUGHT_BYTES),
                })
            } else {
                None
            }
        });
        let Ok(json) = serde_json::to_string(&preview) else {
            return;
        };
        if let Ok(mut guard) = self.hub.state.lock() {
            if guard.stream_json != json {
                guard.stream_json = json;
                guard.stream_version = guard.stream_version.saturating_add(1);
                self.hub.state_cv.notify_all();
            }
        }
    }

    /// Drivers disponibles para `/spawn`: `"native"` + los ids de `[[external_drivers]]`
    /// resueltos en la policy cargada (`SDD-10` Fase 4). En un workspace **no confiado**
    /// no se expone ningún driver externo (defense in depth, alineado con `main.rs` y
    /// `subagent.rs`): `spawn_job` lo bloquearía igualmente en runtime.
    fn available_driver_ids(&self) -> Vec<String> {
        let mut ids = vec!["native".to_string()];
        if let Some(pol) = &self.policy {
            if pol.trust.config_trusted {
                ids.extend(pol.external_drivers().iter().map(|d| d.id.clone()));
            }
        }
        ids
    }

    fn publish_snapshot(&mut self, graph: &dyn GraphView, force_notify: bool) {
        let cur_session_tick = self.hub.session_tick.load(Ordering::Acquire);
        if let Some(ref ep) = self.restore_epoch {
            let epoch = ep.load(Ordering::Acquire);
            if epoch != self.last_restore_epoch {
                self.last_restore_epoch = epoch;
                self.last_ws_session_tick = Some(cur_session_tick);
                self.hub
                    .workspace_watch
                    .trigger(WsCause::Rewind, cur_session_tick);
            }
        }
        match self.last_ws_session_tick {
            None => {
                self.last_ws_session_tick = Some(cur_session_tick);
            }
            Some(prev) if prev != cur_session_tick => {
                self.last_ws_session_tick = Some(cur_session_tick);
                self.hub
                    .workspace_watch
                    .trigger(WsCause::Tick, cur_session_tick);
            }
            Some(_) => {}
        }

        let agents = collect_agents(graph, &self.vocab);
        let root_busy = is_root_agent_busy(graph, &self.vocab);

        // Evaluar aprobación pendiente (igual que TuiDriver: respeta policy + Scent-Heated Approval).
        let approvals = pending_approvals(graph, &self.vocab);
        let current_mode = self.mode_handle.get();
        let mut active_approval_snapshot: Option<WebApprovalSnapshot> = None;
        let mut active_approval_tuple: Option<(ConceptId, u64, String, String)> = None;

        for a in &approvals {
            let Some(p) = &a.pending_approval else {
                continue;
            };
            let mut merge_preview_diff: Option<String> = None;
            let impact_assessment = if p.tool == "subagent_merge" {
                let static_dec = self.policy.as_ref().map_or(PermissionDecision::Ask, |pol| {
                    pol.evaluate_permission_in_mode(current_mode, &p.tool, &p.args)
                });
                if static_dec == PermissionDecision::Deny {
                    continue;
                }
                let job_id = serde_json::from_str::<serde_json::Value>(&p.args)
                    .ok()
                    .and_then(|v| v.get("job_id").and_then(|j| j.as_str()).map(str::to_string));
                let preview = job_id.and_then(|jid| {
                    self.subagents
                        .as_ref()
                        .and_then(|h| h.preview_merge_for_request(&jid, a.agent.0, a.request).ok())
                });
                match preview {
                    // `SDD-10` Fase 4: misma decisión efectiva que `SubagentManagerDriver`
                    // (gobernanza → `Ask` obligatorio); si no es `Ask`, el driver auto-aprueba
                    // y el banner no debe mostrarse.
                    Some(MergePreviewState::Clean(ticket)) => {
                        if effective_merge_decision(static_dec, &ticket) != PermissionDecision::Ask
                        {
                            continue;
                        }
                        merge_preview_diff =
                            Some(truncate_web_diff_lines(&ticket.unified_diff, 120));
                        ticket.impact
                    }
                    Some(MergePreviewState::NoOp) => {
                        if static_dec != PermissionDecision::Ask {
                            continue;
                        }
                        None
                    }
                    Some(MergePreviewState::Conflict { .. }) => continue,
                    // `SDD-10` Fase 3: Control Plane → sin banner; `SubagentManagerDriver`
                    // niega la solicitud de plano (disco de `root` intacto).
                    Some(MergePreviewState::ControlPlaneDenied { .. }) => continue,
                    // `SDD-10` Fase 4: alineado con `CliApprovalDriver`: sin preview no hay
                    // banner; el driver auto-aprueba para que `subagent_merge` devuelva el
                    // error exacto a `root` (evita un banner que el driver no espera).
                    None => continue,
                }
            } else if let Some(tools) = &self.tools {
                let (decision, impact) =
                    tools.evaluate_permission_with_impact(current_mode, &p.tool, &p.args);
                if decision != PermissionDecision::Ask {
                    continue;
                }
                impact
            } else if let Some(policy) = &self.policy {
                if policy.evaluate_permission_in_mode(current_mode, &p.tool, &p.args)
                    != PermissionDecision::Ask
                {
                    continue;
                }
                None
            } else {
                None
            };

            let key = (a.agent, a.request);
            if self.cached_approval_key != Some(key) {
                self.cached_approval_diff = merge_preview_diff.or_else(|| {
                    self.workspace_root
                        .as_deref()
                        .and_then(|root| preview_tool_diff(root, &p.tool, &p.args, 120))
                });
                self.cached_approval_impact = impact_assessment;
                self.cached_approval_key = Some(key);
            }

            let agent_name = prop_text(graph, a.agent, self.vocab.name).unwrap_or_default();
            active_approval_tuple = Some((a.agent, a.request, p.tool.clone(), p.args.clone()));
            active_approval_snapshot = Some(WebApprovalSnapshot {
                agent_id: a.agent.0,
                agent_name,
                request: a.request,
                tool: p.tool.clone(),
                args: p.args.clone(),
                diff: self.cached_approval_diff.clone(),
                impact: self
                    .cached_approval_impact
                    .as_ref()
                    .map(|imp| WebImpactSnapshot {
                        summary_line: imp.summary_line.clone(),
                        hard_threshold_hit: imp.hard_threshold_hit,
                        max_heat_bp: imp.max_heat_bp,
                        callers: imp.callers,
                        hops: imp.hops,
                    }),
            });
            break;
        }
        if active_approval_snapshot.is_none() {
            self.cached_approval_key = None;
            self.cached_approval_diff = None;
            self.cached_approval_impact = None;
        }

        let plan = self
            .ws_vocab
            .as_ref()
            .and_then(|wv| graph_workspace_plan(graph, wv));
        let services = self
            .ws_vocab
            .as_ref()
            .and_then(|wv| graph_workspace_services(graph, wv))
            .or_else(|| self.sprout.as_ref().and_then(|s| s.render_panel_text()));

        let tel = self.telemetry.snapshot();
        let stream_preview = self.stream_preview.get().and_then(|sp| {
            let is_thinking = agents
                .iter()
                .any(|a| a.id == sp.agent && a.state == "thinking");
            if is_thinking && (!sp.text.is_empty() || !sp.thought.is_empty()) {
                Some(WebStreamPreview {
                    agent_id: sp.agent,
                    text: sp.text,
                    thought_chars: sp.thought.chars().count(),
                    thought: tail_utf8(&sp.thought, MAX_STREAM_THOUGHT_BYTES),
                })
            } else {
                None
            }
        });
        let stream_json_now =
            serde_json::to_string(&stream_preview).unwrap_or_else(|_| "null".to_string());
        let sandbox_badge = self
            .policy
            .as_ref()
            .map(|p| {
                let mech =
                    onyx_workspace::detect_process_limit_mechanism(&p.sandbox, self.native_driver);
                p.sandbox
                    .mode
                    .effective_badge_with_process_limit(self.native_driver, mech)
            })
            .unwrap_or_else(|| "workspace".to_string());
        let untrusted = self
            .policy
            .as_ref()
            .is_some_and(|p| !p.trust.is_fully_trusted());

        let Ok(mut guard) = self.hub.state.lock() else {
            return;
        };
        guard.active_approval = active_approval_tuple;
        guard.root_busy = root_busy || guard.active_approval.is_some();
        if guard.stream_json != stream_json_now {
            guard.stream_json = stream_json_now;
            guard.stream_version = guard.stream_version.saturating_add(1);
        }

        // Resolución de agente enfocado (sigue nuevos root agents sin dejar que subagentes roben foco).
        let latest_root = agents.iter().rfind(|a| a.is_root).map(|a| a.id);
        if latest_root.is_some() && latest_root != guard.last_known_root {
            guard.last_known_root = latest_root;
            guard.focused_agent_id = latest_root;
        } else if guard
            .focused_agent_id
            .is_none_or(|fid| !agents.iter().any(|a| a.id == fid))
        {
            guard.focused_agent_id = latest_root.or_else(|| agents.first().map(|a| a.id));
        }

        let subagents: Vec<WebSubagentSnapshot> = if let Some(ref handle) = self.subagents {
            handle
                .list_summaries()
                .into_iter()
                .map(|s| WebSubagentSnapshot {
                    job_id: s.job_id,
                    name: s.name,
                    driver: s.driver,
                    status: s.status.to_string(),
                    ok: s.ok,
                    spawn_tick: s.spawn_tick,
                    branch: s.branch_name,
                    goal: s.goal,
                    touched_files: s.touched_files,
                    summary: s.summary,
                })
                .collect()
        } else if let Some(wv) = &self.ws_vocab {
            graph_subagent_records(graph, wv)
                .into_iter()
                .map(|r| WebSubagentSnapshot {
                    job_id: r.job_id.clone(),
                    name: r.job_id,
                    driver: r.driver,
                    status: r.status,
                    ok: Some(r.ok),
                    spawn_tick: r.spawn_tick,
                    branch: r.branch,
                    goal: String::new(),
                    touched_files: r.touched_files,
                    summary: r.summary,
                })
                .collect()
        } else {
            Vec::new()
        };

        let next_version = guard.version.saturating_add(1);
        // `SDD-03` Fase 3/4: cabecera viva + selector en Web — el objetivo
        // LLM actual (id/perfil/provider/modelo/esfuerzo/perfiles
        // registrados) sale del handle (hot-swap en frontera de tick); sin
        // handle, el arranque estático y listas vacías (degrada al perfil CLI).
        let llm = self
            .llm_profile
            .as_ref()
            .map(|handle| handle.public_snapshot());
        let (
            llm_configured,
            profile_id,
            provider,
            model,
            effort,
            llm_api_base,
            llm_has_key,
            profiles,
            available_providers,
        ) = match llm.as_ref() {
            Some(s) => (
                s.configured,
                s.active_profile_id.clone(),
                s.provider.clone(),
                s.model.clone(),
                s.effort.clone(),
                s.api_base.clone(),
                s.has_api_key,
                s.profiles
                    .iter()
                    .map(|e| WebLlmProfileSnapshot {
                        id: e.id.clone(),
                        provider: e.provider.clone(),
                        model: e.model.clone(),
                        effort: e.effort.clone(),
                        api_base: e.api_base.clone(),
                        available: e.available,
                        unavailable_reason: e.unavailable_reason.clone(),
                    })
                    .collect(),
                s.available_providers.clone(),
            ),
            None => (
                true,
                String::from("default"),
                String::new(),
                self.model_name.clone(),
                self.reasoning_effort
                    .map(ReasoningEffort::as_str)
                    .unwrap_or("auto")
                    .to_string(),
                None,
                false,
                Vec::new(),
                Vec::new(),
            ),
        };
        // `SDD-07` Fase 4A: paridad TimeFreeze. `agents` ya proyecta el
        // `preview_graph(cursor)` (0 reconstrucción en JS); `pending_revert_files`
        // sale de `live_effects` (grafo vivo) y `bench_hint` es la sinergia
        // `SDD-05` §9.4 (solo con store de snapshots + objetivo LLM vivo).
        let time_debug_snap = self
            .time_debug
            .as_ref()
            .map(|td| web_time_debug_snapshot(td, time_debug_bench_hint(td, &provider, &model)));
        let verify_cmds: Vec<String> = self
            .policy
            .as_ref()
            .map(|p| p.verify.rules.iter().map(|r| r.command.clone()).collect())
            .unwrap_or_default();
        let last_run = agents
            .iter()
            .rfind(|a| a.is_root)
            .and_then(|root| compute_last_run(&root.memory, &verify_cmds, !untrusted));
        let llm_presets: Vec<WebLlmPreset> = crate::llm_catalog::presets()
            .iter()
            .map(|p| WebLlmPreset {
                id: p.id,
                label: p.label,
                provider: p.provider,
                api_base: p.api_base,
                default_model: p.default_model,
                env_hint: p.env_hint,
                requires_key: p.requires_key,
                list_models: p.list_models,
                notes: p.notes,
                available: crate::llm_catalog::preset_available(p),
            })
            .collect();
        let llm_remembered = llm
            .as_ref()
            .and_then(|s| s.remembered.clone())
            .or_else(|| {
                crate::llm_profile::load_remembered_llm()
                    .map(|r| crate::llm_profile::LlmRememberedPublic::from(&r))
            })
            .map(|r| WebLlmRemembered {
                profile_id: r.profile_id,
                provider: r.provider,
                model: r.model,
                effort: r.effort,
                api_base: r.api_base,
            });
        let snap = WebStateSnapshot {
            schema: "onyx.web.state.v1",
            version: next_version,
            tick: guard.tick,
            mode: current_mode.as_label().to_string(),
            sandbox_badge,
            untrusted,
            model,
            drivers: self.available_driver_ids(),
            effort,
            profile_id,
            provider,
            llm_configured,
            llm_api_base,
            llm_has_key,
            profiles,
            available_providers,
            llm_presets,
            llm_remembered,
            vault_label: self.active_session_label(),
            focused_agent_id: guard.focused_agent_id,
            agents,
            subagents,
            stream_preview,
            pending_approval: active_approval_snapshot,
            plan,
            services,
            telemetry: WebTelemetrySnapshot {
                context_fill_pct: tel.context_fill_pct,
                input_tokens: tel.cumulative.input_tokens,
                cached_tokens: tel.cumulative.cached_input_tokens,
                output_tokens: tel.cumulative.output_tokens,
                thinking_tokens: tel.cumulative.reasoning_tokens,
                estimated_cost_usd: tel.estimated_cost_usd,
            },
            queued_prompts: guard.queued_prompts.iter().cloned().collect(),
            time_debug: time_debug_snap,
            last_run,
        };

        if let Ok(json) = serde_json::to_string(&snap) {
            // Evitar emitir eventos SSE redundantes comparando contenido sin el campo `version`.
            let changed = force_notify
                || guard.version == 0
                || strip_version(&json) != strip_version(&guard.snapshot_json);
            if changed {
                guard.version = next_version;
                guard.snapshot_json = json;
                self.hub.state_cv.notify_all();
            }
        }
    }
}

/// `SDD-07` Fase 4A: proyección `TimeDebugState` → [`WebTimeDebugSnapshot`].
/// 0 I/O: solo atomics + `live_effects` (RAM).
fn web_time_debug_snapshot(
    td: &TimeDebugState,
    bench_hint: Option<String>,
) -> WebTimeDebugSnapshot {
    WebTimeDebugSnapshot {
        frozen: td.is_frozen(),
        cursor_tick: td.cursor(),
        present_tick: td.present(),
        available_ticks: td.available_ticks(),
        pending_revert_files: td.pending_revert_file_names(),
        bench_hint,
    }
}

/// `SDD-05` §9.4 (sinergia `SDD-07` Fase 4A): comando copiable para comparar
/// el modelo vivo contra un `bench` determinista desde el mismo cursor:
/// `openonyx bench --snapshot-dir <dir> --tick <cursor> --models <provider>:<model>`.
/// `None` si no hay store de snapshots (sin `--snapshot-dir`) o el objetivo
/// LLM no expone `provider`+`model` (el candidato vivo exige ambos).
fn time_debug_bench_hint(td: &TimeDebugState, provider: &str, model: &str) -> Option<String> {
    let dir = td.pack_store()?.current_dir();
    // El candidato vivo de `bench` exige `provider:model` con un provider real;
    // el parser del LLM es la fuente única de qué providers existen (el
    // fallback estático `default` no califica).
    if dir.as_os_str().is_empty() || LlmProvider::parse(provider).is_err() || model.is_empty() {
        return None;
    }
    Some(format!(
        "openonyx bench --snapshot-dir {} --tick {} --models {provider}:{model}",
        dir.display(),
        td.cursor()
    ))
}

fn strip_version(json: &str) -> &str {
    match json.find(",\"tick\":") {
        Some(idx) => &json[idx..],
        None => json,
    }
}

fn truncate_web_diff_lines(diff: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = diff.lines().collect();
    if lines.len() <= max_lines {
        diff.to_string()
    } else {
        let mut head = lines[..max_lines].join("\n");
        head.push_str(&format!("\n... (+{} more lines)", lines.len() - max_lines));
        head
    }
}

fn tail_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut start = s.len().saturating_sub(max_bytes);
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &s[start..])
}

fn prop_text(graph: &dyn GraphView, id: ConceptId, attr: onyx_soul_agents::Attr) -> Option<String> {
    match graph.get(id, attr) {
        Some(Value::Text(s)) => Some(s),
        _ => None,
    }
}

fn is_root_agent_busy(graph: &dyn GraphView, vocab: &Vocab) -> bool {
    let latest_root = graph
        .query(&[vocab.state])
        .into_iter()
        .filter(|id| graph.related(*id, vocab.rel_parent).is_empty())
        .last();
    latest_root.is_some_and(|id| {
        matches!(
            prop_text(graph, id, vocab.state).as_deref(),
            Some("thinking" | "acting" | "waiting_children" | "waiting_approval")
        )
    })
}

fn collect_agents(graph: &dyn GraphView, vocab: &Vocab) -> Vec<WebAgentSnapshot> {
    let mut ids = graph.query(&[vocab.state]);
    ids.sort_by_key(|c| c.0);
    ids.into_iter()
        .map(|id| {
            let name =
                prop_text(graph, id, vocab.name).unwrap_or_else(|| format!("agent-{}", id.0));
            let state = prop_text(graph, id, vocab.state).unwrap_or_default();
            let goal = prop_text(graph, id, vocab.goal).unwrap_or_default();
            let steps = match graph.get(id, vocab.steps) {
                Some(Value::Int(n)) => n,
                _ => 0,
            };
            let max_steps = match graph.get(id, vocab.max_steps) {
                Some(Value::Int(n)) => n,
                _ => 0,
            };
            let is_root = graph.related(id, vocab.rel_parent).is_empty();

            let mut mem_rows: Vec<(i64, i64, String, String)> = graph
                .related(id, vocab.rel_memory)
                .into_iter()
                .filter_map(|m| {
                    let seq = match graph.get(m, vocab.mem_seq) {
                        Some(Value::Int(n)) => n,
                        _ => return None,
                    };
                    let tick = match graph.get(m, vocab.mem_tick) {
                        Some(Value::Int(n)) => n,
                        _ => 0,
                    };
                    let kind = prop_text(graph, m, vocab.mem_kind).unwrap_or_default();
                    let text = prop_text(graph, m, vocab.mem_text).unwrap_or_default();
                    Some((seq, tick, kind, text))
                })
                .collect();
            mem_rows.sort_by_key(|(seq, _, _, _)| *seq);

            let mut memory: Vec<WebMemoryEntry> = mem_rows
                .into_iter()
                .map(|(seq, tick, kind, text)| WebMemoryEntry {
                    seq,
                    tick,
                    kind,
                    text,
                })
                .collect();
            if let Some(res) = prop_text(graph, id, vocab.result) {
                if !res.is_empty() && memory.last().map(|m| m.text.as_str()) != Some(res.as_str()) {
                    let next_seq = memory.last().map(|m| m.seq.saturating_add(1)).unwrap_or(1);
                    let last_tick = memory.last().map(|m| m.tick).unwrap_or(0);
                    memory.push(WebMemoryEntry {
                        seq: next_seq,
                        tick: last_tick,
                        kind: "say".to_string(),
                        text: res,
                    });
                }
            }

            WebAgentSnapshot {
                id: id.0,
                name,
                is_root,
                state,
                goal,
                steps,
                max_steps,
                memory,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Servidor HTTP/1.1 + SSE sobre `std::net::TcpListener` (0 `tokio`)
// ---------------------------------------------------------------------------

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
    /// Dirección del socket cliente (FIX-14: origen del rate limit de login
    /// cuando no hay proxy de confianza delante).
    peer: Option<std::net::IpAddr>,
}

/// Estado de una conexión aparcada (FIX-09), sonda con `peek` no bloqueante.
enum ParkedProbe {
    /// Hay datos en el buffer del kernel: toca crear el hilo que la atienda.
    Data,
    /// Sin datos todavía: sigue aparcada (0 hilos, solo un fd).
    Idle,
    /// El cliente cerró o el socket está roto: se descarta.
    Closed,
}

/// Sonda no destructiva (no consume bytes) si un socket no bloqueante tiene
/// datos pendientes de leer.
fn probe_stream(stream: &TcpStream) -> ParkedProbe {
    let mut one = [0u8; 1];
    match stream.peek(&mut one) {
        Ok(n) if n > 0 => ParkedProbe::Data,
        Ok(_) => ParkedProbe::Closed,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => ParkedProbe::Idle,
        Err(_) => ParkedProbe::Closed,
    }
}

fn accept_loop(listener: TcpListener, hub: Arc<WebHub>) {
    // `SDD-04` 4C-audit: `Acquire` emparejado con el `Release` del watcher
    // de apago (`spawn_shutdown_watcher`).
    //
    // FIX-09: una conexión que llega **sin datos pendientes** se aparca sin
    // crear hilo (300 sockets ociosos ocupan 0 hilos, no solo un fd y el
    // buffer del kernel). En cuanto el `peek` detecta datos, se promociona
    // a hilo normal (con tope `MAX_CONCURRENT_CONNECTIONS`).
    let mut parked: Vec<TcpStream> = Vec::new();
    while !hub.quit.load(Ordering::Acquire) {
        loop {
            match listener.accept() {
                Ok((stream, _addr)) => {
                    // FIX-09: en Unix el socket aceptado NO hereda O_NONBLOCK del
                    // listener (sí lo hereda en Windows/BSD): sin forzar el modo
                    // no bloqueante aquí, el `peek` de `probe_stream` sobre una
                    // conexión ociosa (sin datos pendientes) bloquearía el hilo
                    // de accept para siempre y el backlog de 128 se desbordaría
                    // (SYN descartados → `connect_timeout` en clientes legítimos).
                    let probe = if stream.set_nonblocking(true).is_ok() {
                        probe_stream(&stream)
                    } else {
                        ParkedProbe::Data
                    };
                    match probe {
                        ParkedProbe::Data => {
                            if stream.set_nonblocking(false).is_ok() {
                                spawn_connection(stream, &hub, &mut default_connection_spawner);
                            }
                        }
                        ParkedProbe::Idle => parked.push(stream),
                        ParkedProbe::Closed => {}
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    thread::sleep(Duration::from_millis(50));
                    break;
                }
            }
        }
        if !parked.is_empty() {
            let waiting = std::mem::take(&mut parked);
            for stream in waiting {
                match probe_stream(&stream) {
                    ParkedProbe::Data => {
                        if stream.set_nonblocking(false).is_ok() {
                            spawn_connection(stream, &hub, &mut default_connection_spawner);
                        }
                    }
                    ParkedProbe::Idle => parked.push(stream),
                    ParkedProbe::Closed => {}
                }
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// FIX-35: el spawner real. `thread::Builder::spawn` devuelve `Err` (EAGAIN por
/// RLIMIT_NPROC / TasksMax / pids.max) donde el `thread::spawn` antiguo hacía
/// pánico DENTRO del hilo de accept y lo mataba para siempre (el proceso
/// seguía vivo pero ya no aceptaba: caída permanente sin autenticar).
fn default_connection_spawner(
    stream: TcpStream,
    hub: Arc<WebHub>,
) -> io::Result<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("openonyx-conn".to_string())
        .spawn(move || {
            let _slot = ConnectionSlot(Arc::clone(&hub));
            let _ = handle_connection(stream, hub);
        })
}

/// FIX-09: slot RAII del contador de conexiones activas (lo libera al terminar
/// la conexión, por el camino que sea).
struct ConnectionSlot(Arc<WebHub>);

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        self.0.conn_active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// FIX-09/FIX-35: acepta UNA conexión. El exceso sobre `MAX_CONCURRENT_CONNECTIONS`
/// cierra la conexión con `503` sin crear hilo y SIN matar al aceptador; si el
/// `spawner` falla (EAGAIN), el stream se cierra igualmente y el aceptador
/// sigue vivo. El `spawner` se inyecta para poder probar el camino de fallo de
/// spawn de forma determinista (test unitario).
fn spawn_connection(
    mut stream: TcpStream,
    hub: &Arc<WebHub>,
    spawner: &mut impl FnMut(TcpStream, Arc<WebHub>) -> io::Result<thread::JoinHandle<()>>,
) {
    if hub.conn_active.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_CONNECTIONS {
        hub.conn_active.fetch_sub(1, Ordering::AcqRel);
        respond_capacity_exceeded(&mut stream);
        return;
    }
    // FIX-35: si el spawn falla, el stream (movido al closure) se cierra por el
    // drop del closure: el cliente recibe EOF y el aceptador **sigue vivo**
    // (antes, `thread::spawn` hacía pánico aquí y mataba el hilo de accept).
    if let Err(e) = spawner(stream, Arc::clone(hub)) {
        hub.conn_active.fetch_sub(1, Ordering::AcqRel);
        eprintln!(
            "openonyx serve: no se pudo crear el hilo de conexión ({e}); se cierra esa conexión"
        );
    }
}

fn respond_capacity_exceeded(stream: &mut TcpStream) {
    let _ = write_http_response(
        stream,
        503,
        "Service Unavailable",
        "text/plain; charset=utf-8",
        b"too many concurrent connections",
        &[],
    );
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn handle_connection(mut stream: TcpStream, hub: Arc<WebHub>) -> io::Result<()> {
    // En Windows (Winsock2) y BSD/macOS, los sockets aceptados heredan el modo no bloqueante
    // de `TcpListener::set_nonblocking(true)`. Sin desactivarlo aquí, `read_line()` falla al
    // instante con `WSAEWOULDBLOCK` antes de que lleguen los bytes HTTP del navegador.
    stream.set_nonblocking(false)?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    // FIX-09: presupuesto TOTAL por petición (slowloris: el timeout por read se
    // renueva con cada fragmento goteado; el deadline absoluto no).
    let deadline = Instant::now() + TOTAL_REQUEST_READ_DEADLINE;
    let peer_ip = stream.peer_addr().ok().map(|p| p.ip());
    let req = match read_http_request(stream.try_clone()?, peer_ip, deadline) {
        Ok(Some(req)) => req,
        Ok(None) => return Ok(()),
        // FIX-11/FIX-41: los errores de framing se contestan (400/408/413/431)
        // en vez de cerrar en silencio; el fallo de `read` del cuerpo (cuerpo
        // incompleto goteado) sigue cortando sin responder (no hay nada que
        // procesar y responder podría enmascarar el framing).
        Err(HttpReadError::Io(e)) => return Err(e),
        Err(other) => {
            let (status, reason) = match other {
                HttpReadError::LineTooLong => (431, "Request Header Fields Too Large"),
                HttpReadError::BodyTooLarge => (413, "Content Too Large"),
                HttpReadError::Deadline => (408, "Request Timeout"),
                HttpReadError::Malformed => (400, "Bad Request"),
                HttpReadError::Io(_) => unreachable!(),
            };
            let _ = write_json_error(&mut stream, status, reason, other.to_string().as_str(), &[]);
            let _ = stream.shutdown(std::net::Shutdown::Write);
            return Ok(());
        }
    };
    if let Some((sse, sse_extra)) = dispatch_http_request(&req, &hub, &mut stream)? {
        return match sse {
            SseStream::Chat => handle_sse_stream(stream, hub, &sse_extra),
            SseStream::Graph => handle_graph_sse(stream, hub, &sse_extra),
        };
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}

/// Variante de stream SSE autenticado que devuelve `dispatch_http_request`.
enum SseStream {
    /// `GET /api/v1/events` (estado de sesión existente).
    Chat,
    /// `GET /api/v1/graph/events` (`SDD-12` Fase 2).
    Graph,
}

/// Resultado de `dispatch_http_request` (y de los handlers de ruta que
/// comparten su firma): `Some` solo para streams SSE autenticados.
type DispatchResult = io::Result<Option<(SseStream, Vec<(&'static str, String)>)>>;

/// Despacha una petición HTTP/1.1 sobre cualquier `Write` (socket real o buffer en memoria en tests).
/// Devuelve `Ok(Some((stream, extra_headers)))` cuando la ruta es un stream
/// SSE autenticado (`/api/v1/events` o `/api/v1/graph/events`).
fn dispatch_http_request<W: Write>(
    req: &HttpRequest,
    hub: &Arc<WebHub>,
    out: &mut W,
) -> DispatchResult {
    // FIX-17: con lista de hosts permitidos (`--allowed-hosts`), un `Host`
    // ajeno (o ausente) se rechaza con 421. Comparación exacta en minúsculas;
    // el `Host` del cliente NUNCA se usa para generar URLs ni cookies.
    if let Some(allowed) = &hub.allowed_hosts {
        let host = req
            .headers
            .get("host")
            .map(|h| h.trim().trim_end_matches('/').to_ascii_lowercase());
        if !host.is_some_and(|h| allowed.contains(&h)) {
            write_json_error(out, 421, "Misdirected Request", "Host not allowed", &[])?;
            return Ok(None);
        }
    }

    let cors_header = resolve_cors_origin(req, hub.cors_origin.as_deref());

    // FIX-36: en modo expuesto (bind no loopback o `--behind-tls`) toda
    // respuesta lleva HSTS. No depende de la cabecera del proxy.
    let mut base_extra: Vec<(&'static str, String)> = Vec::new();
    if hub.secure_mode {
        base_extra.push(("Strict-Transport-Security", HSTS_VALUE.to_string()));
    }
    if let Some(orig) = cors_header.clone() {
        base_extra.push(("Access-Control-Allow-Origin", orig));
        base_extra.push(("Access-Control-Allow-Credentials", "true".to_string()));
    }

    // Preflight CORS (`OPTIONS`)
    if req.method == "OPTIONS" {
        let mut extra = vec![
            ("Allow", "GET, POST, OPTIONS".to_string()),
            (
                "Access-Control-Allow-Methods",
                "GET, POST, OPTIONS".to_string(),
            ),
            (
                "Access-Control-Allow-Headers",
                "Content-Type, Authorization".to_string(),
            ),
        ];
        if let Some(orig) = cors_header {
            extra.push(("Access-Control-Allow-Origin", orig));
            extra.push(("Access-Control-Allow-Credentials", "true".to_string()));
        }
        write_http_response(
            out,
            204,
            "No Content",
            "text/plain; charset=utf-8",
            b"",
            &extra,
        )?;
        return Ok(None);
    }

    // Assets estáticos PWA (sin datos sensibles de sesión).
    // `FIX-13`: `HEAD` responde como `GET` con cuerpo vacío (mismas cabeceras y
    // `Content-Length` real, RFC 9110 §15.4.12), sin autenticar.
    if req.method == "GET" || req.method == "HEAD" {
        let is_head = req.method == "HEAD";
        match req.path.as_str() {
            "/" | "/index.html" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    ASSET_INDEX_HTML.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/styles.css" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "text/css; charset=utf-8",
                    ASSET_STYLES_CSS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/app.js" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    ASSET_APP_JS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/workspace-panel.js" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    ASSET_WORKSPACE_PANEL_JS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            // SDD-12 Fase 3: visor Glass-Box aislado (misma CSP estricta de `/`).
            "/graph" | "/graph.html" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    ASSET_GRAPH_HTML.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/graph-layout.js" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    ASSET_GRAPH_LAYOUT_JS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/graph-classic.js" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    ASSET_GRAPH_CLASSIC_JS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/graph.js" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/javascript; charset=utf-8",
                    ASSET_GRAPH_JS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/graph.css" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "text/css; charset=utf-8",
                    ASSET_GRAPH_CSS.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/manifest.webmanifest" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/manifest+json; charset=utf-8",
                    ASSET_MANIFEST.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/icon.svg" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "image/svg+xml; charset=utf-8",
                    ASSET_ICON_SVG.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/logo.jpg" => {
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "image/jpeg",
                    ASSET_LOGO_JPG,
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/favicon.ico" => {
                write_public_asset_response(
                    out,
                    is_head,
                    204,
                    "No Content",
                    "image/x-icon",
                    b"",
                    &base_extra,
                )?;
                return Ok(None);
            }
            "/api/v1/health" => {
                // `FIX-19`: la ruta pública NO expone la versión del paquete
                // (fingerprinting en VPS): solo `status` para el liveness check.
                let body = serde_json::json!({
                    "status": "ok",
                    "auth_required": true,
                })
                .to_string();
                write_public_asset_response(
                    out,
                    is_head,
                    200,
                    "OK",
                    "application/json; charset=utf-8",
                    body.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }
            _ => {}
        }
    }

    // `FIX-13`: método no permitido en una ruta pública conocida → 405 + `Allow`
    // (antes caía en 404 o en la guarda CSRF sin explicación).
    if !matches!(req.method.as_str(), "GET" | "HEAD" | "OPTIONS")
        && is_public_route(req.path.as_str())
    {
        let mut extra = vec![("Allow", "GET, HEAD, OPTIONS".to_string())];
        extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
        write_http_response(
            out,
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"",
            &extra,
        )?;
        return Ok(None);
    }

    // Guardas CSRF/auth de los `POST` mutantes (antes de auth per modern-web-guidance `security`):
    // - FIX-37: si la petición trae `Authorization: Bearer`, o se valida o se responde
    //   401. No hay fallback silencioso a la cookie (antes, CUALQUIER Bearer presente
    //   desactivaba la guarda Sec-Fetch-Site y la cookie autentica).
    // - FIX-94: sin `Sec-Fetch-Site`, la guarda mira `Origin`: un Origin ajeno al
    //   propio host ni al `--cors-origin` configurado se rechaza (antes solo se
    //   mitigaba con SameSite=Lax).
    // - FIX-42: un POST autenticado por cookie exige `Content-Type: application/json`
    //   (415): un formulario HTML cross-site `enctype="text/plain"` sin Fetch
    //   Metadata no puede ejecutar comandos.
    if req.method == "POST" {
        // FIX-37: Bearer trivalente: presente pero inválido → 401, sin fallback a
        // cookie. (El bug original: la guarda miraba si HABÍA Bearer, no si era
        // válido, y la cookie auténtica saltaba la guarda cross-site.)
        let bearer_valid = match extract_bearer_token(req) {
            Some(b) if hub.verify_api_key(b) => true,
            Some(_) => {
                write_json_error(out, 401, "Unauthorized", "invalid API key", &base_extra)?;
                return Ok(None);
            }
            None => false,
        };
        let cookie_auth = extract_session_cookie(req).is_some();
        if !enforce_fetch_metadata_and_origin(
            req,
            hub,
            bearer_valid,
            cookie_auth,
            cors_header.as_ref(),
            &base_extra,
            out,
        )? {
            return Ok(None);
        }
        if cookie_auth {
            // FIX-42: un POST autenticado por cookie exige
            // `Content-Type: application/json` (un formulario HTML cross-site
            // `enctype="text/plain"` sin Fetch Metadata no puede ejecutar
            // comandos).
            if !content_type_is_json(req) {
                write_json_error(
                    out,
                    415,
                    "Unsupported Media Type",
                    "API POST requires Content-Type: application/json",
                    &base_extra,
                )?;
                return Ok(None);
            }
        }
    }

    // Autenticación login / logout
    if req.method == "POST" && req.path == "/api/v1/auth/login" {
        // FIX-14: rate limit deslizante por origen + global ANTES de comprobar
        // la clave (un 429 inmediato no debe multiplicar el coste de blake3).
        // Detrás de proxy (`secure_mode`) se usa el último hop de
        // `X-Forwarded-For` (el que añade el proxy, nunca a ciegas); sin proxy,
        // la dirección del socket.
        let source_ip = resolve_login_source_ip(req, hub.secure_mode);
        let mut retry_after: Option<u64> = None;
        {
            let mut rl = hub.login_rate.lock().unwrap();
            if let Some(wait) = rl.limited_for(&source_ip, Instant::now()) {
                retry_after = Some(wait);
            }
        }
        if let Some(wait) = retry_after {
            let mut extra = base_extra.clone();
            extra.push(("Retry-After", wait.to_string()));
            write_json_error(
                out,
                429,
                "Too Many Requests",
                "too many failed login attempts, retry later",
                &extra,
            )?;
            return Ok(None);
        }

        #[derive(Deserialize)]
        struct LoginBody {
            api_key: String,
        }
        let parsed: LoginBody = match serde_json::from_slice(&req.body) {
            Ok(b) => b,
            Err(_) => {
                write_json_error(
                    out,
                    400,
                    "Bad Request",
                    "expected JSON `{ \"api_key\": \"...\" }`",
                    &base_extra,
                )?;
                return Ok(None);
            }
        };
        if !hub.verify_api_key(parsed.api_key.trim()) {
            hub.login_rate
                .lock()
                .unwrap()
                .record_failure(source_ip, Instant::now());
            write_json_error(out, 401, "Unauthorized", "invalid API key", &base_extra)?;
            return Ok(None);
        }

        // FIX-10: cada login emite un token de sesión NUEVO y aleatorio.
        let token = match hub.create_session() {
            Ok(t) => t,
            Err(msg) => {
                write_json_error(out, 503, "Service Unavailable", &msg, &base_extra)?;
                return Ok(None);
            }
        };
        // FIX-16/FIX-36: el modo seguro es explícito (`secure_mode`: bind no
        // loopback o `--behind-tls`). La cabecera `X-Forwarded-Proto` del
        // cliente NO se mira: un cliente directo ya no puede forzar (o
        // desforzar) el modo HTTPS.
        let cookie = if hub.secure_mode {
            format!(
                "__Host-onyx_session={}; HttpOnly; SameSite=Lax; Secure; Path=/",
                token
            )
        } else {
            format!("onyx_session={}; HttpOnly; SameSite=Lax; Path=/", token)
        };
        base_extra.push(("Set-Cookie", cookie));
        write_http_response(
            out,
            200,
            "OK",
            "application/json; charset=utf-8",
            br#"{"ok":true}"#,
            &base_extra,
        )?;
        return Ok(None);
    }

    if req.method == "POST" && req.path == "/api/v1/auth/logout" {
        // FIX-10: el logout revoca la sesión EN EL SERVIDOR (antes solo caducaba
        // la cookie en el cliente: una cookie copiada antes del logout seguía
        // autenticando hasta reiniciar el proceso).
        if let Some(cookie) = extract_session_cookie(req) {
            let _ = hub.revoke_session(cookie);
        }
        base_extra.push((
            "Set-Cookie",
            "onyx_session=; Max-Age=0; HttpOnly; SameSite=Lax; Path=/".to_string(),
        ));
        base_extra.push((
            "Set-Cookie",
            "__Host-onyx_session=; Max-Age=0; HttpOnly; SameSite=Lax; Secure; Path=/".to_string(),
        ));
        base_extra.push((
            "Clear-Site-Data",
            "\"cookies\", \"storage\", \"cache\"".to_string(),
        ));
        write_http_response(
            out,
            200,
            "OK",
            "application/json; charset=utf-8",
            br#"{"ok":true}"#,
            &base_extra,
        )?;
        return Ok(None);
    }

    // A partir de aquí, todas las rutas `/api/v1/...` exigen autenticación válida (Bearer o cookie).
    // FIX-37: un `Authorization: Bearer` presente pero inválido da 401 directo,
    // sin fallback a la cookie (antes podía enmascarar o saltarse la cookie).
    match check_auth(req, hub) {
        AuthCheck::Authenticated => {}
        AuthCheck::InvalidBearer => {
            base_extra.push(("WWW-Authenticate", "Bearer realm=\"openOnyx\"".to_string()));
            write_json_error(out, 401, "Unauthorized", "invalid API key", &base_extra)?;
            return Ok(None);
        }
        AuthCheck::Anonymous => {
            base_extra.push(("WWW-Authenticate", "Bearer realm=\"openOnyx\"".to_string()));
            write_json_error(
                out,
                401,
                "Unauthorized",
                "authentication required",
                &base_extra,
            )?;
            return Ok(None);
        }
    }

    // D-6: Fetch Metadata + Origin guard únicamente en `GET /api/v1/workspace/*`
    // (tras validar autenticación; los GET existentes como `/api/v1/state` no cambian).
    if req.method == "GET" && req.path.starts_with("/api/v1/workspace/") {
        let bearer_valid = extract_bearer_token(req).is_some();
        let cookie_auth = !bearer_valid && extract_session_cookie(req).is_some();
        if !enforce_fetch_metadata_and_origin(
            req,
            hub,
            bearer_valid,
            cookie_auth,
            cors_header.as_ref(),
            &base_extra,
            out,
        )? {
            return Ok(None);
        }
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/workspace/status") => {
            if let Some(raw_tick) = parse_query_param(&req.query, "tick") {
                let Ok(requested_tick) = raw_tick.parse::<u64>() else {
                    write_json_error(out, 400, "Bad Request", "bad_tick", &base_extra)?;
                    return Ok(None);
                };
                let td = hub.time_debug.lock().ok().and_then(|g| g.as_ref().cloned());
                let Some(td) = td else {
                    let body = serialize_tick_unavailable(
                        hub.workspace_watch.boot(),
                        requested_tick,
                        "tick_unavailable",
                    );
                    write_http_response(
                        out,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                        &base_extra,
                    )?;
                    return Ok(None);
                };
                match resolve_tick_view(&td.live_effects_snapshot(), requested_tick, td.present()) {
                    TickResolution::Live => {
                        // Fall through to live view when N >= present and no later checkpoint exists.
                    }
                    TickResolution::Unavailable(reason) => {
                        let body = serialize_tick_unavailable(
                            hub.workspace_watch.boot(),
                            requested_tick,
                            reason,
                        );
                        write_http_response(
                            out,
                            200,
                            "OK",
                            "application/json; charset=utf-8",
                            body.as_bytes(),
                            &base_extra,
                        )?;
                        return Ok(None);
                    }
                    TickResolution::Resolved(ws_view) => {
                        let status_res = match resolve_or_compute_tick_status(hub, &ws_view) {
                            Ok(s) => s,
                            Err(()) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(out, 503, "Service Unavailable", "busy", &extra)?;
                                return Ok(None);
                            }
                        };
                        let body = serialize_tick_status(
                            hub.workspace_watch.boot(),
                            &ws_view,
                            &status_res,
                        );
                        write_http_response(
                            out,
                            200,
                            "OK",
                            "application/json; charset=utf-8",
                            body.as_bytes(),
                            &base_extra,
                        )?;
                        return Ok(None);
                    }
                }
            }

            let want_fresh = parse_query_param(&req.query, "fresh").as_deref() == Some("1");
            let wait = Duration::from_millis(WS_FRESH_WAIT_MS);
            let snap = if want_fresh {
                hub.workspace_watch.fresh(wait)
            } else {
                hub.workspace_watch.initial_or_current(wait)
            };
            let body = match snap {
                Some(s) => s.json.clone(),
                None => {
                    let reason = if hub.workspace_root.is_none() {
                        "no_workspace"
                    } else {
                        "git_error"
                    };
                    serialize_live_status(
                        hub.workspace_watch.boot(),
                        0,
                        &StatusResult::unavailable(reason),
                    )
                }
            };
            write_http_response(
                out,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &base_extra,
            )?;
            Ok(None)
        }
        ("GET", "/api/v1/workspace/diff") => {
            let Some(path) = parse_query_param(&req.query, "path") else {
                write_json_error(out, 400, "Bad Request", "bad_path", &base_extra)?;
                return Ok(None);
            };
            if validate_rel_path(&path).is_err() {
                write_json_error(out, 400, "Bad Request", "bad_path", &base_extra)?;
                return Ok(None);
            }

            // Past-tick diff (`?tick=N`): ignores `rev` and uses the tick view's own members.
            if let Some(raw_tick) = parse_query_param(&req.query, "tick") {
                let Ok(requested_tick) = raw_tick.parse::<u64>() else {
                    write_json_error(out, 400, "Bad Request", "bad_tick", &base_extra)?;
                    return Ok(None);
                };
                let td = hub.time_debug.lock().ok().and_then(|g| g.as_ref().cloned());
                let Some(td) = td else {
                    write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                    return Ok(None);
                };
                match resolve_tick_view(&td.live_effects_snapshot(), requested_tick, td.present()) {
                    TickResolution::Unavailable(_) => {
                        write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                        return Ok(None);
                    }
                    TickResolution::Live => {
                        let wait = Duration::from_millis(WS_FRESH_WAIT_MS);
                        let Some(snap) = hub.workspace_watch.initial_or_current(wait) else {
                            write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                            return Ok(None);
                        };
                        if !snap.result.available
                            || !snap.result.files.iter().any(|f| f.path == path)
                        {
                            write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                            return Ok(None);
                        }
                        let Some(ref root) = hub.workspace_root else {
                            write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                            return Ok(None);
                        };
                        let _git_guard = match hub.workspace_watch.git_lock().try_lock() {
                            Ok(g) => g,
                            Err(std::sync::TryLockError::WouldBlock) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(out, 503, "Service Unavailable", "busy", &extra)?;
                                return Ok(None);
                            }
                            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                        };
                        let runner = GitRunner::new(root.clone());
                        match compute_diff(
                            &runner,
                            hub.policy.as_ref(),
                            &WsView::Live,
                            &snap.result,
                            &path,
                        ) {
                            Ok(diff_res) => {
                                let body = serialize_live_diff(&snap.boot, snap.rev, &diff_res);
                                write_http_response(
                                    out,
                                    200,
                                    "OK",
                                    "application/json; charset=utf-8",
                                    body.as_bytes(),
                                    &base_extra,
                                )?;
                            }
                            Err(DiffError::BadPath) => {
                                write_json_error(out, 400, "Bad Request", "bad_path", &base_extra)?;
                            }
                            Err(DiffError::NotChanged) => {
                                write_json_error(
                                    out,
                                    404,
                                    "Not Found",
                                    "not_changed",
                                    &base_extra,
                                )?;
                            }
                            Err(DiffError::Git(_)) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(
                                    out,
                                    503,
                                    "Service Unavailable",
                                    "git_error",
                                    &extra,
                                )?;
                            }
                        }
                        return Ok(None);
                    }
                    TickResolution::Resolved(ws_view) => {
                        let members = match resolve_or_compute_tick_status(hub, &ws_view) {
                            Ok(s) => s,
                            Err(()) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(out, 503, "Service Unavailable", "busy", &extra)?;
                                return Ok(None);
                            }
                        };
                        if !members.available || !members.files.iter().any(|f| f.path == path) {
                            write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                            return Ok(None);
                        }
                        let Some(ref root) = hub.workspace_root else {
                            write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                            return Ok(None);
                        };
                        let _git_guard = match hub.workspace_watch.git_lock().try_lock() {
                            Ok(g) => g,
                            Err(std::sync::TryLockError::WouldBlock) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(out, 503, "Service Unavailable", "busy", &extra)?;
                                return Ok(None);
                            }
                            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                        };
                        let runner = GitRunner::new(root.clone());
                        match compute_diff(&runner, hub.policy.as_ref(), &ws_view, &members, &path)
                        {
                            Ok(diff_res) => {
                                let body = serialize_tick_diff(
                                    hub.workspace_watch.boot(),
                                    &ws_view,
                                    &diff_res,
                                );
                                write_http_response(
                                    out,
                                    200,
                                    "OK",
                                    "application/json; charset=utf-8",
                                    body.as_bytes(),
                                    &base_extra,
                                )?;
                            }
                            Err(DiffError::BadPath) => {
                                write_json_error(out, 400, "Bad Request", "bad_path", &base_extra)?;
                            }
                            Err(DiffError::NotChanged) => {
                                write_json_error(
                                    out,
                                    404,
                                    "Not Found",
                                    "not_changed",
                                    &base_extra,
                                )?;
                            }
                            Err(DiffError::Git(_)) => {
                                let mut extra = vec![("Retry-After", "1".to_string())];
                                extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                                write_json_error(
                                    out,
                                    503,
                                    "Service Unavailable",
                                    "git_error",
                                    &extra,
                                )?;
                            }
                        }
                        return Ok(None);
                    }
                }
            }

            let Some(req_rev) =
                parse_query_param(&req.query, "rev").and_then(|v| v.parse::<u64>().ok())
            else {
                write_json_error(out, 400, "Bad Request", "bad_rev", &base_extra)?;
                return Ok(None);
            };

            let snap = hub.workspace_watch.current();
            let Some(snap) = snap else {
                let body = serde_json::json!({
                    "schema": "onyx.web.workspace.v1",
                    "error": "stale",
                    "boot": hub.workspace_watch.boot(),
                    "rev": 0,
                })
                .to_string();
                write_http_response(
                    out,
                    409,
                    "Conflict",
                    "application/json; charset=utf-8",
                    body.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            };
            if snap.rev != req_rev {
                let body = serde_json::json!({
                    "schema": "onyx.web.workspace.v1",
                    "error": "stale",
                    "boot": snap.boot,
                    "rev": snap.rev,
                })
                .to_string();
                write_http_response(
                    out,
                    409,
                    "Conflict",
                    "application/json; charset=utf-8",
                    body.as_bytes(),
                    &base_extra,
                )?;
                return Ok(None);
            }

            if !snap.result.available || !snap.result.files.iter().any(|f| f.path == path) {
                write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                return Ok(None);
            }

            let Some(ref root) = hub.workspace_root else {
                write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                return Ok(None);
            };

            let _git_guard = match hub.workspace_watch.git_lock().try_lock() {
                Ok(g) => g,
                Err(std::sync::TryLockError::WouldBlock) => {
                    let mut extra = vec![("Retry-After", "1".to_string())];
                    extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                    write_json_error(out, 503, "Service Unavailable", "busy", &extra)?;
                    return Ok(None);
                }
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            };

            let runner = GitRunner::new(root.clone());
            match compute_diff(
                &runner,
                hub.policy.as_ref(),
                &WsView::Live,
                &snap.result,
                &path,
            ) {
                Ok(diff_res) => {
                    let body = serialize_live_diff(&snap.boot, snap.rev, &diff_res);
                    write_http_response(
                        out,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                        &base_extra,
                    )?;
                }
                Err(DiffError::BadPath) => {
                    write_json_error(out, 400, "Bad Request", "bad_path", &base_extra)?;
                }
                Err(DiffError::NotChanged) => {
                    write_json_error(out, 404, "Not Found", "not_changed", &base_extra)?;
                }
                Err(DiffError::Git(_)) => {
                    let mut extra = vec![("Retry-After", "1".to_string())];
                    extra.extend(base_extra.iter().map(|(k, v)| (*k, v.clone())));
                    write_json_error(out, 503, "Service Unavailable", "git_error", &extra)?;
                }
            }
            Ok(None)
        }
        ("GET", "/api/v1/state") => {
            let body = hub
                .state
                .lock()
                .map(|g| g.snapshot_json.clone())
                .unwrap_or_else(|_| "{}".to_string());
            write_http_response(
                out,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &base_extra,
            )?;
            Ok(None)
        }
        ("GET", "/api/v1/events") => Ok(Some((SseStream::Chat, base_extra))),
        // `SDD-12` Fase 2: Glass-Box Graph (todas las rutas pasan por el
        // bloque de autenticación anterior; 0 endpoints de escritura).
        ("GET", "/api/v1/graph/events") => Ok(Some((SseStream::Graph, base_extra))),
        ("GET", "/api/v1/graph/milestones") => graph_milestones_response(hub, out, &base_extra),
        ("GET", p) if p.starts_with("/api/v1/graph/concept/") => {
            graph_concept_response(hub, out, p, &req.query, &base_extra)
        }
        ("GET", p) if p.starts_with("/api/v1/graph/tick/") => {
            graph_tick_response(hub, out, p, &base_extra)
        }
        ("GET", "/api/v1/files") => {
            let query = parse_query_param(&req.query, "q").unwrap_or_default();
            let files = hub.search_files(&query);
            let body = serde_json::json!({ "files": files }).to_string();
            write_http_response(
                out,
                200,
                "OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &base_extra,
            )?;
            Ok(None)
        }
        ("POST", "/api/v1/command") => {
            #[derive(Deserialize)]
            struct CommandBody {
                command: String,
            }
            let parsed: CommandBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(_) => {
                    write_json_error(
                        out,
                        400,
                        "Bad Request",
                        "expected JSON `{ \"command\": \"...\" }`",
                        &base_extra,
                    )?;
                    return Ok(None);
                }
            };
            match hub.push_web_command(&parsed.command) {
                Ok(()) => write_http_response(
                    out,
                    200,
                    "OK",
                    "application/json; charset=utf-8",
                    br#"{"ok":true}"#,
                    &base_extra,
                )?,
                Err(WebCommandRejection::BadRequest(msg)) => {
                    write_json_error(out, 400, "Bad Request", &msg, &base_extra)?
                }
                // `SDD-07` Fase 4A: prompt plano bajo TimeFreeze → 409 (no se
                // encola al bus); `/…` y `!…` pasan normal.
                Err(WebCommandRejection::TimeFrozen(msg)) => {
                    write_json_error(out, 409, "Conflict", &msg, &base_extra)?
                }
            }
            Ok(None)
        }
        ("POST", "/api/v1/time/scrub") => {
            // `SDD-07` Fase 4A: el único endpoint efímero del Time Debugger.
            // 100% efímero: opera solo sobre `TimeDebugState` (0 escritura en
            // `ONYXTR2`, 0 avance de ticks) y levanta `time_scrub_dirty` +
            // `input_cv` para el push SSE inmediato de `pump_idle`.
            match hub.apply_time_scrub(&req.body) {
                Ok(snapshot) => {
                    let body =
                        serde_json::json!({ "ok": true, "time_debug": snapshot }).to_string();
                    write_http_response(
                        out,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                        &base_extra,
                    )?
                }
                Err(msg) => write_json_error(out, 400, "Bad Request", &msg, &base_extra)?,
            }
            Ok(None)
        }
        ("POST", "/api/v1/approval") => {
            #[derive(Deserialize)]
            struct ApprovalBody {
                agent_id: u64,
                request: u64,
                approve: bool,
                #[serde(default)]
                reason: String,
            }
            let parsed: ApprovalBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(_) => {
                    write_json_error(
                        out,
                        400,
                        "Bad Request",
                        "expected JSON `{ \"agent_id\", \"request\", \"approve\" }`",
                        &base_extra,
                    )?;
                    return Ok(None);
                }
            };
            match hub.push_web_approval(
                parsed.agent_id,
                parsed.request,
                parsed.approve,
                &parsed.reason,
            ) {
                Ok(()) => write_http_response(
                    out,
                    200,
                    "OK",
                    "application/json; charset=utf-8",
                    br#"{"ok":true}"#,
                    &base_extra,
                )?,
                Err(msg) => write_json_error(out, 409, "Conflict", &msg, &base_extra)?,
            }
            Ok(None)
        }
        ("POST", "/api/v1/focus") => {
            #[derive(Deserialize)]
            struct FocusBody {
                agent_id: u64,
            }
            let parsed: FocusBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(_) => {
                    write_json_error(
                        out,
                        400,
                        "Bad Request",
                        "expected JSON `{ \"agent_id\": <n> }`",
                        &base_extra,
                    )?;
                    return Ok(None);
                }
            };
            // `FIX-21`: `ok: true` solo con efecto real; id inexistente → 404.
            match hub.set_focused_agent(parsed.agent_id) {
                Ok(()) => write_http_response(
                    out,
                    200,
                    "OK",
                    "application/json; charset=utf-8",
                    br#"{"ok":true}"#,
                    &base_extra,
                )?,
                Err(msg) => write_json_error(out, 404, "Not Found", &msg, &base_extra)?,
            }
            Ok(None)
        }
        ("POST", "/api/v1/queue/clear") => {
            let _ = hub.clear_queue();
            write_http_response(
                out,
                200,
                "OK",
                "application/json; charset=utf-8",
                br#"{"ok":true}"#,
                &base_extra,
            )?;
            Ok(None)
        }
        ("POST", "/api/v1/llm/config") => {
            #[derive(Deserialize)]
            struct LlmConfigRequest {
                action: String,
                #[serde(default)]
                profile_id: Option<String>,
                #[serde(default)]
                provider: Option<String>,
                #[serde(default)]
                model: Option<String>,
                #[serde(default)]
                effort: Option<String>,
                #[serde(default)]
                api_base: Option<String>,
                /// RAM-only session credential; NEVER written to disk, logs,
                /// ticks, snapshots, or returned in any HTTP response.
                #[serde(default)]
                api_key: Option<String>,
                /// Optional environment variable NAME for saved profiles.
                #[serde(default)]
                api_key_env: Option<String>,
                #[serde(default)]
                allow_custom_auth_host: bool,
            }
            let parsed: LlmConfigRequest = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(_) => {
                    write_json_error(
                        out,
                        400,
                        "Bad Request",
                        "invalid JSON body for /api/v1/llm/config",
                        &base_extra,
                    )?;
                    return Ok(None);
                }
            };
            let handle = hub.llm_profile.lock().ok().and_then(|g| g.clone());
            let Some(handle) = handle else {
                write_json_error(
                    out,
                    503,
                    "Service Unavailable",
                    "LLM profile manager is not attached to this session",
                    &base_extra,
                )?;
                return Ok(None);
            };
            let update_telemetry = |target: &crate::llm_profile::ResolvedLlmTarget| {
                if let Ok(g) = hub.telemetry.lock() {
                    if let Some(tel) = g.as_ref() {
                        tel.set_active_model_with_limits(
                            &target.model,
                            target.is_local_endpoint,
                            target.context_tokens,
                            target.pricing,
                        );
                    }
                }
            };

            let result: Result<serde_json::Value, String> = match parsed.action.trim() {
                "list_models" => {
                    let raw_prov = parsed.provider.as_deref().unwrap_or("");
                    match LlmProvider::parse(raw_prov) {
                        Err(e) => Err(e),
                        Ok(provider) => {
                            let api_key = parsed
                                .api_key
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .or_else(|| {
                                    parsed
                                        .api_key_env
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .and_then(|name| std::env::var(name).ok())
                                        .filter(|k| !k.trim().is_empty())
                                });
                            crate::llm_catalog::list_models(
                                provider,
                                parsed.api_base.as_deref(),
                                api_key.as_deref(),
                                parsed.allow_custom_auth_host,
                            )
                            .map(|models| serde_json::json!({ "ok": true, "models": models }))
                        }
                    }
                }
                "select_profile" => {
                    let id = parsed.profile_id.as_deref().unwrap_or("").trim();
                    if id.is_empty() {
                        Err("`profile_id` is required".to_string())
                    } else {
                        handle.switch_profile(id).map(|t| {
                            update_telemetry(&t);
                            serde_json::json!({
                                "ok": true,
                                "configured": true,
                                "profile_id": t.profile_id,
                                "provider": t.provider.as_str(),
                                "model": t.model,
                            })
                        })
                    }
                }
                "configure" => {
                    let raw_prov = parsed.provider.as_deref().unwrap_or("");
                    let provider = LlmProvider::parse(raw_prov);
                    let effort = match parsed
                        .effort
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
                    {
                        Some(raw) => ReasoningEffort::parse(raw).map(Some),
                        None => Ok(None),
                    };
                    match (provider, effort) {
                        (Ok(provider), Ok(effort)) => {
                            let model = parsed
                                .model
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .unwrap_or_else(|| provider.default_model().to_string());
                            handle
                                .configure_session_target(SessionLlmSetup {
                                    provider,
                                    model,
                                    effort,
                                    thinking_budget: None,
                                    api_base: parsed.api_base.clone(),
                                    api_key: parsed.api_key.clone(),
                                    api_key_env: parsed.api_key_env.clone(),
                                    allow_custom_auth_host: parsed.allow_custom_auth_host,
                                    profile_id: parsed.profile_id.clone(),
                                })
                                .map(|t| {
                                    update_telemetry(&t);
                                    serde_json::json!({
                                        "ok": true,
                                        "configured": true,
                                        "profile_id": t.profile_id,
                                        "provider": t.provider.as_str(),
                                        "model": t.model,
                                    })
                                })
                        }
                        (Err(e), _) | (_, Err(e)) => Err(e),
                    }
                }
                "save_profile" => {
                    let id = parsed
                        .profile_id
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let raw_prov = parsed.provider.as_deref().unwrap_or("");
                    let provider = LlmProvider::parse(raw_prov);
                    let effort_opt = parsed
                        .effort
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
                        .map(str::to_ascii_lowercase);
                    match provider {
                        Err(e) => Err(e),
                        Ok(provider) => {
                            let model = parsed
                                .model
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .unwrap_or_else(|| provider.default_model().to_string());
                            let raw_base = parsed
                                .api_base
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string);
                            let validated_base = match &raw_base {
                                Some(b) => validate_api_base(
                                    provider,
                                    b,
                                    true,
                                    parsed.allow_custom_auth_host,
                                )
                                .map(Some),
                                None => Ok(None),
                            };
                            match validated_base {
                                Err(e) => Err(e),
                                Ok(api_base) => {
                                    let api_key_env = parsed
                                        .api_key_env
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_string);
                                    let config_path = user_global_config_path();
                                    let existing = config_path
                                        .as_deref()
                                        .and_then(|p| existing_profile_metadata(p, &id));
                                    let prof = onyx_workspace::LlmProfileConfig {
                                        id: id.clone(),
                                        provider: provider.as_str().to_string(),
                                        model: model.clone(),
                                        effort: effort_opt.clone(),
                                        api_base: api_base.clone(),
                                        api_key_env: api_key_env.clone(),
                                        harness: existing
                                            .as_ref()
                                            .map(|e| e.harness.clone())
                                            .unwrap_or_else(|| "classic".to_string()),
                                        context_tokens: existing
                                            .as_ref()
                                            .and_then(|e| e.context_tokens),
                                        price_in: existing.as_ref().and_then(|e| e.price_in),
                                        price_cached_in: existing
                                            .as_ref()
                                            .and_then(|e| e.price_cached_in),
                                        price_out: existing.as_ref().and_then(|e| e.price_out),
                                    };
                                    match config_path {
                                        None => Err(
                                            "cannot determine home directory for `~/.onyx/config.toml`"
                                                .to_string(),
                                        ),
                                        Some(path) => {
                                            save_profile_metadata_to_path(&path, &prof).map(|()| {
                                                handle.upsert_profile_metadata(
                                                    &prof,
                                                    parsed.allow_custom_auth_host,
                                                );
                                                // If a RAM session key or env var is available, also activate it now.
                                                let effort_enum = effort_opt
                                                    .as_deref()
                                                    .and_then(|e| ReasoningEffort::parse(e).ok());
                                                if let Ok(t) = handle.configure_session_target(
                                                    SessionLlmSetup {
                                                        provider,
                                                        model,
                                                        effort: effort_enum,
                                                        thinking_budget: None,
                                                        api_base,
                                                        api_key: parsed.api_key.clone(),
                                                        api_key_env,
                                                        allow_custom_auth_host: parsed
                                                            .allow_custom_auth_host,
                                                        profile_id: Some(id.clone()),
                                                    },
                                                ) {
                                                    update_telemetry(&t);
                                                }
                                                serde_json::json!({
                                                    "ok": true,
                                                    "saved": true,
                                                    "profile_id": id,
                                                    "configured": handle.is_configured(),
                                                })
                                            })
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                "delete_profile" => {
                    let id = parsed.profile_id.as_deref().unwrap_or("").trim();
                    match user_global_config_path() {
                        None => {
                            Err("cannot determine home directory for `~/.onyx/config.toml`"
                                .to_string())
                        }
                        Some(path) => delete_profile_metadata_from_path(&path, id).map(|deleted| {
                            handle.remove_profile_metadata(id);
                            serde_json::json!({ "ok": true, "deleted": deleted })
                        }),
                    }
                }
                other => Err(format!(
                    "unknown action `{other}` (expected `configure`, `select_profile`, `save_profile`, `delete_profile`, or `list_models`)"
                )),
            };

            hub.input_cv.notify_all();
            match result {
                Ok(val) => {
                    let body = serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string());
                    write_http_response(
                        out,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                        &base_extra,
                    )?;
                }
                Err(msg) => {
                    write_json_error(out, 400, "Bad Request", &msg, &base_extra)?;
                }
            }
            Ok(None)
        }
        _ => {
            write_json_error(out, 404, "Not Found", "route not found", &base_extra)?;
            Ok(None)
        }
    }
}

/// `FIX-15`: ¿sigue vivo el cliente SSE? Un `peek` no bloqueante devuelve
/// 0 bytes si el peer cerró (FIN) sin esperar a que fallara una escritura:
/// el cupo se libera en el mismo bucle (≤ ~500 ms) en vez de hasta 15 s.
/// Ante error de socket se decide por «muerto»; si no se puede ni poner en
/// no-bloqueante (o el peek no se soporta), se asume «vivo» y decide la
/// siguiente escritura como antes.
fn client_still_alive(stream: &mut TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut buf = [0u8; 1];
    let res = stream.peek(&mut buf);
    let _ = stream.set_nonblocking(false);
    match res {
        Ok(0) => false, // FIN: el cliente cerró.
        Ok(_) => true,  // Datos en el buffer (cliente bien comportado: no envía nada).
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            true // No hay datos pendientes: normal en un cliente SSE.
        }
        Err(_) => false, // RST / error de red.
    }
}

fn handle_sse_stream(
    mut stream: TcpStream,
    hub: Arc<WebHub>,
    extra: &[(&str, String)],
) -> io::Result<()> {
    let active = hub.sse_clients.fetch_add(1, Ordering::AcqRel);
    if active >= MAX_SSE_CLIENTS {
        hub.sse_clients.fetch_sub(1, Ordering::AcqRel);
        // `FIX-15`: señal de reintento usable para el cliente (reconexión /
        // polling) en vez de un 503 opaco.
        let mut extra = extra.to_vec();
        extra.push(("Retry-After", "5".to_string()));
        return write_json_error(
            &mut stream,
            503,
            "Service Unavailable",
            "too many concurrent SSE subscribers",
            &extra,
        );
    }
    struct SseGuard(Arc<WebHub>);
    impl Drop for SseGuard {
        fn drop(&mut self) {
            self.0.sse_clients.fetch_sub(1, Ordering::AcqRel);
        }
    }
    let _guard = SseGuard(Arc::clone(&hub));
    hub.workspace_watch.on_subscriber_connected();

    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    // FIX-66: `X-Accel-Buffering: no` solo en el stream (no en `write_http_response`
    // genérico): nginx/Caddy con ese header no bufferizan el SSE (el «Live»
    // avanzaba a rachas si el proxy bufferizaba).
    // `FIX-20`: mismo bloque de cabeceras de endurecimiento que
    // `write_http_response` (CSP, COOP, Permissions-Policy, …); solo quedan
    // aquí las específicas de SSE (keep-alive, `X-Accel-Buffering`, no-cache).
    let mut head = String::from(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache, no-store\r\n\
         Connection: keep-alive\r\n\
         X-Accel-Buffering: no\r\n",
    );
    head.push_str(&hardening_headers());
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()?;

    let mut last_ver = 0u64;
    let mut last_stream_ver = 0u64;
    let mut last_ws_ver = 0u64;
    let mut last_ping = Instant::now();

    // `SDD-04` 4C-audit: `Acquire` emparejado con el `Release` del watcher
    // de apago (`spawn_shutdown_watcher`).
    while !hub.quit.load(Ordering::Acquire) {
        // `FIX-15`: cliente muerto (FIN ya recibido) libera su cupo de forma
        // inmediata (peek no bloqueante) en vez de esperar a que falle una
        // escritura (antes, hasta 15 s sin eventos).
        if !client_still_alive(&mut stream) {
            break;
        }
        let (state_payload, stream_payload, ws_payload) = {
            let Ok(mut guard) = hub.state.lock() else {
                break;
            };
            if guard.version == last_ver
                && guard.stream_version == last_stream_ver
                && guard.ws_version == last_ws_ver
            {
                let (next_guard, _) = hub
                    .state_cv
                    .wait_timeout(guard, Duration::from_millis(500))
                    .unwrap_or_else(|p| p.into_inner());
                guard = next_guard;
            }
            let st = if guard.version != last_ver {
                last_ver = guard.version;
                // `event: state` already includes `stream_preview`, so advance `last_stream_ver`
                // in lockstep to avoid sending a redundant immediate `event: stream` frame.
                last_stream_ver = guard.stream_version;
                Some(guard.snapshot_json.clone())
            } else {
                None
            };
            let sp = if st.is_none() && guard.stream_version != last_stream_ver {
                last_stream_ver = guard.stream_version;
                Some(guard.stream_json.clone())
            } else {
                None
            };
            let ws = if guard.ws_version != last_ws_ver && guard.ws_version > 0 {
                last_ws_ver = guard.ws_version;
                Some(guard.ws_event_json.clone())
            } else {
                None
            };
            (st, sp, ws)
        };

        let mut sent_any = false;
        if let Some(json) = state_payload {
            let frame = format!("event: state\ndata: {json}\n\n");
            if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
            sent_any = true;
            last_ping = Instant::now();
        } else if let Some(json) = stream_payload {
            let frame = format!("event: stream\ndata: {json}\n\n");
            if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
            sent_any = true;
            last_ping = Instant::now();
        }
        if let Some(json) = ws_payload {
            let frame = format!("event: workspace\ndata: {json}\n\n");
            if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
            sent_any = true;
            last_ping = Instant::now();
        }
        if !sent_any && last_ping.elapsed() >= Duration::from_secs(5) {
            // FIX-67: el keep-alive era un comentario SSE (`: ping`), invisible a
            // JavaScript: el cliente no podía distinguir «sigo vivo» de «el proxy
            // me tiene colgado». Ahora es un evento NOMBREADO (`event: ping`)
            // que un watchdog con `addEventListener('ping', …)` puede ver; el
            // comentario se mantiene por compatibilidad con intermediarios.
            // `FIX-15`: intervalo 5 s (antes 15) como backstop para medios
            // muertos sin FIN (half-close): el cupo se libera en ≤ ~5 s.
            if stream.write_all(sse_keepalive_frame().as_bytes()).is_err()
                || stream.flush().is_err()
            {
                break;
            }
            last_ping = Instant::now();
        }
    }

    Ok(())
}

/// FIX-67: frame de keep-alive SSE: comentario (intermediarios) + evento
/// `ping` visible para el cliente (watchdog).
fn sse_keepalive_frame() -> &'static str {
    ": ping\nevent: ping\ndata: {}\n\n"
}

// ─────────────────────────────────────────────────────────────────────────────
// `SDD-12` Fase 2 — Glass-Box Graph: stream SSE `event: topology` + lectura
// cacheada de detalle/hit sin tocar el `AgentHost` vivo (0 ticks, 0 escritura).
// ─────────────────────────────────────────────────────────────────────────────

/// `GET /api/v1/graph/events`: stream SSE del Glass-Box. Adquiere la guarda
/// RAII (tope `MAX_GRAPH_SUBSCRIBERS` → `429`), emite `event: topology` al
/// cambiar `version` (clonando el `Arc<str>` **bajo** lock y escribiendo al
/// socket **fuera**) y keepalive cada `GRAPH_SSE_KEEPALIVE_SECS`.
fn handle_graph_sse(
    mut stream: TcpStream,
    hub: Arc<WebHub>,
    extra: &[(&str, String)],
) -> io::Result<()> {
    let guard = match GraphSubscriberGuard::try_acquire(&hub) {
        Some(g) => g,
        None => {
            // `harden-graph-sse-stream` (R-G7): 429 con `Retry-After: 3` y cuerpo JSON estructurado.
            let mut extra = extra.to_vec();
            extra.push(("Retry-After", "3".to_string()));
            let body = serde_json::json!({
                "error": "too_many_subscribers",
                "message": "graph viewer limit reached (4 concurrent subscribers)",
                "retry_after": 3,
            })
            .to_string();
            return write_http_response(
                &mut stream,
                429,
                "Too Many Requests",
                "application/json; charset=utf-8",
                body.as_bytes(),
                &extra,
            );
        }
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    // `FIX-20`: mismo bloque de cabeceras de endurecimiento que
    // `write_http_response` (CSP, COOP, Permissions-Policy, …); solo quedan
    // aquí las específicas de SSE (keep-alive, `X-Accel-Buffering`, no-cache).
    let mut head = String::from(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache, no-store\r\n\
         Connection: keep-alive\r\n\
         X-Accel-Buffering: no\r\n",
    );
    head.push_str(&hardening_headers());
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    // `harden-graph-sse-stream` (R-G7): `retry: 3000` exactamente una vez al inicio del stream.
    stream.write_all(b"retry: 3000\n\n")?;
    // `harden-graph-sse-stream` (R-G8): `event: milestones` inicial al conectar.
    let (init_ms_body, mut last_ms_digest) = graph_milestones_payload(&hub);
    let init_ms_frame = format!("event: milestones\ndata: {init_ms_body}\n\n");
    stream.write_all(init_ms_frame.as_bytes())?;
    stream.flush()?;

    let mut last_ver = 0u64;
    let mut last_emit = Instant::now();
    while !hub.quit.load(Ordering::Acquire) {
        // El `Arc<str>` se clona bajo lock breve; el socket se escribe fuera.
        let frame: Option<Arc<str>> = {
            let Ok(mut g) = hub.graph_state.lock() else {
                break;
            };
            if g.version == last_ver {
                let (next_g, _) = hub
                    .graph_cv
                    .wait_timeout(g, Duration::from_secs(GRAPH_SSE_KEEPALIVE_SECS))
                    .unwrap_or_else(|p| p.into_inner());
                g = next_g;
            }
            if g.version != last_ver {
                last_ver = g.version;
                g.live.as_ref().map(|p| Arc::clone(&p.topology_json))
            } else {
                None
            }
        };
        let mut emitted = false;
        if let Some(json) = frame {
            let frame = format!("event: topology\ndata: {json}\n\n");
            if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
            emitted = true;
            last_emit = Instant::now();
        }
        // `harden-graph-sse-stream` (R-G8): re-emitir `event: milestones` cuando cambie
        // la lista de hitos (evaluado en cada despertar del bucle, ≤ 15 s).
        let (ms_body, ms_digest) = graph_milestones_payload(&hub);
        if ms_digest != last_ms_digest {
            let ms_frame = format!("event: milestones\ndata: {ms_body}\n\n");
            if stream.write_all(ms_frame.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
            last_ms_digest = ms_digest;
            emitted = true;
            last_emit = Instant::now();
        }
        if !emitted && last_emit.elapsed() >= Duration::from_secs(GRAPH_SSE_KEEPALIVE_SECS) {
            // FIX-67: keepalive con evento `ping` visible + comentario.
            if stream.write_all(sse_keepalive_frame().as_bytes()).is_err()
                || stream.flush().is_err()
            {
                break;
            }
            last_emit = Instant::now();
        }
    }
    drop(guard);
    Ok(())
}

/// `SDD-12` Fase 2: carga el hito `tick` en un `AgentGraph` **temporal**
/// (0 mutación del host vivo) y lo proyecta en modo `"historical"`.
/// `Err((status, message))` listo para contestar al cliente.
fn load_historical_projection(
    hub: &Arc<WebHub>,
    tick: u64,
) -> Result<Arc<CachedGraphProjection>, (u16, &'static str)> {
    let store = hub
        .graph_snapshot_store
        .lock()
        .map(|g| g.clone())
        .unwrap_or(None);
    let Some(store) = store else {
        return Err((404, "no vault configured for historical inspection"));
    };
    // Clave `"{tick}"` → `PackSnapshotStore::load_tick` vía `SnapshotStore`.
    let bytes = store
        .load(&tick.to_string())
        .map_err(|_| (404, "milestone not found"))?;
    let mut graph = AgentGraph::new();
    graph
        .import(&bytes)
        .map_err(|_| (400, "corrupt milestone snapshot"))?;
    let projection = project_graph(&graph, tick, "historical");
    Ok(Arc::new(projection))
}

/// Construye el cuerpo JSON canónico de hitos (compartido entre `GET /api/v1/graph/milestones`
/// y `event: milestones` del stream SSE) junto con el digest `blake3` de la lista de hitos.
fn graph_milestones_payload(hub: &Arc<WebHub>) -> (String, blake3::Hash) {
    let live_tick = hub.session_tick.load(Ordering::Acquire);
    let store = hub
        .graph_snapshot_store
        .lock()
        .map(|g| g.clone())
        .unwrap_or(None);
    let milestones = store
        .as_ref()
        .map(|s| {
            s.entries()
                .into_iter()
                .map(|m| {
                    serde_json::json!({
                        "tick": m.tick,
                        "tag": m.tag,
                        "stored_bytes": m.stored_len,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let list_json = serde_json::to_string(&milestones).unwrap_or_default();
    let digest = blake3::hash(list_json.as_bytes());
    let body = serde_json::json!({ "live_tick": live_tick, "milestones": milestones }).to_string();
    (body, digest)
}

/// `GET /api/v1/graph/milestones`: hitos del vault + tick live actual.
fn graph_milestones_response<W: Write>(
    hub: &Arc<WebHub>,
    out: &mut W,
    base_extra: &[(&str, String)],
) -> DispatchResult {
    let (body, _) = graph_milestones_payload(hub);
    write_http_response(
        out,
        200,
        "OK",
        "application/json; charset=utf-8",
        body.as_bytes(),
        base_extra,
    )?;
    Ok(None)
}

/// `GET /api/v1/graph/tick/{n}`: topología histórica proyectada desde el hito
/// (actualiza la ranura de caché solo con suscriptor activo).
fn graph_tick_response<W: Write>(
    hub: &Arc<WebHub>,
    out: &mut W,
    path: &str,
    base_extra: &[(&str, String)],
) -> DispatchResult {
    let rest = path.strip_prefix("/api/v1/graph/tick/").unwrap_or("");
    let tick = match rest.trim_end_matches('/').parse::<u64>() {
        Ok(t) => t,
        Err(_) => {
            write_json_error(
                out,
                400,
                "Bad Request",
                "expected /api/v1/graph/tick/{n}",
                base_extra,
            )?;
            return Ok(None);
        }
    };
    let projection = match load_historical_projection(hub, tick) {
        Ok(p) => p,
        Err((status, msg)) => {
            let reason = if status == 404 {
                "Not Found"
            } else {
                "Bad Request"
            };
            write_json_error(out, status, reason, msg, base_extra)?;
            return Ok(None);
        }
    };
    if hub.graph_subscribers.load(Ordering::Acquire) > 0 {
        if let Ok(mut g) = hub.graph_state.lock() {
            g.historical_cache = Some((tick, Arc::clone(&projection)));
        }
    }
    let topology = Arc::clone(&projection.topology_json);
    write_http_response(
        out,
        200,
        "OK",
        "application/json; charset=utf-8",
        topology.as_bytes(),
        base_extra,
    )?;
    Ok(None)
}

/// `GET /api/v1/graph/concept/{id}` (opcional `?tick={n}`): detalle desde la
/// última proyección cacheada — coherente con el último frame SSE (live) o la
/// ranura histórica; sin proyección live responde `503` + `Retry-After: 1`.
fn graph_concept_response<W: Write>(
    hub: &Arc<WebHub>,
    out: &mut W,
    path: &str,
    query: &str,
    base_extra: &[(&str, String)],
) -> DispatchResult {
    let rest = path.strip_prefix("/api/v1/graph/concept/").unwrap_or("");
    let id = match rest.trim_end_matches('/').parse::<u64>() {
        Ok(id) => id,
        Err(_) => {
            write_json_error(
                out,
                400,
                "Bad Request",
                "expected /api/v1/graph/concept/{id}",
                base_extra,
            )?;
            return Ok(None);
        }
    };
    let tick = match parse_query_param(query, "tick") {
        None => None,
        Some(v) => match v.parse::<u64>() {
            Ok(t) => Some(t),
            Err(_) => {
                write_json_error(out, 400, "Bad Request", "invalid ?tick= value", base_extra)?;
                return Ok(None);
            }
        },
    };

    enum ConceptLookup {
        Detail(Arc<str>),
        /// Live sin proyección todavía (carrera de cold-start) → `503`.
        NoProjection,
        /// Proyección existe pero el id no está → `404`.
        Missing,
    }
    let lookup = match tick {
        None => {
            let g = match hub.graph_state.lock() {
                Ok(g) => g,
                Err(_) => {
                    write_json_error(
                        out,
                        500,
                        "Internal Server Error",
                        "graph state lock poisoned",
                        base_extra,
                    )?;
                    return Ok(None);
                }
            };
            match g.live.as_ref() {
                Some(p) => match p.details.get(&id) {
                    Some(json) => ConceptLookup::Detail(Arc::clone(json)),
                    None => ConceptLookup::Missing,
                },
                None => ConceptLookup::NoProjection,
            }
        }
        Some(n) => {
            let cached = hub
                .graph_state
                .lock()
                .map(|g| {
                    g.historical_cache
                        .as_ref()
                        .filter(|(t, _)| *t == n)
                        .map(|(_, p)| Arc::clone(p))
                })
                .unwrap_or(None);
            let projection = match cached {
                Some(p) => p,
                None => {
                    let p = match load_historical_projection(hub, n) {
                        Ok(p) => p,
                        Err((status, msg)) => {
                            let reason = if status == 404 {
                                "Not Found"
                            } else {
                                "Bad Request"
                            };
                            write_json_error(out, status, reason, msg, base_extra)?;
                            return Ok(None);
                        }
                    };
                    if hub.graph_subscribers.load(Ordering::Acquire) > 0 {
                        if let Ok(mut g) = hub.graph_state.lock() {
                            g.historical_cache = Some((n, Arc::clone(&p)));
                        }
                    }
                    p
                }
            };
            match projection.details.get(&id) {
                Some(json) => ConceptLookup::Detail(Arc::clone(json)),
                None => ConceptLookup::Missing,
            }
        }
    };
    match lookup {
        ConceptLookup::Detail(json) => write_http_response(
            out,
            200,
            "OK",
            "application/json; charset=utf-8",
            json.as_bytes(),
            base_extra,
        ),
        ConceptLookup::NoProjection => {
            let mut extra = base_extra.to_vec();
            extra.push(("Retry-After", "1".to_string()));
            write_json_error(
                out,
                503,
                "Service Unavailable",
                "graph projection not available yet",
                &extra,
            )
        }
        ConceptLookup::Missing => {
            write_json_error(out, 404, "Not Found", "concept not found", base_extra)
        }
    }?;
    Ok(None)
}

/// Error de lectura de la petición HTTP/1.1 (FIX-08/09/11/41/12). Todo salvo
/// `Io` se CONTESTA con un 4xx (el cliente no recibe un cierre en silencio);
/// `Io` (cuerpo incompleto, conexión perdida) corta sin responder.
#[derive(Debug)]
pub(crate) enum HttpReadError {
    /// Línea de petición o bloque de cabeceras > 16 KiB (FIX-08) → 431.
    LineTooLong,
    /// Cuerpo declarado > 64 KiB (FIX-11) → 413.
    BodyTooLarge,
    /// Vencido el presupuesto total de lectura (slowloris, FIX-09) → 408.
    Deadline,
    /// Framing mal formado (FIX-41) o cabecera/Content-Length duplicado (FIX-12) → 400.
    Malformed,
    Io(io::Error),
}

impl std::fmt::Display for HttpReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpReadError::LineTooLong => write!(
                f,
                "request line or header block exceeds {MAX_HTTP_HEADER_BYTES} bytes"
            ),
            HttpReadError::BodyTooLarge => {
                write!(f, "body larger than {MAX_HTTP_BODY_BYTES} bytes")
            }
            HttpReadError::Deadline => write!(f, "request read deadline exceeded"),
            HttpReadError::Malformed => write!(f, "malformed HTTP/1.1 request"),
            HttpReadError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

/// Buffer de bytes con posición. `R::read` puede devolver VARIAS líneas de
/// golpe (el kernel ya tiene la petición entera; en memoria, el `Cursor` la
/// devuelve toda en la primera lectura), así que NUNCA se descarta lo que
/// va después del primer `\n`: le pertenece a la siguiente línea o al cuerpo.
struct BufLine<R: Read> {
    inner: R,
    data: Vec<u8>,
    pos: usize,
}

impl<R: Read> BufLine<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            data: Vec::with_capacity(8 * 1024),
            pos: 0,
        }
    }

    fn pending(&self) -> bool {
        self.pos < self.data.len()
    }

    /// Recarga el buffer (solo cuando no hay datos pendientes). `Ok(false)` = EOF.
    fn fill(&mut self) -> Result<bool, HttpReadError> {
        let mut chunk = [0u8; 8 * 1024];
        let n = self.inner.read(&mut chunk).map_err(HttpReadError::Io)?;
        self.data.clear();
        self.data.extend_from_slice(&chunk[..n]);
        self.pos = 0;
        Ok(n > 0)
    }

    /// Lee UNA línea terminada en CRLF con tope de bytes DURANTE la lectura
    /// (FIX-08: `read_line` sin tope dejaba acumular una línea sin `\n` sin
    /// límite de memoria, sin autenticar) y exige CRLF estricto (FIX-41: el
    /// parser antiguo aceptaba solo LF). `Ok(None)`: EOF limpio sin bytes.
    fn read_capped_line(
        &mut self,
        deadline: Instant,
        cap: usize,
    ) -> Result<Option<String>, HttpReadError> {
        let mut line: Vec<u8> = Vec::with_capacity(128);
        loop {
            if Instant::now() > deadline {
                return Err(HttpReadError::Deadline);
            }
            if !self.pending() && !self.fill()? {
                return if line.is_empty() {
                    Ok(None)
                } else {
                    Err(HttpReadError::Malformed) // línea truncada (sin CRLF)
                };
            }
            let b = self.data[self.pos];
            self.pos += 1;
            line.push(b);
            if line.len() > cap {
                return Err(HttpReadError::LineTooLong);
            }
            if b == b'\n' {
                if line.len() < 2 || line[line.len() - 2] != b'\r' {
                    return Err(HttpReadError::Malformed); // solo LF → 400
                }
                line.pop(); // '\n'
                line.pop(); // '\r'
                return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
            }
        }
    }

    /// Lee EXACTAMENTE `len` bytes de cuerpo. El buffer pendiente se consume
    /// antes (el cliente puede haber enviado cuerpo y basura a la vez); un
    /// EOF a medias es error, nunca 0 (FIX-11).
    fn read_body(&mut self, deadline: Instant, len: usize) -> Result<Vec<u8>, HttpReadError> {
        let mut body = Vec::with_capacity(len.min(64 * 1024));
        while body.len() < len {
            if Instant::now() > deadline {
                return Err(HttpReadError::Deadline);
            }
            if !self.pending() && !self.fill()? {
                return Err(HttpReadError::Io(io::ErrorKind::UnexpectedEof.into()));
            }
            let take = (len - body.len()).min(self.data.len() - self.pos);
            body.extend_from_slice(&self.data[self.pos..self.pos + take]);
            self.pos += take;
        }
        Ok(body)
    }
}

/// FIX-41: línea de petición estricta `METHOD SP TARGET SP HTTP/1.x`
/// (sin versión → 400, método alfabético, sin espacios extra).
fn parse_request_line(line: &str) -> Result<(String, String), HttpReadError> {
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("");
    let extra = parts.next();
    if extra.is_some() || method.is_empty() || target.is_empty() || version.is_empty() {
        return Err(HttpReadError::Malformed);
    }
    if !method.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(HttpReadError::Malformed);
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpReadError::Malformed);
    }
    Ok((method.to_ascii_uppercase(), target.to_string()))
}

fn read_http_request<R: Read>(
    input: R,
    peer_ip: Option<std::net::IpAddr>,
    deadline: Instant,
) -> Result<Option<HttpRequest>, HttpReadError> {
    let mut reader = BufLine::new(input);
    let Some(request_line) = reader.read_capped_line(deadline, MAX_HTTP_HEADER_BYTES)? else {
        return Ok(None);
    };
    let (method, target) = parse_request_line(&request_line)?;

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.to_string(), String::new()),
    };

    let mut headers = BTreeMap::new();
    let mut content_len = 0usize;
    let mut total_header_bytes = request_line.len();
    loop {
        let line = match reader.read_capped_line(deadline, MAX_HTTP_HEADER_BYTES)? {
            Some(line) => line,
            None => return Err(HttpReadError::Malformed), // sin línea vacía final
        };
        if line.is_empty() {
            break;
        }
        total_header_bytes += line.len() + 2;
        if total_header_bytes > MAX_HTTP_HEADER_BYTES {
            return Err(HttpReadError::LineTooLong);
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(HttpReadError::Malformed); // obs-fold (FIX-41)
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(HttpReadError::Malformed); // campo sin ':' (o ':' mal ubicado)
        };
        let name = name.to_ascii_lowercase();
        // FIX-41: nombre de campo token estricto — nada de espacio antes de ':'
        // (`Content-Length : 5`), ni control chars.
        if name.is_empty()
            || name
                .chars()
                .any(|c| c == ' ' || !('\u{21}'..='\u{7e}').contains(&c))
        {
            return Err(HttpReadError::Malformed);
        }
        // FIX-12: cabecera duplicada → 400 (RFC 9110 la exige para
        // Content-Length; se aplica a todas: en peticiones HTTP/1.1 no hay
        // cabeceras legítimas multi-valor).
        if headers.contains_key(&name) {
            return Err(HttpReadError::Malformed);
        }
        let value = value.trim_matches([' ', '\t']);
        if value.bytes().any(|b| (b < 0x20 && b != 0x09) || b == 0x7f) {
            return Err(HttpReadError::Malformed);
        }
        if name == "transfer-encoding" {
            // FIX-41: no se soporta chunked (TE+CL era ambiguo: «gana CL»).
            return Err(HttpReadError::Malformed);
        }
        if name == "content-length" {
            // FIX-41: solo dígitos ASCII (ni negativo ni no numérico: antes se
            // tomaba como 0).
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(HttpReadError::Malformed);
            }
            let len: u64 = value.parse().map_err(|_| HttpReadError::Malformed)?;
            if len > MAX_HTTP_BODY_BYTES as u64 {
                return Err(HttpReadError::BodyTooLarge);
            }
            content_len = len as usize;
        }
        headers.insert(name, value.to_string());
    }

    let body = reader.read_body(deadline, content_len)?;

    Ok(Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
        peer: peer_ip,
    }))
}

fn resolve_cors_origin(req: &HttpRequest, allowed: Option<&str>) -> Option<String> {
    let allow = allowed?;
    let origin = req.headers.get("origin")?.trim().trim_end_matches('/');
    if origin.eq_ignore_ascii_case(allow) {
        Some(allow.to_string())
    } else {
        None
    }
}

fn extract_bearer_token(req: &HttpRequest) -> Option<&str> {
    let auth = req.headers.get("authorization")?;
    let rest = auth
        .strip_prefix("Bearer ")
        .or_else(|| auth.strip_prefix("bearer "))?;
    let trimmed = rest.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn extract_session_cookie(req: &HttpRequest) -> Option<&str> {
    let raw = req.headers.get("cookie")?;
    for pair in raw.split(';') {
        let Some((k, v)) = pair.trim().split_once('=') else {
            continue;
        };
        let name = k.trim();
        if name == "__Host-onyx_session" || name == "onyx_session" {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

/// FIX-37: resultado de la comprobación de autenticación. Un Bearer PRESENTE
/// pero inválido es un estado distinto de «sin credenciales»: antes se
/// caía silenciosamente a la cookie, así que un Bearer erróneo podía
/// enmascarar (o validar sobre) una cookie válida.
enum AuthCheck {
    Anonymous,
    Authenticated,
    InvalidBearer,
}

fn check_auth(req: &HttpRequest, hub: &WebHub) -> AuthCheck {
    if let Some(bearer) = extract_bearer_token(req) {
        return if hub.verify_api_key(bearer) {
            AuthCheck::Authenticated
        } else {
            AuthCheck::InvalidBearer
        };
    }
    if let Some(cookie) = extract_session_cookie(req) {
        if hub.verify_session_cookie(cookie) {
            return AuthCheck::Authenticated;
        }
    }
    AuthCheck::Anonymous
}

/// FIX-42: un POST autenticado por cookie debe declarar `application/json`
/// (con parámetros opcionales, p. ej. `charset`): un formulario HTML
/// cross-site `enctype="text/plain"` sin Fetch Metadata no puede ejecutar
/// comandos sobre la API.
fn content_type_is_json(req: &HttpRequest) -> bool {
    req.headers.get("content-type").is_some_and(|ct| {
        ct.split(';')
            .next()
            .map(str::trim)
            .is_some_and(|m| m.eq_ignore_ascii_case("application/json"))
    })
}

/// FIX-94: el `Origin` coincide con el propio origen del servidor: mismo
/// host (el que envió el cliente, ignorando puertos: detrás de proxy el
/// navegador ve el puerto público, no el interno) y el esquema según el
/// modo seguro (`https` en expuesto/`--behind-tls`, `http` en loopback).
fn origin_matches_own_host(origin: &str, req: &HttpRequest, secure_mode: bool) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    let scheme_ok = if secure_mode {
        scheme.eq_ignore_ascii_case("https")
    } else {
        scheme.eq_ignore_ascii_case("http")
    };
    if !scheme_ok {
        return false;
    }
    let origin_host = rest.split('/').next().unwrap_or("").trim_end_matches('/');
    let host = req
        .headers
        .get("host")
        .map(|h| h.trim().trim_end_matches('/'))
        .unwrap_or("");
    // Comparación de host ignorando el puerto de ambos lados.
    fn host_portion(addr: &str) -> &str {
        // IPv6 `[::1]:8080` → `[::1]`; IPv4/hostname `h:8080` → `h`.
        if let Some(inner) = addr.strip_prefix('[') {
            return inner.split(']').next().unwrap_or(inner);
        }
        addr.rsplit_once(':')
            .filter(|(h, _p)| !h.contains(':'))
            .map(|(h, _)| h)
            .unwrap_or(addr)
    }
    host_portion(host).eq_ignore_ascii_case(host_portion(origin_host))
}

/// FIX-14: origen del intento de login para el rate limiter. Sin modo seguro
/// (ni proxy) se usa la dirección del socket. En modo seguro (`--behind-tls`
/// o bind expuesto) se lee `X-Forwarded-For` DESPRENDIENDO de la derecha los
/// hops de confianza (loopback: la dirección privada que añade el proxy);
/// el primer hop no loopback es el cliente. Sin `X-Forwarded-For`, el socket.
fn resolve_login_source_ip(req: &HttpRequest, secure_mode: bool) -> std::net::IpAddr {
    let socket = req
        .peer
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
    if !secure_mode {
        return socket;
    }
    let Some(xff) = req.headers.get("x-forwarded-for") else {
        return socket;
    };
    let hops: Vec<std::net::IpAddr> = xff
        .split(',')
        .filter_map(|h| h.trim().parse().ok())
        .collect();
    for hop in hops.iter().rev() {
        if hop.is_loopback() {
            continue;
        }
        return *hop;
    }
    socket
}

fn parse_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Resuelve o calcula el estado histórico de un `WsView::Tick` usando la caché LRU
/// del `WorkspaceWatch` (claveada por `(base, tree)`) y `try_lock` sobre `git_lock`.
/// Devuelve `Err(())` cuando el candado git del panel está ocupado (`503 Retry-After: 1`).
fn resolve_or_compute_tick_status(hub: &WebHub, view: &WsView) -> Result<Arc<StatusResult>, ()> {
    let WsView::Tick { base, tree, .. } = view else {
        return Ok(Arc::new(StatusResult::unavailable("git_error")));
    };
    let cache_key = format!("{base}:{tree}");
    if let Some(cached) = hub.workspace_watch.get_cached_tick_status(&cache_key) {
        return Ok(cached);
    }
    let Some(ref root) = hub.workspace_root else {
        return Ok(Arc::new(StatusResult::unavailable("no_workspace")));
    };
    let _git_guard = match hub.workspace_watch.git_lock().try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::WouldBlock) => return Err(()),
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
    };
    // Double-check after acquiring lock.
    if let Some(cached) = hub.workspace_watch.get_cached_tick_status(&cache_key) {
        return Ok(cached);
    }
    let runner = GitRunner::new(root.clone());
    let computed = Arc::new(compute_status(&runner, hub.policy.as_ref(), view));
    if computed.available {
        hub.workspace_watch
            .put_cached_tick_status(cache_key, Arc::clone(&computed));
    }
    Ok(computed)
}

/// Guardas Fetch Metadata (`Sec-Fetch-Site`) + `Origin` (`FIX-37/94`, `D-6`)
/// compartidas entre los `POST` mutantes y los `GET /api/v1/workspace/*`.
/// Devuelve `Ok(true)` si la petición pasa, `Ok(false)` si ya respondió 403.
fn enforce_fetch_metadata_and_origin<W: Write>(
    req: &HttpRequest,
    hub: &WebHub,
    bearer_valid: bool,
    cookie_auth: bool,
    cors_header: Option<&String>,
    base_extra: &[(&str, String)],
    out: &mut W,
) -> io::Result<bool> {
    let method = req.method.as_str();
    if let Some(site) = req.headers.get("sec-fetch-site") {
        let s = site.trim().to_ascii_lowercase();
        let allowed =
            matches!(s.as_str(), "same-origin" | "none") || (bearer_valid && cors_header.is_some());
        if !allowed {
            write_json_error(
                out,
                403,
                "Forbidden",
                &format!("cross-site {method} blocked by Sec-Fetch-Site policy"),
                base_extra,
            )?;
            return Ok(false);
        }
    }
    if cookie_auth {
        if let Some(origin) = req.headers.get("origin") {
            if !origin_matches_own_host(origin, req, hub.secure_mode) && cors_header.is_none() {
                write_json_error(
                    out,
                    403,
                    "Forbidden",
                    &format!("{method} blocked: foreign Origin"),
                    base_extra,
                )?;
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn write_json_error<W: Write>(
    stream: &mut W,
    status: u16,
    reason: &str,
    msg: &str,
    extra: &[(&str, String)],
) -> io::Result<()> {
    let body = serde_json::json!({ "error": msg }).to_string();
    write_http_response(
        stream,
        status,
        reason,
        "application/json; charset=utf-8",
        body.as_bytes(),
        extra,
    )
}

/// `FIX-20`: cabeceras de endurecimiento compartidas entre las respuestas HTTP
/// normales y el handshake de los streams SSE (una sola fuente: antes el SSE no
/// llevaba CSP/COOP/Permissions-Policy).
fn hardening_headers() -> String {
    format!(
        "Content-Security-Policy: {CSP_HEADER}\r\n\
         X-Frame-Options: DENY\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: strict-origin-when-cross-origin\r\n\
         Permissions-Policy: camera=(), geolocation=(), microphone=(), focus-without-user-activation=()\r\n\
         Cross-Origin-Opener-Policy: same-origin-allow-popups\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Vary: Sec-Fetch-Dest, Sec-Fetch-Mode, Sec-Fetch-Site, Origin\r\n"
    )
}

/// Núcleo de la respuesta: `content_length` puede diferir del `body` enviado
/// (`FIX-13`: `HEAD` envía el `Content-Length` real de `GET` con cuerpo vacío).
fn write_http_response_inner<W: Write>(
    stream: &mut W,
    status: u16,
    reason: &str,
    content_type: &str,
    content_length: usize,
    body: &[u8],
    extra: &[(&str, String)],
) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {content_length}\r\n\
         Connection: close\r\n\
         Cache-Control: no-store\r\n",
    );
    head.push_str(&hardening_headers());
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn write_http_response<W: Write>(
    stream: &mut W,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    extra: &[(&str, String)],
) -> io::Result<()> {
    write_http_response_inner(
        stream,
        status,
        reason,
        content_type,
        body.len(),
        body,
        extra,
    )
}

/// `FIX-13`: respuesta de una ruta pública. En `HEAD` las mismas cabeceras que
/// `GET` (incluido el `Content-Length` real del cuerpo) pero sin cuerpo.
fn write_public_asset_response<W: Write>(
    out: &mut W,
    is_head: bool,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    extra: &[(&str, String)],
) -> io::Result<()> {
    write_http_response_inner(
        out,
        status,
        reason,
        content_type,
        body.len(),
        if is_head { &b""[..] } else { body },
        extra,
    )
}

/// `FIX-13`: rutas públicas (sin autenticación): assets estáticos PWA +
/// `/api/v1/health`.
fn is_public_route(path: &str) -> bool {
    matches!(
        path,
        "/" | "/index.html"
            | "/styles.css"
            | "/app.js"
            | "/workspace-panel.js"
            | "/graph"
            | "/graph.html"
            | "/graph-layout.js"
            | "/graph-classic.js"
            | "/graph.js"
            | "/graph.css"
            | "/manifest.webmanifest"
            | "/icon.svg"
            | "/logo.jpg"
            | "/favicon.ico"
            | "/api/v1/health"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use onyx_soul_agents::{
        AgentConfig, AgentHost, AgentSpec, AgentView, AttrRegistry, Ctx, Graph, HeadlessDriver,
        OnyxError, OnyxSystem, RecordingBridge, Reply,
    };
    use onyx_workspace::{WorkspaceLedgerSystem, WorkspaceMode, WorkspaceToolBridge};
    use std::env;

    fn in_memory_exchange(hub: &Arc<WebHub>, raw_req: &str) -> (String, bool) {
        let req = read_http_request(
            io::Cursor::new(raw_req.as_bytes()),
            None,
            Instant::now() + Duration::from_secs(10),
        )
        .unwrap()
        .expect("valid HTTP request");
        let mut buf = Vec::new();
        let sse = dispatch_http_request(&req, hub, &mut buf)
            .unwrap()
            .is_some();
        (String::from_utf8(buf).unwrap(), sse)
    }

    #[test]
    fn serve_rejects_non_loopback_bind_without_explicit_api_key() {
        assert!(WebServerConfig::resolve("0.0.0.0:8787", None, None).is_err());
        assert!(WebServerConfig::resolve("0.0.0.0:8787", Some("short".to_string()), None).is_err());
        let ok = WebServerConfig::resolve(
            "0.0.0.0:8787",
            Some("super-secret-vps-key-2026".to_string()),
            Some("https://ui.example.com".to_string()),
        )
        .unwrap();
        assert!(!ok.generated_key);
        assert_eq!(ok.cors_origin.as_deref(), Some("https://ui.example.com"));

        // Wildcard CORS MUST be rejected.
        assert!(WebServerConfig::resolve("127.0.0.1:0", None, Some("*".to_string())).is_err());

        // Loopback without explicit key generates an ephemeral 256-bit key.
        let local = WebServerConfig::resolve("127.0.0.1:0", None, None).unwrap();
        assert!(local.generated_key);
        assert!(local.api_key.starts_with("onyx_") && local.api_key.len() == 69);
    }

    #[test]
    fn serve_auth_login_cookie_bearer_cors_csrf_logout_and_security_headers() {
        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("test-api-key-1234567890".to_string()),
            Some("http://localhost:5173".to_string()),
        )
        .unwrap();
        let host = AgentHost::builder(1).build().unwrap();
        let driver = WebDriver::start(host.vocab(), &cfg, None, None).unwrap();
        let hub = Arc::clone(&driver.hub);
        driver.handle().render(host.graph());

        // 1. Unauthenticated /api/v1/state returns 401.
        let (unauth, sse) = in_memory_exchange(
            &hub,
            "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(!sse);
        assert!(unauth.starts_with("HTTP/1.1 401 Unauthorized"), "{unauth}");

        // 2. PWA root serves index.html with strict CSP + security headers + native <dialog>.
        let (root, _) = in_memory_exchange(&hub, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(root.starts_with("HTTP/1.1 200 OK"), "{root}");
        assert!(
            root.contains("require-trusted-types-for 'script'"),
            "{root}"
        );
        assert!(root.contains("X-Frame-Options: DENY"), "{root}");
        assert!(root.contains("X-Content-Type-Options: nosniff"), "{root}");
        assert!(root.contains("<dialog id=\"login-dialog\""), "{root}");
        assert!(root.contains("src=\"/logo.jpg\""), "{root}");
        assert!(root.contains("fetchpriority=\"high\""), "{root}");
        assert!(
            root.contains("<progress id=\"agent-busy-progress\""),
            "{root}"
        );
        assert!(root.contains("id=\"trace-mode-btn\""), "{root}");
        assert!(
            ASSET_STYLES_CSS.contains("flex-shrink: 0"),
            "styles.css must prevent flexbox from collapsing trace cards to 0px"
        );
        assert!(
            !ASSET_APP_JS.contains("innerHTML"),
            "app.js must never use innerHTML"
        );

        // 2b. Embedded real openOnyx logo is served with image/jpeg and exact byte payload.
        let logo_req = read_http_request(
            io::Cursor::new(b"GET /logo.jpg HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".as_slice()),
            None,
            Instant::now() + Duration::from_secs(10),
        )
        .unwrap()
        .expect("valid HTTP request");
        let mut logo_buf = Vec::new();
        assert!(
            dispatch_http_request(&logo_req, &hub, &mut logo_buf)
                .unwrap()
                .is_none()
        );
        let split_pos = logo_buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("HTTP header separator");
        let logo_head = std::str::from_utf8(&logo_buf[..split_pos]).unwrap();
        let logo_body = &logo_buf[split_pos + 4..];
        assert!(logo_head.starts_with("HTTP/1.1 200 OK"), "{logo_head}");
        assert!(
            logo_head.contains("Content-Type: image/jpeg"),
            "{logo_head}"
        );
        assert_eq!(logo_body.len(), ASSET_LOGO_JPG.len());
        assert_eq!(logo_body, ASSET_LOGO_JPG);

        // 3. Cross-site POST without Bearer is blocked (403) by Sec-Fetch-Site.
        let (csrf, _) = in_memory_exchange(
            &hub,
            "POST /api/v1/command HTTP/1.1\r\nHost: 127.0.0.1\r\nSec-Fetch-Site: cross-site\r\nContent-Length: 18\r\n\r\n{\"command\":\"hi!!\"}",
        );
        assert!(csrf.starts_with("HTTP/1.1 403 Forbidden"), "{csrf}");

        // 3b. Spoofed internal subagent proposal command prefix is blocked (400).
        let (spoof, _) = in_memory_exchange(
            &hub,
            "POST /api/v1/command HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-api-key-1234567890\r\nContent-Length: 41\r\n\r\n{\"command\":\"/__onyx_subagent_proposal {}\"}",
        );
        assert!(spoof.starts_with("HTTP/1.1 400 Bad Request"), "{spoof}");

        // 4. Login issues HttpOnly cookie and grants /api/v1/state access.
        let login_body = r#"{"api_key":"test-api-key-1234567890"}"#;
        let login_req = format!(
            "POST /api/v1/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
            login_body.len(),
            login_body
        );
        let (login_resp, _) = in_memory_exchange(&hub, &login_req);
        assert!(login_resp.starts_with("HTTP/1.1 200 OK"), "{login_resp}");
        let set_cookie = login_resp
            .lines()
            .find(|l| l.starts_with("Set-Cookie: onyx_session="))
            .expect("expected HttpOnly session cookie");
        assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Lax"));
        let cookie_pair = set_cookie
            .trim_start_matches("Set-Cookie: ")
            .split(';')
            .next()
            .unwrap();

        let (authed_cookie, _) = in_memory_exchange(
            &hub,
            &format!(
                "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: {cookie_pair}\r\n\r\n"
            ),
        );
        assert!(
            authed_cookie.starts_with("HTTP/1.1 200 OK"),
            "{authed_cookie}"
        );
        assert!(
            authed_cookie.contains("\"schema\":\"onyx.web.state.v1\""),
            "{authed_cookie}"
        );

        // 5. FIX-16/36: el modo seguro es EXPLÍCITO (`--behind-tls` o bind no
        // loopback). La cabecera `X-Forwarded-Proto` del cliente ya no se
        // consulta (un cliente directo podía forzarla).
        // 5a. Loopback sin flag: `X-Forwarded-Proto: https` sola no basta.
        let (plain_xff, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/auth/login HTTP/1.1\r\nHost: vps.example.com\r\nX-Forwarded-Proto: https\r\nContent-Length: {}\r\n\r\n{}",
                login_body.len(),
                login_body
            ),
        );
        assert!(
            plain_xff.contains("Set-Cookie: onyx_session=")
                && !plain_xff.contains("__Host-onyx_session"),
            "X-Forwarded-Proto sola no debe activar el modo seguro: {plain_xff}"
        );
        // 5b. Hub con `--behind-tls`: cookie `__Host-…; Secure` + HSTS.
        let secure_cfg = cfg.clone().behind_tls();
        let secure_driver = WebDriver::start(host.vocab(), &secure_cfg, None, None).unwrap();
        let secure_hub = Arc::clone(&secure_driver.hub);
        let (https_login_resp, _) = in_memory_exchange(
            &secure_hub,
            &format!(
                "POST /api/v1/auth/login HTTP/1.1\r\nHost: vps.example.com\r\nContent-Length: {}\r\n\r\n{}",
                login_body.len(),
                login_body
            ),
        );
        assert!(
            https_login_resp.contains("Set-Cookie: __Host-onyx_session=")
                && https_login_resp.contains("Secure"),
            "{https_login_resp}"
        );
        assert!(
            https_login_resp.contains("Strict-Transport-Security"),
            "el modo expuesto debe emitir HSTS: {https_login_resp}"
        );

        // 6. Bearer + allowlisted CORS origin works for external Svelte SPA.
        let (bearer_cors, _) = in_memory_exchange(
            &hub,
            "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://localhost:5173\r\nAuthorization: Bearer test-api-key-1234567890\r\n\r\n",
        );
        assert!(bearer_cors.starts_with("HTTP/1.1 200 OK"), "{bearer_cors}");
        assert!(
            bearer_cors.contains("Access-Control-Allow-Origin: http://localhost:5173"),
            "{bearer_cors}"
        );

        // 7. Logout emits Clear-Site-Data.
        let (logout, _) = in_memory_exchange(
            &hub,
            "POST /api/v1/auth/logout HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\n\r\n",
        );
        assert!(logout.starts_with("HTTP/1.1 200 OK"), "{logout}");
        assert!(
            logout.contains("Clear-Site-Data: \"cookies\", \"storage\", \"cache\""),
            "{logout}"
        );
    }

    /// `SDD-03` Fase 3: la cabecera `model`/`effort` del snapshot web sigue el
    /// objetivo LLM vivo (hot-swap en frontera de tick), no el campo estático
    /// de arranque (regresión: la cabecera "mentía" hasta reiniciar).
    #[test]
    fn web_state_snapshot_model_and_effort_follow_live_llm_handle() {
        use crate::llm_profile::{LlmConfig, LlmProvider, LlmTimeouts};

        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("web-live-llm-key-123456789".to_string()),
            None,
        )
        .unwrap();
        let host = AgentHost::builder(1).build().unwrap();
        let startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: crate::llm_profile::LlmHarness::Classic,
            api_key: "startup-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        let handle = LlmProfileHandle::new(&startup, &[], false);
        let web_driver = WebDriver::start(host.vocab(), &cfg, None, None)
            .unwrap()
            // Campo estático deliberadamente antiguo: con handle presente debe
            // quedar opacado por el objetivo vivo.
            .with_model_info("stale-static-model", None)
            .with_llm_profile(handle.clone());
        let web_handle = web_driver.handle();
        let hub = Arc::clone(&web_driver.hub);
        let snapshot_json = |hub: &Arc<WebHub>| {
            hub.state
                .lock()
                .map(|g| g.snapshot_json.clone())
                .unwrap_or_else(|_| "{}".to_string())
        };

        // Tick 0: la cabecera muestra el objetivo de arranque del handle.
        web_handle.render(host.graph());
        let json = snapshot_json(&hub);
        assert!(json.contains("\"model\":\"gemini-4-hydrogen\""), "{json}");
        assert!(json.contains("\"effort\":\"auto\""), "{json}");

        // Hot-swap (lo que hace `apply_llm_target` en la frontera de tick):
        // el próximo render publica la cabecera actualizada.
        handle
            .set_model("gemini-4-deuterium")
            .expect("set_model sobre el perfil por defecto");
        handle.set_effort(Some(ReasoningEffort::High));
        web_handle.render(host.graph());
        let json = snapshot_json(&hub);
        assert!(json.contains("\"model\":\"gemini-4-deuterium\""), "{json}");
        assert!(json.contains("\"effort\":\"high\""), "{json}");
    }

    /// `SDD-03` Fase 4: el selector en Web lee el snapshot vivo —
    /// `profile_id`/`provider`/`profiles`/`available_providers` salen del
    /// handle (con perfil no disponible y su motivo), y **ninguna
    /// `api_key`/`api_key_env` aparece en el JSON serializado** (invariante
    /// de seguridad: el snapshot web solo lleva metadatos).
    #[test]
    fn web_state_snapshot_exposes_llm_profiles_without_credentials() {
        use crate::llm_profile::{LlmConfig, LlmProvider, LlmTimeouts};
        use onyx_workspace::LlmProfileConfig;

        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("web-llm-profiles-key-123456".to_string()),
            None,
        )
        .unwrap();
        let host = AgentHost::builder(1).build().unwrap();
        let startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: crate::llm_profile::LlmHarness::Classic,
            api_key: "startup-key-secret-do-not-leak".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        // Perfil OpenAI sin `api_key_env` resuelta → no disponible, con motivo.
        let profiles = vec![LlmProfileConfig {
            id: "openai-local".to_string(),
            provider: "openai".to_string(),
            model: "gpt-4.1-mini".to_string(),
            effort: None,
            api_base: None,
            api_key_env: Some("ONYX_TEST_LLM_OPENAI_SECRET".to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        }];
        // Determinismo: aislar los envs de credenciales/base del CI para que
        // `available_providers` salga solo del registro.
        let saved = [
            "ONYX_TEST_LLM_OPENAI_SECRET",
            "OPENAI_API_KEY",
            "OPENAI_API_BASE",
            "OPENAI_BASE_URL",
            "ONYX_API_KEY",
        ]
        .into_iter()
        .map(|name| (name, env::var(name).ok()))
        .collect::<Vec<_>>();
        unsafe {
            for (name, _) in &saved {
                env::remove_var(name);
            }
        }
        let handle = LlmProfileHandle::new(&startup, &profiles, false);
        let web_driver = WebDriver::start(host.vocab(), &cfg, None, None)
            .unwrap()
            .with_model_info("stale-static-model", None)
            .with_llm_profile(handle);
        let web_handle = web_driver.handle();
        let hub = Arc::clone(&web_driver.hub);
        let snapshot_json = |hub: &Arc<WebHub>| {
            hub.state
                .lock()
                .map(|g| g.snapshot_json.clone())
                .unwrap_or_else(|_| "{}".to_string())
        };

        web_handle.render(host.graph());
        let json = snapshot_json(&hub);

        // Objetivo vivo: `profile_id` + `provider` + modelo/esfuerzo.
        assert!(json.contains("\"profile_id\":\"default\""), "{json}");
        assert!(json.contains("\"provider\":\"gemini\""), "{json}");
        assert!(json.contains("\"model\":\"gemini-4-hydrogen\""), "{json}");
        assert!(json.contains("\"effort\":\"auto\""), "{json}");
        // Con OpenAI sin credenciales, solo Gemini queda disponible.
        assert!(
            json.contains("\"available_providers\":[\"gemini\"]"),
            "{json}"
        );

        // Perfiles registrados: el no disponible sale deshabilitado con motivo.
        assert!(json.contains("\"profiles\":["), "{json}");
        assert!(json.contains("\"id\":\"openai-local\""), "{json}");
        assert!(json.contains("\"available\":false"), "{json}");
        assert!(
            json.contains("ONYX_TEST_LLM_OPENAI_SECRET"),
            "motivo accionable del perfil no disponible: {json}"
        );

        unsafe {
            for (name, value) in saved {
                match value {
                    Some(v) => env::set_var(name, v),
                    None => env::remove_var(name),
                }
            }
        }

        // Invariante de seguridad: 0 credenciales en el JSON serializado.
        assert!(!json.contains("api_key"), "api_key en snapshot web: {json}");
        assert!(
            !json.contains("api_key_env"),
            "api_key_env en snapshot web: {json}"
        );
        assert!(
            !json.contains("startup-key-secret-do-not-leak"),
            "valor de credencial en snapshot web: {json}"
        );
    }

    #[test]
    fn serve_end_to_end_command_approval_and_sse_stream_without_tick_leaks() {
        let dir = std::env::temp_dir().join(format!("openonyx_web_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hello.txt"), "hello world\n").unwrap();

        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy.clone());
        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("e2e-web-api-key-987654321".to_string()),
            None,
        )
        .unwrap();

        let mut host = AgentHost::builder(1)
            .config(AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            })
            .system(Box::new(WorkspaceLedgerSystem::new()))
            .system(Box::new(crate::command::CommandSpawnerSystem::new(false)))
            .build()
            .unwrap();
        let ws_vocab = onyx_workspace::WorkspaceVocab::resolve_with(|n| host.attr(n));
        let web_driver = WebDriver::start(host.vocab(), &cfg, Some(dir.clone()), Some(policy))
            .unwrap()
            .with_tools(tools.clone())
            .with_workspace_vocab(ws_vocab)
            .with_model_info("test-model", None);
        let addr = web_driver.local_addr();
        let hub = Arc::clone(&web_driver.hub);
        let web_handle = web_driver.handle();
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode(WorkspaceMode::Build)
            .with_workspace_vocab(ws_vocab)
            .require_read_before_edit(true)
            .wrapping(web_driver);

        let mut step_num = 0usize;
        let mut driver = RecordingBridge::new(host.vocab(), move |view: &AgentView| {
            step_num += 1;
            match step_num {
                1 => Some(Reply::call_structured(
                    view.agent,
                    view.request,
                    "fs_read",
                    r#"{"path":"hello.txt"}"#,
                )),
                2 => Some(Reply::call_structured(
                    view.agent,
                    view.request,
                    "fs_edit",
                    r#"{"path":"hello.txt","old_text":"hello world","new_text":"hello onyx web"}"#,
                )),
                _ => Some(Reply::done(view.agent, view.request, "edited via web ui")),
            }
        })
        .wrapping(ws_bridge);

        // Verify SSE endpoint upgrades when authenticated and rejects unauthenticated requests.
        let (unauth_sse, is_sse_unauth) = in_memory_exchange(
            &hub,
            "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(!is_sse_unauth && unauth_sse.starts_with("HTTP/1.1 401"));
        let (_, is_sse_authed) = in_memory_exchange(
            &hub,
            "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\n\r\n",
        );
        assert!(
            is_sse_authed,
            "authenticated GET /api/v1/events must upgrade to SSE"
        );

        // When loopback sockets are allowed by the host OS/sandbox, also verify delayed TCP GET
        // (regression guard for Windows Winsock2 non-blocking accept inheritance) and live SSE.
        web_handle.render(host.graph());
        if let Ok(mut delayed_stream) = TcpStream::connect(addr) {
            delayed_stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            thread::sleep(Duration::from_millis(60));
            delayed_stream
                .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .unwrap();
            let mut html_buf = [0u8; 512];
            let n = delayed_stream.read(&mut html_buf).unwrap();
            let html_head = String::from_utf8_lossy(&html_buf[..n]);
            assert!(html_head.starts_with("HTTP/1.1 200 OK"), "{html_head}");
        }
        if let Ok(mut sse_stream) = TcpStream::connect(addr) {
            sse_stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            sse_stream
                .write_all(
                    b"GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\n\r\n",
                )
                .unwrap();
            let mut sse_buf = [0u8; 2048];
            let n = sse_stream.read(&mut sse_buf).unwrap();
            let sse_head = String::from_utf8_lossy(&sse_buf[..n]);
            assert!(sse_head.contains("text/event-stream"), "{sse_head}");
        }

        // Send a goal via POST /api/v1/command.
        let cmd_body = r#"{"command":"edit hello.txt"}"#;
        let (cmd_resp, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/command HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\nContent-Length: {}\r\n\r\n{}",
                cmd_body.len(),
                cmd_body
            ),
        );
        assert!(cmd_resp.starts_with("HTTP/1.1 200 OK"), "{cmd_resp}");

        // Step until approval is pending in Web UI (no idle tick leaks).
        let mut approved = false;
        for _ in 0..16 {
            host.step(&mut driver);
            let (state_resp, _) = in_memory_exchange(
                &hub,
                "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\n\r\n",
            );
            if state_resp.contains("\"pending_approval\":{") {
                assert!(state_resp.contains("hello onyx web"), "{state_resp}");
                assert!(state_resp.contains("\"subagents\":"), "{state_resp}");
                let body_start = state_resp.find("\r\n\r\n").unwrap() + 4;
                let parsed: serde_json::Value =
                    serde_json::from_str(&state_resp[body_start..]).unwrap();
                let aid = parsed["pending_approval"]["agent_id"].as_u64().unwrap();
                let req_id = parsed["pending_approval"]["request"].as_u64().unwrap();
                let app_body = serde_json::json!({
                    "agent_id": aid,
                    "request": req_id,
                    "approve": true
                })
                .to_string();
                let (app_resp, _) = in_memory_exchange(
                    &hub,
                    &format!(
                        "POST /api/v1/approval HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\nContent-Length: {}\r\n\r\n{}",
                        app_body.len(),
                        app_body
                    ),
                );
                assert!(app_resp.starts_with("HTTP/1.1 200 OK"), "{app_resp}");
                approved = true;
                break;
            }
        }
        assert!(
            approved,
            "expected pending approval to be surfaced and approved via Web API"
        );

        // Verify @file search endpoint returns hello.txt.
        let (files_resp, _) = in_memory_exchange(
            &hub,
            "GET /api/v1/files?q=hello HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer e2e-web-api-key-987654321\r\n\r\n",
        );
        assert!(files_resp.contains("hello.txt"), "{files_resp}");

        assert!(host.run_until_settled(&mut driver, 16));
        assert_eq!(
            std::fs::read_to_string(dir.join("hello.txt")).unwrap(),
            "hello onyx web\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `SDD-04` 4C-audit: el 1er Ctrl+C (simulado con la misma llamada que
    /// hace el handler de señal) propaga `SERVE_SHUTDOWN` → `WebHub::quit`
    /// mediante el watcher, y `pump_idle` se sale sin el wait de 35 ms
    /// (sin deadlock). El guard RAII restaura el handler previo al salir.
    #[test]
    fn serve_shutdown_request_propagates_to_quit_flag_and_wakes_idle_pump() {
        reset_serve_shutdown_request();
        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("test-api-key-1234567890".to_string()),
            None,
        )
        .unwrap();
        let host = AgentHost::builder(1).build().unwrap();
        let driver = WebDriver::start(host.vocab(), &cfg, None, None).unwrap();
        let handle = driver.handle();
        let quit = driver.quit_flag();

        let guard = CtrlCGuard::new();
        let watcher = driver.spawn_shutdown_watcher();
        assert!(!quit.load(Ordering::Acquire));

        // Simula el 1er Ctrl+C: la misma llamada que ejecuta el handler.
        mark_serve_shutdown_request();

        // El watcher (polling 5 ms) propaga la bandera a `WebHub::quit`.
        let deadline = Instant::now() + Duration::from_millis(500);
        while !quit.load(Ordering::Acquire) {
            assert!(
                Instant::now() < deadline,
                "el watcher debe propagar SERVE_SHUTDOWN a quit"
            );
            thread::sleep(Duration::from_millis(2));
        }

        // Con `quit` activo, `pump_idle` no hace el wait de 35 ms.
        let t0 = Instant::now();
        handle.pump_idle(host.graph());
        let elapsed = t0.elapsed();
        assert!(
            elapsed < Duration::from_millis(30),
            "pump_idle debe salir sin el wait de 35 ms al apagar, tardó {elapsed:?}"
        );

        drop(guard);
        watcher
            .join()
            .expect("el watcher termina tras propagar el apago");
        reset_serve_shutdown_request();
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // `SDD-07` Fase 4A — TEST-07.7: paridad Web del Time Debugger (0 navegador
    // real: exchanges HTTP en memoria sobre el hub + contratos estáticos PWA).
    // ─────────────────────────────────────────────────────────────────────────────

    const TD_KEY: &str = "td-web-api-key-1122334455";

    /// `TimeDebugState` con ticks 0..=2 en el anillo (present = 2, cursor = 2).
    fn td_state_with_ticks() -> TimeDebugState {
        let td = TimeDebugState::new(None);
        td.record_tick(0, &[0]);
        td.record_tick(1, &[0]);
        td.record_tick(2, &[0]);
        td
    }

    fn web_driver_with_time_debug(
        host: &AgentHost,
        td: TimeDebugState,
    ) -> (WebDriver, Arc<WebHub>) {
        let cfg = WebServerConfig::resolve("127.0.0.1:0", Some(TD_KEY.to_string()), None).unwrap();
        let driver = WebDriver::start(host.vocab(), &cfg, None, None)
            .unwrap()
            .with_time_debug(td);
        let hub = Arc::clone(&driver.hub);
        (driver, hub)
    }

    fn td_post(hub: &Arc<WebHub>, body: &str, extra_headers: &str) -> String {
        let (resp, _) = in_memory_exchange(
            hub,
            &format!(
                "POST /api/v1/time/scrub HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra_headers}Content-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        resp
    }

    fn td_cmd(hub: &Arc<WebHub>, command: &str) -> String {
        let body = format!("{{\"command\":{}}}", serde_json::json!(command));
        let (resp, _) = in_memory_exchange(
            hub,
            &format!(
                "POST /api/v1/command HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {TD_KEY}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        resp
    }

    #[test]
    fn test_07_7_1_time_scrub_endpoint_auth_csrf_ephemeral_and_actionable_400() {
        let host = AgentHost::builder(1).build().unwrap();
        let td = td_state_with_ticks();
        td.scrub_to(1).unwrap(); // ancla en el pasado → auto-freeze (cursor=1, present=2)

        let (_driver, hub) = web_driver_with_time_debug(&host, td.clone());

        // 1a. 401 sin credenciales (el endpoint hereda el guard de auth).
        let unauth = td_post(&hub, "{\"action\":\"scrub_to\",\"tick\":2}", "");
        assert!(unauth.starts_with("HTTP/1.1 401 Unauthorized"), "{unauth}");
        assert_eq!(td.cursor(), 1, "el 401 no debe mutar el depurador");

        // 1b. 403 cross-site por el guard CSRF (Sec-Fetch-Site), sin Bearer.
        let csrf = td_post(
            &hub,
            "{\"action\":\"scrub_to\",\"tick\":2}",
            "Sec-Fetch-Site: cross-site\r\n",
        );
        assert!(csrf.starts_with("HTTP/1.1 403 Forbidden"), "{csrf}");

        // 1c. 200 con scrub válido: el body lleva el snapshot `time_debug`
        // actualizado (cursor en el presente, descongelado).
        let ok = td_post(
            &hub,
            "{\"action\":\"scrub_to\",\"tick\":2}",
            &format!("Authorization: Bearer {TD_KEY}\r\n"),
        );
        assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
        assert!(ok.contains("\"ok\":true"), "{ok}");
        assert!(ok.contains("\"time_debug\":{"), "{ok}");
        assert!(ok.contains("\"cursor_tick\":2"), "{ok}");
        assert!(ok.contains("\"frozen\":false"), "{ok}");
        assert_eq!(td.cursor(), 2, "el scrub debe mutar el estado compartido");

        // 1d. 400 accionable: tick futuro.
        let future = td_post(
            &hub,
            "{\"action\":\"scrub_to\",\"tick\":99}",
            "Authorization: Bearer td-web-api-key-1122334455\r\n",
        );
        assert!(future.starts_with("HTTP/1.1 400 Bad Request"), "{future}");
        assert!(future.contains("futuro"), "{future}");

        // 1e. 400 accionable: acción desconocida.
        let bad_action = td_post(
            &hub,
            "{\"action\":\"warp\"}",
            "Authorization: Bearer td-web-api-key-1122334455\r\n",
        );
        assert!(
            bad_action.starts_with("HTTP/1.1 400 Bad Request"),
            "{bad_action}"
        );
        assert!(
            bad_action.contains("unknown time/scrub action"),
            "{bad_action}"
        );

        // 1f. 100% efímero: 0 eventos encolados en el bus por el scrub.
        let queued = hub
            .state
            .lock()
            .map(|g| g.incoming_events.len())
            .unwrap_or(usize::MAX);
        assert_eq!(queued, 0, "el scrub no encola eventos en incoming_events");
    }

    #[test]
    fn test_07_7_2_time_frozen_command_409_and_escape_slashes_pass() {
        let host = AgentHost::builder(1).build().unwrap();
        let td = td_state_with_ticks();
        td.scrub_to(1).unwrap(); // congelado mirando el pasado

        let (_driver, hub) = web_driver_with_time_debug(&host, td);

        // 2a. Prefix interno reservado → 400 (aun bajo freeze).
        let reserved = td_cmd(&hub, "/__onyx_time_warp");
        assert!(
            reserved.starts_with("HTTP/1.1 400 Bad Request"),
            "{reserved}"
        );
        assert!(
            reserved.contains("reserved internal command prefix"),
            "{reserved}"
        );

        // 2b. Prompt plano bajo TIME FROZEN → 409 Conflict accionable.
        let frozen = td_cmd(&hub, "hello onyx, edit the file");
        assert!(frozen.starts_with("HTTP/1.1 409 Conflict"), "{frozen}");
        assert!(frozen.contains("Paused in TIME FROZEN"), "{frozen}");

        // 2c. Vías de escape selladas pasan → 200.
        let go = td_cmd(&hub, "/go");
        assert!(go.starts_with("HTTP/1.1 200 OK"), "{go}");
        let inspect = td_cmd(&hub, "/graph inspect mem");
        assert!(inspect.starts_with("HTTP/1.1 200 OK"), "{inspect}");
        let bang = td_cmd(&hub, "!echo hi");
        assert!(bang.starts_with("HTTP/1.1 200 OK"), "{bang}");

        // 2d. Los escapes sí encolan comandos en el bus (el 409 no encoló nada).
        let queued = hub
            .state
            .lock()
            .map(|g| g.incoming_events.len())
            .unwrap_or(usize::MAX);
        assert_eq!(
            queued, 3,
            "/go + /graph + !echo encolan; el 409 y el 400 no"
        );
    }

    /// `SDD-07` Fase 4B (fix de auditoría — regresión del deadlock): con el
    /// agente raíz ocupado (`root_busy`, Thinking) **y** TIME FROZEN (el
    /// breakpoint principal pre-LLM de SDD-07), las vías de escape deben
    /// llegar al bus inmediato (`incoming_events`), NO a la cola de prompts
    /// pendientes (donde esperarían un idle que nunca llega mientras el
    /// tiempo sigue congelado → el usuario queda atrapado en el freeze).
    #[test]
    fn test_07_7_5_escape_commands_immediate_while_root_busy_frozen() {
        let host = AgentHost::builder(1).build().unwrap();
        let td = td_state_with_ticks();
        td.scrub_to(1).unwrap(); // frozen + cursor < present (breakpoint pre-LLM)

        let (_driver, hub) = web_driver_with_time_debug(&host, td);
        // Escenario crítico: el agente está pausado en Thinking y congelado.
        hub.state.lock().unwrap().root_busy = true;

        for cmd in ["/go", "/step-llm", "/graph drop-mem 1", "!echo hi"] {
            let resp = td_cmd(&hub, cmd);
            assert!(resp.starts_with("HTTP/1.1 200 OK"), "{cmd} → {resp}");
        }

        let guard = hub.state.lock().unwrap();
        assert_eq!(
            guard.incoming_events.len(),
            4,
            "las 4 vías de escape entran al bus inmediato"
        );
        assert!(
            guard.queued_prompts.is_empty(),
            "nada se encola en queued_prompts (deadlock: idle que nunca llega)"
        );
    }

    /// Sistema de test: siembra 1 efecto registrado (`hello.txt`, tick 2) en el
    /// grafo vivo para que `sync_live_effects` capture algo real (0 I/O).
    struct TdEffectSeeder {
        wv: Option<WorkspaceVocab>,
        seeded: bool,
    }

    impl OnyxSystem for TdEffectSeeder {
        fn name(&self) -> &str {
            "test_td_effect_seeder"
        }

        fn init(&mut self, attrs: &mut dyn AttrRegistry) -> Result<(), OnyxError> {
            self.wv = Some(WorkspaceVocab::resolve(attrs));
            Ok(())
        }

        fn run(&mut self, ctx: &mut Ctx) {
            if self.seeded {
                return;
            }
            let Some(wv) = self.wv else {
                return;
            };
            let id = ctx.graph.create();
            ctx.graph.set(id, wv.effect_tick, Value::Int(2));
            ctx.graph.set(id, wv.effect_agent, Value::Int(1));
            ctx.graph
                .set(id, wv.effect_tool, Value::Text("fs_edit".to_string()));
            ctx.graph
                .set(id, wv.effect_target, Value::Text("hello.txt".to_string()));
            ctx.graph
                .set(id, wv.effect_reversibility, Value::Text("git".to_string()));
            ctx.graph.set(
                id,
                wv.effect_summary,
                Value::Text("test effect".to_string()),
            );
            self.seeded = true;
        }
    }

    #[test]
    fn test_07_7_3_state_snapshot_time_debug_full_after_scrub_with_live_effects() {
        let mut host = AgentHost::builder(1)
            .system(Box::new(TdEffectSeeder {
                wv: None,
                seeded: false,
            }))
            .build()
            .unwrap();
        let ws_vocab = onyx_workspace::WorkspaceVocab::resolve_with(|n| host.attr(n));
        host.run(&mut HeadlessDriver::new(), 3); // el seeder escribe el efecto (tick 2)

        let td = TimeDebugState::new(None);
        td.record_tick(0, &host.graph().export());
        td.record_tick(1, &host.graph().export());
        td.record_tick(2, &host.graph().export());
        // Borde de sesión: captura los efectos del grafo vivo (fuente de
        // `pending_revert_files` — el preview(cursor) no los contiene).
        td.sync_live_effects(host.graph(), &ws_vocab);
        td.scrub_to(1).unwrap(); // ancla en el pasado → auto-freeze

        let (driver, hub) = web_driver_with_time_debug(&host, td);

        // Publica el snapshot con la proyección del cursor scrubbeado
        // (render = publish_snapshot sin broadcast SSE).
        driver.handle().render(host.graph());

        let (resp, _) = in_memory_exchange(
            &hub,
            &format!(
                "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {TD_KEY}\r\n\r\n"
            ),
        );
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
        assert!(
            resp.contains("\"time_debug\":{"),
            "el snapshot debe llevar time_debug, {resp}"
        );
        assert!(resp.contains("\"frozen\":true"), "{resp}");
        assert!(resp.contains("\"cursor_tick\":1"), "{resp}");
        assert!(resp.contains("\"present_tick\":2"), "{resp}");
        assert!(
            resp.contains("\"available_ticks\":[0,1,2]"),
            "available = anillo ∪ presente, {resp}"
        );
        assert!(
            resp.contains("\"pending_revert_files\":[\"hello.txt\"]"),
            "pending_revert_files sale de live_effects (tick 2 > cursor 1), {resp}"
        );
    }

    #[test]
    fn test_07_7_4_pwa_assets_contract_time_debugger() {
        // index.html: `#tick-pill` es un <button> (la etiqueta de apertura
        // más cercana antes del id debe ser <button sin cierre intermedio).
        let pos = ASSET_INDEX_HTML
            .find("id=\"tick-pill\"")
            .expect("tick-pill");
        let before = &ASSET_INDEX_HTML[..pos];
        let btn_start = before
            .rfind("<button")
            .expect("debe existir un <button antes del id tick-pill");
        assert!(
            !before[btn_start..].contains("</button>"),
            "tick-pill debe ser el id de un <button> abierto (no de un span)"
        );
        // Barra ámbar + diálogo de edición de memoria + controles.
        for needle in [
            "id=\"time-debug-bar\"",
            "id=\"tdb-status\"",
            "id=\"tdb-slider\"",
            "id=\"tdb-prev\"",
            "id=\"tdb-next\"",
            "id=\"tdb-freeze\"",
            "id=\"tdb-step\"",
            "id=\"tdb-step-llm\"",
            "id=\"tdb-resume\"",
            "id=\"tdb-revert-warn\"",
            "id=\"tdb-bench-copy\"",
            "id=\"edit-mem-dialog\"",
            "id=\"edit-mem-input\"",
        ] {
            assert!(
                ASSET_INDEX_HTML.contains(needle),
                "index.html falta {needle}"
            );
        }

        // app.js: endpoint scrub, comandos sellados, hints y 0 innerHTML.
        for needle in [
            "/api/v1/time/scrub",
            "scrub_delta",
            "return_to_present",
            "/graph drop-mem",
            "/graph edit-mem",
            "{ key: '/time',",
            "{ key: '/go',",
            "{ key: '/step',",
            "{ key: '/step-llm',",
            "{ key: '/read',",
            "{ key: '/inject',",
            "TIME FROZEN",
            "attachMemActions",
        ] {
            assert!(ASSET_APP_JS.contains(needle), "app.js falta {needle}");
        }
        assert!(
            !ASSET_APP_JS.contains("innerHTML"),
            "app.js no puede usar innerHTML (CSP estricto)"
        );

        // styles.css: barra ámbar, pill congelada y botones de memoria.
        for needle in [
            ".time-debug-bar",
            "#tick-pill.is-frozen",
            ".mem-actions",
            ".tdb-bench",
        ] {
            assert!(
                ASSET_STYLES_CSS.contains(needle),
                "styles.css falta {needle}"
            );
        }
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // FIX-35 (unitario determinista): el fallo del spawner (EAGAIN por RLIMIT_NPROC)
    // no puede matar al aceptador; el camino se prueba inyectando un spawner que
    // falla SIEMPRE, sin depender de `unshare`/`prlimit` (ver vps_audit para el
    // repro de integración bajo userns).
    // ─────────────────────────────────────────────────────────────────────────────

    fn unit_hub() -> Arc<WebHub> {
        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("test-api-key-1234567890".to_string()),
            None,
        )
        .unwrap();
        WebHub::new(&cfg, None, None).unwrap()
    }

    /// FIX-35: `spawn_connection` con un spawner que siempre falla (EAGAIN):
    /// sin pánico, el stream se cierra (el cliente ve EOF) y el contador de
    /// conexiones activas vuelve a 0: el aceptador puede seguir sirviendo.
    #[test]
    fn spawn_connection_failing_spawner_keeps_acceptor_alive() {
        let hub = unit_hub();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .write_all(b"GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let (stream, _) = listener.accept().unwrap();

        let mut always_fail =
            |_: TcpStream, _: Arc<WebHub>| -> io::Result<thread::JoinHandle<()>> {
                Err(io::ErrorKind::Other.into())
            };
        // No debe pánicar (antes, `thread::spawn` lo hacía DENTRO del aceptador).
        spawn_connection(stream, &hub, &mut always_fail);
        assert_eq!(
            hub.conn_active.load(Ordering::Acquire),
            0,
            "el contador de conexiones activas debe volver a 0"
        );

        // El cliente ve el cierre de esa conexión: EOF (FIN) o RST (el kernel
        // manda RST si el servidor cierra con bytes leídos pendientes, como
        // aquí: la petición nunca se leyó). Ambas formas cierran la conexión.
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buf = [0u8; 16];
        match client.read(&mut buf) {
            Ok(0) => {}
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            other => panic!("la conexión con spawn fallido debe cerrarse: {other:?}"),
        }

        // El listener sigue aceptando (el aceptador no ha muerto).
        drop(client);
        let mut client2 = TcpStream::connect(addr).unwrap();
        assert!(client2.write_all(b"GET / HTTP/1.1\r\n\r\n").is_ok());
    }

    /// FIX-09 (unitario): por encima de `MAX_CONCURRENT_CONNECTIONS` la conexión
    /// recibe `503` SIN crear hilo (el spawner no se llama) y el contador no se
    /// corrompe.
    #[test]
    fn spawn_connection_over_capacity_answers_503_without_thread() {
        let hub = unit_hub();
        hub.conn_active
            .store(MAX_CONCURRENT_CONNECTIONS, Ordering::Release);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mut client = TcpStream::connect(addr).unwrap();
        let (stream, _) = listener.accept().unwrap();

        let mut never = |_: TcpStream, _: Arc<WebHub>| -> io::Result<thread::JoinHandle<()>> {
            panic!("el spawner no debe llamarse sin capacidad")
        };
        spawn_connection(stream, &hub, &mut never);
        assert_eq!(
            hub.conn_active.load(Ordering::Acquire),
            MAX_CONCURRENT_CONNECTIONS,
            "el exceso no debe corromper el contador"
        );

        let mut buf = Vec::new();
        let _ = client.read_to_end(&mut buf);
        let resp = String::from_utf8_lossy(&buf);
        assert!(resp.starts_with("HTTP/1.1 503"), "{resp}");
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // FIX-12 / FIX-16 / FIX-17 / FIX-67: tests deterministas nuevos (en main no
    // había ningún test de estos; el verde anterior no los cubría).
    // ─────────────────────────────────────────────────────────────────────────────

    /// FIX-12: una cabecera duplicada (en CUALQUIER orden) → `Malformed`, que el
    /// handler contesta con 400 (no cierre en silencio). RFC 9110 la exige para
    /// `Content-Length`; la aplicamos a cualquier cabecera: en peticiones
    /// HTTP/1.1 no hay cabeceras legítimas multi-valor.
    #[test]
    fn fix12_duplicate_headers_are_rejected_in_any_order() {
        let deadline = Instant::now() + Duration::from_secs(5);
        let dup = |first: &str, second: &str| {
            read_http_request(
                io::Cursor::new(
                    format!(
                        "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n{first}\r\n{second}\r\n\r\n"
                    )
                    .as_bytes(),
                ),
                None,
                deadline,
            )
        };
        assert!(matches!(
            dup("Content-Length: 0", "Content-Length: 0"),
            Err(HttpReadError::Malformed)
        ));
        // Duplicada que NO es Content-Length (cualquier cabecera): igual 400.
        assert!(matches!(
            dup("X-Forwarded-For: 1.2.3.4", "X-Forwarded-For: 5.6.7.8"),
            Err(HttpReadError::Malformed)
        ));
        assert!(matches!(
            dup("Content-Length: 1", "Content-Length: 2"),
            Err(HttpReadError::Malformed)
        ));
        // Control: `Content-Length` único sigue siendo válido.
        let single = read_http_request(
            io::Cursor::new(
                b"GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\n\r\n",
            ),
            None,
            deadline,
        );
        assert!(matches!(single, Ok(Some(_))));
    }

    /// FIX-16: el modo seguro es EXPLÍCITO (bind no loopback o `--behind-tls`):
    /// cookie `__Host-…; Secure` + HSTS en TODAS las respuestas. La cabecera
    /// `X-Forwarded-Proto` de un cliente directo ya no se consulta (podía
    /// forzar o desforzar el modo HTTPS).
    fn session_cookie_line(resp: &str) -> &str {
        resp.lines()
            .find(|l| l.starts_with("Set-Cookie: "))
            .unwrap_or_else(|| panic!("no Set-Cookie en la respuesta del login: {resp}"))
    }

    #[test]
    fn fix16_secure_cookie_and_hsts_only_when_explicit() {
        let body = r#"{"api_key":"test-api-key-1234567890"}"#;
        let login = |hub: &Arc<WebHub>| {
            in_memory_exchange(
                hub,
                &format!(
                    "POST /api/v1/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            )
            .0
        };

        // 1. Loopback sin flag: cookie plana, sin `Secure`, sin HSTS — ni
        //    aunque el cliente mande `X-Forwarded-Proto: https` forzada.
        let local = unit_hub();
        let resp = login(&local);
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
        let cookie = session_cookie_line(&resp);
        assert!(
            cookie.contains("onyx_session=")
                && !cookie.contains("__Host-")
                && !cookie.contains("Secure"),
            "{cookie}"
        );
        assert!(
            !resp.contains("Strict-Transport-Security"),
            "loopback sin flag no debe emitir HSTS: {resp}"
        );
        let forged = in_memory_exchange(
            &local,
            &format!(
                "POST /api/v1/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-Proto: https\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
        .0;
        let forged_cookie = session_cookie_line(&forged);
        assert!(
            forged_cookie.contains("onyx_session=") && !forged_cookie.contains("__Host-"),
            "X-Forwarded-Proto forzada no debe activar el modo seguro: {forged}"
        );

        // 2. Loopback + `--behind-tls`: `__Host-…; Secure` + HSTS en el login
        //    Y en cualquier otra respuesta.
        let secured = WebHub::new(
            &WebServerConfig::resolve(
                "127.0.0.1:0",
                Some("test-api-key-1234567890".to_string()),
                None,
            )
            .unwrap()
            .behind_tls(),
            None,
            None,
        )
        .unwrap();
        let resp = login(&secured);
        let cookie = session_cookie_line(&resp);
        assert!(
            cookie.contains("__Host-onyx_session=")
                && cookie.contains("Secure")
                && cookie.contains("Path=/"),
            "{cookie}"
        );
        assert!(
            resp.contains("Strict-Transport-Security: max-age=31536000; includeSubDomains"),
            "{resp}"
        );
        let health = in_memory_exchange(
            &secured,
            "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .0;
        assert!(
            health.contains("Strict-Transport-Security"),
            "HSTS debe ir en toda respuesta en modo expuesto: {health}"
        );

        // 3. Bind no loopback sin flag: modo expuesto (despliegue VPS).
        let exposed = WebServerConfig::resolve(
            "0.0.0.0:0",
            Some("test-api-key-1234567890".to_string()),
            None,
        )
        .unwrap();
        assert!(exposed.secure_mode());
        let exposed_hub = WebHub::new(&exposed, None, None).unwrap();
        let resp = login(&exposed_hub);
        let cookie = session_cookie_line(&resp);
        assert!(
            cookie.contains("__Host-onyx_session=") && cookie.contains("Secure"),
            "{cookie}"
        );
        assert!(resp.contains("Strict-Transport-Security"), "{resp}");
    }

    /// FIX-17: `--allowed-hosts` es OPT-IN. Con la lista, un `Host` ajeno o
    /// ausente → 421 (comparación exacta en minúsculas); sin lista, no hay
    /// validación (los tests de VPS mandan `Host: x` y deben seguir pasando).
    #[test]
    fn fix17_allowed_hosts_reject_foreign_or_missing_host() {
        let cfg = WebServerConfig::resolve(
            "127.0.0.1:0",
            Some("test-api-key-1234567890".to_string()),
            None,
        )
        .unwrap()
        .with_allowed_hosts(vec![
            "vps.example.com".to_string(),
            "ui.example.com".to_string(),
        ]);
        let hub = WebHub::new(&cfg, None, None).unwrap();
        let get = |host: Option<&str>| {
            let hdr = host.map(|h| format!("Host: {h}\r\n")).unwrap_or_default();
            in_memory_exchange(&hub, &format!("GET /api/v1/health HTTP/1.1\r\n{hdr}\r\n")).0
        };
        assert!(get(Some("vps.example.com")).starts_with("HTTP/1.1 200"));
        // La comparación es insensible a mayúsculas.
        assert!(get(Some("VPS.EXAMPLE.COM")).starts_with("HTTP/1.1 200"));
        // Host ajeno → 421 Misdirected Request.
        let evil = get(Some("evil.example.com"));
        assert!(evil.starts_with("HTTP/1.1 421"), "{evil}");
        // Host ausente con lista configurada → 421 (misdirección es la norma).
        let none = get(None);
        assert!(none.starts_with("HTTP/1.1 421"), "{none}");

        // Control: sin lista, cualquier `Host` se atiende.
        let open = unit_hub();
        let r = in_memory_exchange(&open, "GET /api/v1/health HTTP/1.1\r\nHost: x\r\n\r\n").0;
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    }

    /// FIX-67: el keep-alive SSE es un evento NOMBREADO (`event: ping`),
    /// visible para JS con `addEventListener('ping', …). Un comentario puro
    /// (`: ping`) era invisible al cliente: «proxy que me tiene colgado» y
    /// «servidor lento» eran indistinguibles. El comentario se mantiene por
    /// compatibilidad con intermediarios. `app.js` solo escucha los eventos
    /// `state`/`stream`, así que un `ping` nunca choca con `onmessage`.
    #[test]
    fn fix67_sse_keepalive_frame_is_a_named_event() {
        assert_eq!(sse_keepalive_frame(), ": ping\nevent: ping\ndata: {}\n\n");
        assert!(sse_keepalive_frame().contains("event: ping"));
        assert!(!sse_keepalive_frame().contains("event: message"));
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // `SDD-12` Fase 2 — TEST-12.1/12.2/12.3/12.5/12.6/12.7: Glass-Box Graph
    // (lazy RAII SSE + lectura cacheada con 0 mutación del `AgentHost` vivo).
    // ─────────────────────────────────────────────────────────────────────────────

    /// Driver web mínimo (misma clave `TD_KEY`) para los endpoints del grafo.
    fn gb_driver(host: &AgentHost) -> (WebDriver, Arc<WebHub>) {
        let cfg = WebServerConfig::resolve("127.0.0.1:0", Some(TD_KEY.to_string()), None).unwrap();
        let driver = WebDriver::start(host.vocab(), &cfg, None, None).unwrap();
        let hub = Arc::clone(&driver.hub);
        (driver, hub)
    }

    /// `GET` autenticado in-memory (mismo patrón que `td_post`/`td_cmd`).
    fn gb_get(hub: &Arc<WebHub>, path: &str) -> String {
        let (resp, _) = in_memory_exchange(
            hub,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {TD_KEY}\r\n\r\n"
            ),
        );
        resp
    }

    /// Transcripción determinista: spawn + bridge scriptado
    /// (`call_structured` → `done`) con un número fijo de `step` (0 LLM, 0 I/O).
    fn gb_transcript() -> AgentHost {
        let mut host = AgentHost::builder(1).build().unwrap();
        host.spawn(&AgentSpec::new("tester", "deterministic goal"));
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            if req.memory.iter().any(|(k, _)| k == "observe") {
                Some(Reply::done(req.agent, req.request, "done"))
            } else {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "fs_write",
                    r#"{"path":"out.txt","content":"hello"}"#,
                ))
            }
        });
        host.step(&mut driver);
        host.step(&mut driver);
        host
    }

    /// TEST-12.1 (REQ-12.8a): invariancia determinista bit a bit — la misma
    /// transcripción con 0 suscriptores vs. 1 suscriptor consultando
    /// `/concept/{id}` y `/tick/{n}` produce `export()` idéntico y mismo
    /// checksum FNV-1a (los endpoints del Glass-Box no mutan el host vivo).
    #[test]
    fn test_12_1_graph_endpoints_do_not_mutate_live_host() {
        // Ejecución 1: 0 suscriptores.
        let h1 = gb_transcript();
        let bytes1 = h1.graph().export();
        let sum1 = crate::pack::fnv1a_64(&bytes1);

        // Ejecución 2: misma transcripción + 1 suscriptor conectado (guarda
        // RAII, equivale a una pestaña sobre `/api/v1/graph/events`) y
        // consultas de solo lectura a `/concept/{id}` y `/tick/{n}`.
        let h2 = gb_transcript();
        let (driver, hub) = gb_driver(&h2);
        let dir = std::env::temp_dir().join(format!("openonyx_gb_det_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SharedPackStore::new(&dir, None);
        store.save_milestone(1, "t1", &h2.graph().export()).unwrap();
        let mut driver = driver.with_session_storage(None, Some(store.clone()));

        let guard = GraphSubscriberGuard::try_acquire(&hub).expect("suscriptor 1");
        driver.present(h2.graph(), &[]);
        let agent_id = h2.agents()[0].0;
        let concept = gb_get(&hub, &format!("/api/v1/graph/concept/{agent_id}"));
        assert!(concept.starts_with("HTTP/1.1 200 OK"), "{concept}");
        let tick = gb_get(&hub, "/api/v1/graph/tick/1");
        assert!(tick.starts_with("HTTP/1.1 200 OK"), "{tick}");
        drop(guard);

        let bytes2 = h2.graph().export();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(bytes1, bytes2, "el Glass-Box no debe mutar el host vivo");
        assert_eq!(
            sum1,
            crate::pack::fnv1a_64(&bytes2),
            "checksum FNV-1a idéntico"
        );
    }

    /// TEST-12.2 (REQ-12.1): coste cero sin suscriptores y limpieza RAII —
    /// con 0 suscriptores `present()` no proyecta; al soltar la última
    /// guarda, contador a 0 y caché `live`/`historical` en `None`.
    #[test]
    fn test_12_2_zero_cost_without_subscribers_and_raii_cleanup() {
        let host = AgentHost::builder(1).build().unwrap();
        let (mut driver, hub) = gb_driver(&host);

        // 0 suscriptores → `present()` es coste cero (sin proyección ni caché).
        driver.present(host.graph(), &[]);
        {
            let g = hub.graph_state.lock().unwrap();
            assert!(g.live.is_none(), "sin suscriptor no debe proyectarse");
            assert!(g.historical_cache.is_none());
        }

        // 2 guardas activas → `present()` publica la proyección live.
        let g1 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        let g2 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        assert_eq!(hub.graph_subscribers.load(Ordering::Acquire), 2);
        driver.present(host.graph(), &[]);
        assert!(hub.graph_state.lock().unwrap().live.is_some());

        // Soltar la primera (2 → 1): la caché sobrevive.
        drop(g1);
        assert_eq!(hub.graph_subscribers.load(Ordering::Acquire), 1);
        assert!(hub.graph_state.lock().unwrap().live.is_some());

        // Soltar la última (1 → 0): limpieza RAII re-verificada bajo lock.
        drop(g2);
        assert_eq!(hub.graph_subscribers.load(Ordering::Acquire), 0);
        let g = hub.graph_state.lock().unwrap();
        assert!(g.live.is_none(), "RAII debe limpiar la caché live");
        assert!(
            g.historical_cache.is_none(),
            "RAII debe limpiar la caché histórica"
        );
    }

    /// TEST-12.3 (REQ-12.2): cold-start sin fuga de ticks — con el host
    /// `settled`, abrir la suscripción SSE y `pump_idle` publica `event:
    /// topology` sin avanzar `host.ticks()`.
    #[test]
    fn test_12_3_cold_start_publishes_topology_without_advancing_ticks() {
        let host = AgentHost::builder(1).build().unwrap(); // settled
        let (driver, hub) = gb_driver(&host);

        // Guarda local: levanta `graph_needs_snapshot` de forma determinista
        // ANTES de `pump_idle` (el hilo SSE adquiere la segunda guarda).
        let guard = GraphSubscriberGuard::try_acquire(&hub).expect("guarda local");
        // Par de sockets reales (loopback): el hilo SSE atiende la conexión.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hub_sse = Arc::clone(&hub);
        let sse = std::thread::spawn(move || {
            let (server, _) = listener.accept().unwrap();
            let _ = handle_graph_sse(server, hub_sse, &[]);
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();

        let before = host.ticks();
        driver.handle().pump_idle(host.graph());
        assert_eq!(host.ticks(), before, "pump_idle no debe avanzar ticks");
        assert!(
            hub.graph_state.lock().unwrap().live.is_some(),
            "cold-start debe publicar la proyección live"
        );

        // El cliente SSE recibe cabecera 200 + frame `event: topology`.
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = client.read(&mut chunk).expect("lectura del par SSE");
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if String::from_utf8_lossy(&buf).contains("event: topology") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&buf).to_string();
        assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
        assert!(text.contains("event: topology"), "{text}");
        assert!(text.contains("\"mode\":\"live\""), "{text}");

        drop(guard);
        drop(driver); // `Drop for WebDriver` → quit + `graph_cv.notify_all()`
        let _ = sse.join();
    }

    /// TEST-12.5 (REQ-12.5): detalle desde caché — antes de la primera
    /// proyección `/concept/{id}` responde `503` + `Retry-After: 1`; tras
    /// proyectar sirve las `props` cacheadas (0 eventos en el bus) y `404`
    /// para IDs ausentes.
    #[test]
    fn test_12_5_concept_detail_served_from_cache_with_503_and_404() {
        let mut g = AgentGraph::new();
        let name = g.attr("agent.name");
        let c = g.create();
        g.set(c, name, Value::Text("alpha".into()));
        let concept_id = c.0;

        let host = AgentHost::builder(1).build().unwrap();
        let (mut driver, hub) = gb_driver(&host);

        // Antes de la primera proyección → 503 + Retry-After: 1.
        let resp = gb_get(&hub, &format!("/api/v1/graph/concept/{concept_id}"));
        assert!(
            resp.starts_with("HTTP/1.1 503 Service Unavailable"),
            "{resp}"
        );
        assert!(resp.contains("Retry-After: 1"), "{resp}");

        // Con suscriptor + proyección → sirve el detalle cacheado.
        let guard = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        driver.present(&g, &[]);
        let resp = gb_get(&hub, &format!("/api/v1/graph/concept/{concept_id}"));
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
        assert!(resp.contains("\"agent.name\":\"alpha\""), "{resp}");

        // ID ausente → 404.
        let resp = gb_get(&hub, "/api/v1/graph/concept/999999");
        assert!(resp.starts_with("HTTP/1.1 404 Not Found"), "{resp}");

        // 100% efímero: las consultas no encolaron nada en el bus.
        let queued = hub
            .state
            .lock()
            .map(|g| g.incoming_events.len())
            .unwrap_or(usize::MAX);
        assert_eq!(queued, 0, "el detalle cacheado no encola eventos");
        drop(guard);
    }

    /// TEST-12.6 (REQ-12.6): time-travel aislado y túnel `/command` —
    /// `/milestones`, `/tick/{n}` y `/concept/{id}?tick={n}` leen del vault
    /// en un `AgentGraph` temporal sin mutar el host vivo; `/rewind` por
    /// `POST /api/v1/command` mantiene la ruta inmediata y el prompt plano
    /// devuelve `409` bajo `TimeFrozen`.
    #[test]
    fn test_12_6_historical_time_travel_is_isolated_and_command_tunnel_kept() {
        let dir = std::env::temp_dir().join(format!("openonyx_gb_hist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Hito en tick 3 (export de un grafo válido).
        let mut g = AgentGraph::new();
        let name = g.attr("agent.name");
        let c = g.create();
        g.set(c, name, Value::Text("hist".into()));
        let concept_id = c.0;
        let store = SharedPackStore::new(&dir, None);
        store.save_milestone(3, "t3", &g.export()).unwrap();

        let host = AgentHost::builder(1).build().unwrap();
        let td = td_state_with_ticks();
        td.scrub_to(1).unwrap(); // congelado (cursor=1 < present=2)
        let (driver, hub) = web_driver_with_time_debug(&host, td.clone());
        let _driver = driver.with_session_storage(None, Some(store.clone()));

        let host_before = host.graph().export();

        // `/milestones`: tick live + hito del vault.
        let m = gb_get(&hub, "/api/v1/graph/milestones");
        assert!(m.starts_with("HTTP/1.1 200 OK"), "{m}");
        assert!(m.contains("\"live_tick\":"), "{m}");
        assert!(m.contains("\"tick\":3"), "{m}");
        assert!(m.contains("\"tag\":\"t3\""), "{m}");
        assert!(m.contains("\"stored_bytes\":"), "{m}");

        // `/tick/{n}`: topología proyectada en modo `historical`.
        let t = gb_get(&hub, "/api/v1/graph/tick/3");
        assert!(t.starts_with("HTTP/1.1 200 OK"), "{t}");
        assert!(t.contains("\"mode\":\"historical\""), "{t}");
        assert!(t.contains("\"tick\":3"), "{t}");
        assert!(t.contains("\"total_concepts\":1"), "{t}");

        // `/concept/{id}?tick={n}`: detalle desde la ranura histórica.
        let cc = gb_get(&hub, &format!("/api/v1/graph/concept/{concept_id}?tick=3"));
        assert!(cc.starts_with("HTTP/1.1 200 OK"), "{cc}");
        assert!(cc.contains("\"agent.name\":\"hist\""), "{cc}");

        // Hito ausente → 404.
        let nf = gb_get(&hub, "/api/v1/graph/tick/99");
        assert!(nf.starts_with("HTTP/1.1 404 Not Found"), "{nf}");

        // El host vivo no se mutó ni avanzó ticks.
        assert_eq!(
            host_before,
            host.graph().export(),
            "0 mutación del host vivo"
        );

        // Túnel `/command`: `/rewind` mantiene la ruta inmediata (entra al
        // bus, no a `queued_prompts`)…
        let rw = td_cmd(&hub, "/rewind 1");
        assert!(rw.starts_with("HTTP/1.1 200 OK"), "{rw}");
        let queued = hub
            .state
            .lock()
            .map(|g| (g.incoming_events.len(), g.queued_prompts.is_empty()))
            .unwrap_or((0, true));
        assert_eq!(queued, (1, true), "/rewind entra al bus inmediato");
        // …y un prompt plano bajo TimeFrozen → 409 Conflict.
        let frozen = td_cmd(&hub, "hello onyx, edit the file");
        assert!(frozen.starts_with("HTTP/1.1 409 Conflict"), "{frozen}");
        assert!(frozen.contains("Paused in TIME FROZEN"), "{frozen}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TEST-12.7 (REQ-12.7): seguridad y límites — `401` sin credenciales en
    /// todas las rutas `/api/v1/graph/*`, CSP estricta en la vía estática que
    /// hereda la página `/graph` (Fase 3) y `429` en la 5.ª suscripción SSE
    /// simultánea.
    #[test]
    fn test_12_7_graph_security_auth_csp_and_subscriber_limit() {
        let host = AgentHost::builder(1).build().unwrap();
        let (_driver, hub) = gb_driver(&host);

        // 401 sin credenciales en las 4 rutas del Glass-Box.
        for path in [
            "/api/v1/graph/events",
            "/api/v1/graph/concept/1",
            "/api/v1/graph/milestones",
            "/api/v1/graph/tick/3",
        ] {
            let (resp, sse) = in_memory_exchange(
                &hub,
                &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            );
            assert!(!sse, "{path}");
            assert!(
                resp.starts_with("HTTP/1.1 401 Unauthorized"),
                "{path}: {resp}"
            );
        }

        // CSP estricta en la vía estática (misma `write_http_response` que
        // servirá `/graph` en la Fase 3).
        let (root, _) = in_memory_exchange(&hub, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(root.starts_with("HTTP/1.1 200 OK"), "{root}");
        assert!(
            root.contains("require-trusted-types-for 'script'"),
            "{root}"
        );
        assert!(root.contains("X-Frame-Options: DENY"), "{root}");

        // 4 huecos ocupados → la 5.ª suscripción SSE simultánea → 429.
        let g1 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        let g2 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        let g3 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        let g4 = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        assert!(
            GraphSubscriberGuard::try_acquire(&hub).is_none(),
            "el tope RAII debe rechazar la 5.ª suscripción"
        );
        // Par de sockets reales (loopback): el hilo SSE atiende la conexión
        // y debe rebotar al instante con 429 (no entra en el bucle de stream).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hub2 = Arc::clone(&hub);
        let overflow = std::thread::spawn(move || {
            let (server, _) = listener.accept().unwrap();
            handle_graph_sse(server, hub2, &[])
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut buf = Vec::new();
        let _ = client.read_to_end(&mut buf);
        assert!(
            overflow.join().map(|r| r.is_ok()).unwrap_or(false),
            "el 429 se contesta y el hilo regresa"
        );
        let text = String::from_utf8_lossy(&buf).to_string();
        assert!(text.starts_with("HTTP/1.1 429 Too Many Requests"), "{text}");
        assert!(text.contains("Retry-After: 3\r\n"), "{text}");
        let body = text.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
        let parsed: serde_json::Value = serde_json::from_str(body).expect("429 JSON body");
        assert_eq!(parsed["error"], "too_many_subscribers");
        assert_eq!(parsed["retry_after"], 3);
        assert!(
            parsed["message"]
                .as_str()
                .is_some_and(|m| m.contains("graph viewer limit")),
            "{text}"
        );
        drop(g4);
        drop(g3);
        drop(g2);
        drop(g1);
    }

    /// TEST-12.7 (Fase 3): la página `/graph` se sirve embebida con la misma
    /// CSP estricta de `/`, los assets aislados usan los content-types
    /// correctos, `graph.js` es 100 % DOM-safe (CSP `script-src 'self'`),
    /// la página no lleva JS/estilos inline y `index.html` publica el
    /// punto de entrada `open-graph-btn` hacia `/graph`.
    #[test]
    fn test_12_7b_graph_page_serves_embedded_assets_with_strict_csp() {
        let host = AgentHost::builder(1).build().unwrap();
        let (_driver, hub) = gb_driver(&host);

        // `/graph`: 200 text/html con la CSP estricta y cabeceras de
        // seguridad (misma `write_http_response` que `/`).
        let (graph, _) = in_memory_exchange(&hub, "GET /graph HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(graph.starts_with("HTTP/1.1 200 OK"), "{graph}");
        assert!(
            graph.contains("Content-Type: text/html; charset=utf-8"),
            "{graph}"
        );
        assert!(
            graph.contains("require-trusted-types-for 'script'"),
            "{graph}"
        );
        assert!(graph.contains("script-src 'self'"), "{graph}");
        assert!(graph.contains("frame-ancestors 'none'"), "{graph}");
        assert!(graph.contains("X-Frame-Options: DENY"), "{graph}");
        assert!(graph.contains("X-Content-Type-Options: nosniff"), "{graph}");

        // Contrato embebido: assets aislados, botón de vuelta, viewport PWA.
        assert!(graph.contains("href=\"/graph.css\""), "{graph}");
        assert!(
            graph.contains("<script src=\"/graph-layout.js\" defer></script>"),
            "{graph}"
        );
        assert!(
            graph.contains("<script src=\"/graph-classic.js\" defer></script>"),
            "{graph}"
        );
        assert!(graph.contains("src=\"/graph.js\""), "{graph}");
        let idx_layout = graph.find("src=\"/graph-layout.js\"").unwrap();
        let idx_classic = graph.find("src=\"/graph-classic.js\"").unwrap();
        let idx_graph = graph.find("src=\"/graph.js\"").unwrap();
        assert!(
            idx_layout < idx_classic && idx_classic < idx_graph,
            "script tag order must be graph-layout.js -> graph-classic.js -> graph.js"
        );
        assert!(graph.contains("id=\"back-chat\""), "{graph}");
        assert!(graph.contains("id=\"gb-grid\""), "{graph}");
        assert!(graph.contains("id=\"gb-stage\""), "{graph}");
        assert!(graph.contains("<meta name=\"viewport\""), "{graph}");

        // Assets aislados con los content-types correctos (GET + HEAD).
        for asset_path in ["/graph-layout.js", "/graph-classic.js", "/graph.js"] {
            let (js, _) = in_memory_exchange(
                &hub,
                &format!("GET {asset_path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            );
            assert!(js.starts_with("HTTP/1.1 200 OK"), "{asset_path}: {js}");
            assert!(
                js.contains("Content-Type: application/javascript; charset=utf-8"),
                "{asset_path}: {js}"
            );
            assert!(
                js.contains("require-trusted-types-for 'script'"),
                "{asset_path}: {js}"
            );
            let (head, _) = in_memory_exchange(
                &hub,
                &format!("HEAD {asset_path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            );
            assert!(head.starts_with("HTTP/1.1 200 OK"), "HEAD {asset_path}");
            assert!(
                head.contains("Content-Type: application/javascript; charset=utf-8"),
                "HEAD {asset_path}"
            );
            let head_body = head.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
            assert!(head_body.is_empty(), "HEAD {asset_path} must have no body");
        }
        let (css, _) =
            in_memory_exchange(&hub, "GET /graph.css HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(css.starts_with("HTTP/1.1 200 OK"), "{css}");
        assert!(
            css.contains("Content-Type: text/css; charset=utf-8"),
            "{css}"
        );

        // DOM-safe bajo CSP estricta: sin innerHTML/outerHTML/insertAdjacentHTML/
        // eval/new Function/document.write/setAttribute('style' en los módulos JS,
        // y sin JS ni estilos inline en la página (todo vía archivos 'self').
        let forbidden = [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "new Function",
            "setAttribute('style'",
        ];
        for (name, body) in [
            ("graph-layout.js", ASSET_GRAPH_LAYOUT_JS),
            ("graph-classic.js", ASSET_GRAPH_CLASSIC_JS),
            ("graph.js", ASSET_GRAPH_JS),
        ] {
            for sink in forbidden {
                assert!(
                    !body.contains(sink),
                    "{name} must never use forbidden sink `{sink}`"
                );
            }
        }
        assert!(
            !ASSET_GRAPH_HTML.contains("<script>") && !ASSET_GRAPH_HTML.contains("style="),
            "graph.html must not carry inline JS or styles"
        );
        // Ciclo de vida móvil del stream: ambos listeners registrados.
        assert!(
            ASSET_GRAPH_JS.contains("pagehide"),
            "graph.js must close the SSE on pagehide"
        );
        assert!(
            ASSET_GRAPH_JS.contains("visibilitychange"),
            "graph.js must close/reopen the SSE on visibilitychange"
        );

        // index.html: punto de entrada adaptativo hacia /graph.
        assert!(ASSET_INDEX_HTML.contains("id=\"open-graph-btn\""));
        assert!(ASSET_INDEX_HTML.contains("href=\"/graph\""));
    }

    /// TEST-12.6/12.7 (Fase 4): el *time-travel scrubber* embebido expone
    /// controles deterministas (hitos, slider, rewind/fork) y `graph.js` los
    /// cablea contra los contratos de Fase 2 — `/milestones`, `/tick/{n}`,
    /// `?tick={n}` en el detalle y el túnel sellado `POST /api/v1/command`
    /// con manejo de `409 Conflict` (TimeFrozen) — sin romper la DOM-safety
    /// exigida por la CSP estricta.
    #[test]
    fn test_12_7c_graph_scrubber_controls_embedded_and_wired() {
        // Markup del scrubber: hitos, slider táctil y acciones confirmadas.
        assert!(ASSET_GRAPH_HTML.contains("id=\"gb-milestones\""));
        assert!(ASSET_GRAPH_HTML.contains("id=\"gb-slider\""));
        assert!(ASSET_GRAPH_HTML.contains("type=\"range\""));
        assert!(ASSET_GRAPH_HTML.contains("id=\"gb-rewind-btn\""));
        assert!(ASSET_GRAPH_HTML.contains("id=\"gb-fork-btn\""));
        assert!(ASSET_GRAPH_HTML.contains("id=\"gb-scrub-msg\""));
        assert!(ASSET_GRAPH_HTML.contains("role=\"status\""));

        // Cableado del cliente contra los endpoints de solo lectura de Fase 2
        // (0 mutación del host vivo al scrubbar).
        assert!(
            ASSET_GRAPH_JS.contains("'/api/v1/graph/milestones'"),
            "graph.js must poll the milestones endpoint"
        );
        assert!(
            ASSET_GRAPH_JS.contains("'/api/v1/graph/tick/'"),
            "graph.js must load historical frames via /tick/N"
        );
        assert!(
            ASSET_GRAPH_JS.contains("'?tick=' + state.viewedTick"),
            "historical concept detail must use ?tick=N"
        );

        // Túnel de comandos sellado: POST JSON, confirmación nativa y
        // rechazo 409 (TimeFrozen) mostrado sin salir de la vista.
        assert!(
            ASSET_GRAPH_JS.contains("'/api/v1/command'")
                && ASSET_GRAPH_JS.contains("method: 'POST'"),
            "rewind/fork must go through POST /api/v1/command"
        );
        assert!(ASSET_GRAPH_JS.contains("'/rewind ' + n"));
        assert!(ASSET_GRAPH_JS.contains("'/fork onyx-graph-t' + n"));
        assert!(
            ASSET_GRAPH_HTML.contains("id=\"gb-confirm\""),
            "actions must use native #gb-confirm dialog"
        );
        assert!(
            !ASSET_GRAPH_JS.contains("window.confirm"),
            "graph.js must not use window.confirm"
        );
        assert!(
            !ASSET_GRAPH_JS.contains("workspace/status")
                && !ASSET_GRAPH_JS.contains("workspace/diff"),
            "graph.js must never fetch workspace status or diff"
        );
        assert!(
            ASSET_GRAPH_JS.contains("res.status === 409"),
            "graph.js must handle 409 Conflict (TimeFrozen)"
        );
        assert!(
            ASSET_GRAPH_JS.contains("credentials: 'same-origin'"),
            "the PWA authenticates with the same-origin HttpOnly cookie"
        );

        // La DOM-safety de Fase 3 se mantiene intacta con el scrubber.
        assert!(
            !ASSET_GRAPH_JS.contains("innerHTML"),
            "graph.js must never use innerHTML"
        );
        assert!(
            !ASSET_GRAPH_JS.contains("eval("),
            "graph.js must not evaluate code"
        );
        assert!(
            !ASSET_GRAPH_JS.contains("new Function"),
            "graph.js must not evaluate code"
        );
        assert!(
            !ASSET_GRAPH_HTML.contains("<script>") && !ASSET_GRAPH_HTML.contains("style="),
            "graph.html must not carry inline JS or styles"
        );

        // Altura táctil mínima de 44 px en el slider (SDD-12 §6.5).
        assert!(
            ASSET_GRAPH_CSS.contains("min-height: 44px"),
            "scrubber controls must keep a 44px touch target"
        );
    }

    #[test]
    fn web_handle_render_publishes_live_graph_when_subscribed() {
        let mut g = AgentGraph::new();
        let name = g.attr("agent.name");
        let c = g.create();
        g.set(c, name, Value::Text("reconciled".into()));

        let host = AgentHost::builder(1).build().unwrap();
        let (driver, hub) = gb_driver(&host);
        let handle = driver.handle();

        // Without subscribers, render keeps graph_state empty (O(0)).
        handle.render(&g);
        let empty = gb_get(&hub, &format!("/api/v1/graph/concept/{}", c.0));
        assert!(
            empty.starts_with("HTTP/1.1 503 Service Unavailable"),
            "{empty}"
        );

        // With an active /graph subscriber, render publishes live graph state immediately.
        let guard = GraphSubscriberGuard::try_acquire(&hub).unwrap();
        handle.render(&g);
        let ok = gb_get(&hub, &format!("/api/v1/graph/concept/{}", c.0));
        assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
        assert!(ok.contains("\"agent.name\":\"reconciled\""), "{ok}");
        drop(guard);
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Fixes 0.2 G3: FIX-13 (HEAD + 405), FIX-19 (health sin versión) y
    // FIX-21 (focus valida el id). FIX-20 y FIX-15 necesitan socket real
    // (`tests/web_serve_remote_attacker.rs`).
    // ─────────────────────────────────────────────────────────────────────────────

    fn split_head_body(resp: &str) -> (&str, &str) {
        let pos = resp
            .find("\r\n\r\n")
            .unwrap_or_else(|| panic!("sin separador de cabeceras: {resp}"));
        (&resp[..pos], &resp[pos + 4..])
    }

    /// `FIX-13`: `HEAD` en rutas públicas responde como `GET` (mismas
    /// cabeceras, incluido el `Content-Length` real) con cuerpo vacío y sin
    /// autenticar.
    #[test]
    fn fix13_head_on_public_routes_answers_like_get_without_body() {
        let hub = unit_hub();

        let (root, sse) = in_memory_exchange(&hub, "HEAD / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(!sse);
        assert!(root.starts_with("HTTP/1.1 200 OK"), "{root}");
        let (head, body) = split_head_body(&root);
        assert_eq!(body.len(), 0, "HEAD no lleva cuerpo");
        assert!(
            head.contains(&format!("Content-Length: {}", ASSET_INDEX_HTML.len())),
            "el Content-Length debe ser el real de GET: {head}"
        );
        assert!(head.contains("Content-Security-Policy:"), "{head}");

        let (health, _) = in_memory_exchange(
            &hub,
            "HEAD /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(health.starts_with("HTTP/1.1 200 OK"), "{health}");
        let (hhead, hbody) = split_head_body(&health);
        assert_eq!(hbody.len(), 0, "HEAD de /health no lleva cuerpo");
        assert!(hhead.contains("Content-Type: application/json"), "{hhead}");
    }

    /// `FIX-13`: método no permitido en una ruta pública conocida → 405 +
    /// `Allow` (antes caía en 404 o en la guarda CSRF).
    #[test]
    fn fix13_disallowed_method_on_public_route_is_405_with_allow() {
        let hub = unit_hub();
        for method in ["DELETE", "PUT", "PATCH"] {
            let (r, _) = in_memory_exchange(
                &hub,
                &format!("{method} / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            );
            assert!(
                r.starts_with("HTTP/1.1 405 Method Not Allowed"),
                "{method}: {r}"
            );
            assert!(r.contains("Allow: GET, HEAD, OPTIONS"), "{method}: {r}");
        }
        // `POST` en una ruta pública es 405, no 404 (ni 401 de la gate de auth).
        let (r, _) = in_memory_exchange(
            &hub,
            "POST /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 405"), "{r}");
        // Ruta desconocida con auth sigue siendo 404 (la gate de auth solo
        // cubre `/api/v1/*` existentes y las rutas públicas se resuelven antes).
        let (r, _) = in_memory_exchange(
            &hub,
            "GET /nope HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-api-key-1234567890\r\n\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 404"), "{r}");
    }

    /// `FIX-19`: `/api/v1/health` público no expone la versión del paquete
    /// (fingerprinting en VPS); el liveness sigue con `status: ok`.
    #[test]
    fn fix19_public_health_does_not_expose_the_package_version() {
        let hub = unit_hub();
        let (r, _) = in_memory_exchange(
            &hub,
            "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(r.starts_with("HTTP/1.1 200 OK"), "{r}");
        let (_, body) = split_head_body(&r);
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["status"], "ok", "{body}");
        assert!(
            v.get("version").is_none(),
            "la versión no debe ser pública: {body}"
        );
    }

    /// `FIX-21`: `POST /api/v1/focus` valida el `agent_id` contra el snapshot
    /// del hub: id inexistente → 404 (antes `{"ok":true}` con cualquier
    /// entero); id real → `ok: true`.
    #[test]
    fn fix21_focus_validates_agent_id_against_the_snapshot() {
        let hub = unit_hub();
        {
            let mut guard = hub.state.lock().unwrap();
            guard.snapshot_json =
                r#"{"schema":"onyx.web.state.v1","agents":[{"id":7,"name":"root","is_root":true}]}"#
                    .to_string();
        }
        let post = |agent_id: u64| {
            let body = format!(r#"{{"agent_id":{agent_id}}}"#);
            in_memory_exchange(
                &hub,
                &format!(
                    "POST /api/v1/focus HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer test-api-key-1234567890\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            )
            .0
        };
        let unknown = post(999);
        assert!(unknown.starts_with("HTTP/1.1 404"), "{unknown}");
        let known = post(7);
        assert!(known.starts_with("HTTP/1.1 200 OK"), "{known}");
        assert!(known.contains(r#"{"ok":true}"#), "{known}");
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // `add-last-run-state` unit tests (D-4, D-11, D-13)
    // ─────────────────────────────────────────────────────────────────────────────

    fn mem(seq: i64, tick: i64, kind: &str, text: &str) -> WebMemoryEntry {
        WebMemoryEntry {
            seq,
            tick,
            kind: kind.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn last_run_none_without_shell_or_verify() {
        let m = vec![
            mem(1, 1, "call", r#"fs_read {"path":"a.rs"}"#),
            mem(2, 2, "observe", "fn main() {}"),
            mem(3, 3, "say", "all good"),
        ];
        assert_eq!(compute_last_run(&m, &[], true), None);
        assert_eq!(
            compute_last_run(&m, &[String::from("cargo test")], true),
            None
        );
    }

    #[test]
    fn last_run_from_declared_command_maps_exit_codes() {
        let rules = vec![String::from("python -m unittest")];

        // Exit 0 -> pass
        let m_pass = vec![
            mem(
                10,
                4,
                "call",
                r#"shell_exec {"command":"python -m unittest"}"#,
            ),
            mem(
                11,
                5,
                "observe",
                "exit_code: 0\nstdout:\nRan 3 tests\nOK\nstderr:\n",
            ),
        ];
        let r_pass = compute_last_run(&m_pass, &rules, true).unwrap();
        assert_eq!(r_pass.source, "shell");
        assert!(r_pass.is_test);
        assert_eq!(r_pass.state, "pass");
        assert_eq!(r_pass.exit_code, Some(0));
        assert_eq!(r_pass.command, "python -m unittest");

        // Exit 1 -> fail
        let m_fail = vec![
            mem(
                20,
                8,
                "call",
                r#"shell_exec {"command":"python -m unittest"}"#,
            ),
            mem(
                21,
                9,
                "observe",
                "exit_code: 1\nstdout:\nFAIL: test_a\nstderr:\n",
            ),
        ];
        let r_fail = compute_last_run(&m_fail, &rules, true).unwrap();
        assert_eq!(r_fail.state, "fail");
        assert_eq!(r_fail.exit_code, Some(1));
        assert!(r_fail.is_test);

        // tool_error / denied -> blocked
        let m_blocked = vec![
            mem(
                30,
                12,
                "call",
                r#"shell_exec {"command":"python -m unittest"}"#,
            ),
            mem(31, 13, "denied", "shell_exec: denied by policy"),
        ];
        let r_blocked = compute_last_run(&m_blocked, &rules, true).unwrap();
        assert_eq!(r_blocked.state, "blocked");
        assert_eq!(r_blocked.exit_code, None);
        assert!(r_blocked.is_test);
    }

    #[test]
    fn last_run_ignores_non_test_shell_when_a_test_command_is_declared() {
        let rules = vec![String::from("python -m unittest")];
        let m = vec![
            mem(
                1,
                2,
                "call",
                r#"shell_exec {"command":"python -m unittest"}"#,
            ),
            mem(2, 3, "observe", "exit_code: 1\nstdout:\nFAIL\nstderr:\n"),
            mem(3, 5, "call", r#"shell_exec {"command":"ls -la"}"#),
            mem(
                4,
                6,
                "observe",
                "exit_code: 0\nstdout:\nREADME.md\nstderr:\n",
            ),
        ];
        let run = compute_last_run(&m, &rules, true).unwrap();
        assert_eq!(run.command, "python -m unittest");
        assert_eq!(run.run_id, 1);
        assert_eq!(run.state, "fail");
        assert!(run.is_test);
    }

    #[test]
    fn last_run_without_declared_command_is_generic_not_test() {
        let m = vec![
            mem(4, 2, "call", r#"shell_exec {"command":"ls"}"#),
            mem(
                5,
                3,
                "observe",
                "exit_code: 0\nstdout:\nCargo.toml\nstderr:\n",
            ),
        ];
        let run = compute_last_run(&m, &[], true).unwrap();
        assert_eq!(run.source, "shell");
        assert!(!run.is_test);
        assert_eq!(run.state, "pass");
        assert_eq!(run.command, "ls");
    }

    #[test]
    fn last_run_ignores_rules_from_untrusted_config() {
        let rules = vec![String::from("python -m unittest")];
        let m = vec![
            mem(
                1,
                2,
                "call",
                r#"shell_exec {"command":"python -m unittest"}"#,
            ),
            mem(2, 3, "observe", "exit_code: 0\nstdout:\nOK\nstderr:\n"),
        ];
        // Untrusted -> rules ignored -> falls back to generic non-test command (`is_test: false`)
        let run = compute_last_run(&m, &rules, false).unwrap();
        assert!(!run.is_test);
        assert_eq!(run.source, "shell");
    }

    #[test]
    fn last_run_from_verify_markers_pass_fail_blocked() {
        let m_pass = vec![
            mem(10, 4, "call", r#"fs_write {"path":"a.rs","content":"ok"}"#),
            mem(
                11,
                5,
                "observe",
                "wrote a.rs\n[verify: PASS] 1 rule(s) succeeded (cargo test)",
            ),
        ];
        let r_pass = compute_last_run(&m_pass, &[], true).unwrap();
        assert_eq!(r_pass.run_id, 10);
        assert_eq!(r_pass.source, "verify");
        assert!(r_pass.is_test);
        assert_eq!(r_pass.state, "pass");
        assert_eq!(r_pass.command, "cargo test");
        assert_eq!(r_pass.exit_code, Some(0));

        let m_fail = vec![
            mem(20, 8, "call", r#"fs_edit {"path":"a.rs"}"#),
            mem(
                21,
                9,
                "observe",
                "edited a.rs\n[verify: FAIL] cargo test (exit 101)\ntest_foo ... FAILED\n(Fix the error before finishing the turn.)",
            ),
        ];
        let r_fail = compute_last_run(&m_fail, &[], true).unwrap();
        assert_eq!(r_fail.run_id, 20);
        assert_eq!(r_fail.source, "verify");
        assert!(r_fail.is_test);
        assert_eq!(r_fail.state, "fail");
        assert_eq!(r_fail.command, "cargo test");
        assert_eq!(r_fail.exit_code, Some(101));
        assert_eq!(r_fail.excerpt, vec!["test_foo ... FAILED"]);

        let m_blocked = vec![
            mem(30, 12, "call", r#"fs_write {"path":"b.rs","content":"x"}"#),
            mem(
                31,
                13,
                "observe",
                "wrote b.rs\n[verify: BLOCKED] cargo test (denied by [permissions])",
            ),
        ];
        let r_blocked = compute_last_run(&m_blocked, &[], true).unwrap();
        assert_eq!(r_blocked.run_id, 30);
        assert_eq!(r_blocked.state, "blocked");
        assert_eq!(r_blocked.command, "cargo test");
        assert_eq!(r_blocked.exit_code, None);
    }

    #[test]
    fn last_run_running_until_terminal_entry() {
        let rules = vec![String::from("cargo test")];
        let m_running = vec![mem(42, 7, "call", r#"shell_exec {"command":"cargo test"}"#)];
        let running = compute_last_run(&m_running, &rules, true).unwrap();
        assert_eq!(running.run_id, 42);
        assert_eq!(running.state, "running");
        assert_eq!(running.exit_code, None);
        assert!(running.excerpt.is_empty());

        let m_done = vec![
            mem(42, 7, "call", r#"shell_exec {"command":"cargo test"}"#),
            mem(43, 9, "observe", "exit_code: 1\nstdout:\nfailed\nstderr:\n"),
        ];
        let done = compute_last_run(&m_done, &rules, true).unwrap();
        assert_eq!(done.run_id, 42);
        assert_eq!(done.state, "fail");
        assert_eq!(done.exit_code, Some(1));
    }

    #[test]
    fn last_run_excerpt_bounded_ansi_stripped_and_scrubbed() {
        let mut noisy = String::from("exit_code: 1\nstdout:\n");
        let long_tail = "z".repeat(260);
        noisy.push_str(&format!(
            "\x1b[31mFAIL\x1b[0m key=sk-abcdefghijklmnopqrstuvwxyz123456 {long_tail}\n"
        ));
        for i in 0..50 {
            noisy.push_str(&format!("\x1b[33mline {i}\x1b[0m\x07\n"));
        }
        let m = vec![
            mem(1, 2, "call", r#"shell_exec {"command":"cargo test"}"#),
            mem(2, 3, "observe", &noisy),
        ];
        let run = compute_last_run(&m, &[String::from("cargo test")], true).unwrap();
        assert!(run.excerpt.len() <= 12, "excerpt len={}", run.excerpt.len());
        assert_eq!(run.excerpt.len(), 12);
        for line in &run.excerpt {
            assert!(line.chars().count() <= 200, "line too long: {line}");
            assert!(!line.contains('\x1b'), "ANSI ESC remained: {line:?}");
            assert!(!line.contains('\x07'), "BEL control remained: {line:?}");
            assert!(
                !line.contains("sk-abcdefghijklmnopqrstuvwxyz123456"),
                "raw secret leaked: {line}"
            );
            assert!(
                !line.contains("[REDACTED]"),
                "raw [REDACTED] leaked instead of presentation mark: {line}"
            );
        }
        assert!(
            run.excerpt[0].contains(WS_REDACTION_MARK),
            "expected presentation mark in line 0: {}",
            run.excerpt[0]
        );
    }

    #[test]
    fn excerpt_uses_the_same_mark() {
        let m = vec![
            mem(1, 1, "call", r#"shell_exec {"command":"check"}"#),
            mem(
                2,
                2,
                "observe",
                "exit_code: 1\nstdout:\ntoken = sk-abcdefghijklmnopqrstuvwxyz123456\nstderr:\n",
            ),
        ];
        let run = compute_last_run(&m, &[], true).unwrap();
        assert!(
            run.excerpt
                .iter()
                .any(|l| l.contains(WS_REDACTION_MARK) && !l.contains("[REDACTED]")),
            "excerpt must use WS_REDACTION_MARK (`{WS_REDACTION_MARK}`): {:?}",
            run.excerpt
        );
    }

    #[test]
    fn last_run_ignores_subagents() {
        let agents = vec![
            WebAgentSnapshot {
                id: 1,
                name: "root".to_string(),
                is_root: true,
                state: "idle".to_string(),
                goal: "root goal".to_string(),
                steps: 1,
                max_steps: 16,
                memory: vec![mem(1, 1, "say", "delegating")],
            },
            WebAgentSnapshot {
                id: 2,
                name: "sub-1".to_string(),
                is_root: false,
                state: "done".to_string(),
                goal: "run tests".to_string(),
                steps: 2,
                max_steps: 16,
                memory: vec![
                    mem(1, 2, "call", r#"shell_exec {"command":"cargo test"}"#),
                    mem(2, 3, "observe", "exit_code: 1\nstdout:\nFAIL\nstderr:\n"),
                ],
            },
        ];
        let rules = vec![String::from("cargo test")];
        let last_run = agents
            .iter()
            .rfind(|a| a.is_root)
            .and_then(|root| compute_last_run(&root.memory, &rules, true));
        assert_eq!(last_run, None);
    }

    #[test]
    fn last_run_run_id_is_the_seq_of_the_call_and_stable() {
        let rules = vec![String::from("cargo test")];
        let m1 = vec![
            mem(10, 1, "say", "starting"),
            mem(57, 2, "call", r#"shell_exec {"command":"cargo test"}"#),
        ];
        let r1 = compute_last_run(&m1, &rules, true).unwrap();
        assert_eq!(r1.run_id, 57);
        assert_eq!(r1.state, "running");

        let mut m2 = m1.clone();
        m2.push(mem(
            58,
            4,
            "observe",
            "exit_code: 0\nstdout:\nok\nstderr:\n",
        ));
        let r2 = compute_last_run(&m2, &rules, true).unwrap();
        assert_eq!(r2.run_id, 57);
        assert_eq!(r2.state, "pass");
        assert_eq!(r2.tick, 4);
    }

    #[test]
    fn publish_live_graph_skips_identical_frame() {
        let host = AgentHost::builder(1).build().unwrap();
        let (_driver, hub) = gb_driver(&host);
        let _guard = GraphSubscriberGuard::try_acquire(&hub).expect("subscriber 1");

        hub.session_tick.store(5, Ordering::Release);
        hub.publish_live_graph(host.graph());
        let (v1, first_json) = {
            let g = hub.graph_state.lock().unwrap();
            (
                g.version,
                g.live
                    .as_ref()
                    .map(|p| Arc::clone(&p.topology_json))
                    .expect("first projection"),
            )
        };
        assert_eq!(v1, 1);

        // Re-publishing the exact same graph at the exact same tick must NOT bump version.
        hub.publish_live_graph(host.graph());
        let (v2, second_json) = {
            let g = hub.graph_state.lock().unwrap();
            (
                g.version,
                g.live
                    .as_ref()
                    .map(|p| Arc::clone(&p.topology_json))
                    .expect("still present for new subscribers"),
            )
        };
        assert_eq!(v2, v1, "identical projection must not bump version");
        assert_eq!(first_json.as_ref(), second_json.as_ref());
    }

    #[test]
    fn publish_live_graph_publishes_when_tick_changes() {
        let host = AgentHost::builder(1).build().unwrap();
        let (_driver, hub) = gb_driver(&host);
        let _guard = GraphSubscriberGuard::try_acquire(&hub).expect("subscriber 1");

        hub.session_tick.store(5, Ordering::Release);
        hub.publish_live_graph(host.graph());
        let v1 = hub.graph_state.lock().unwrap().version;

        hub.session_tick.store(6, Ordering::Release);
        hub.publish_live_graph(host.graph());
        let (v2, tick2) = {
            let g = hub.graph_state.lock().unwrap();
            (g.version, g.live.as_ref().unwrap().tick)
        };
        assert_eq!(v2, v1 + 1);
        assert_eq!(tick2, 6);
    }

    #[test]
    fn llm_config_endpoint_configures_ram_session_without_leaking_key_in_state() {
        let host = AgentHost::builder(1).build().unwrap();
        let handle = LlmProfileHandle::new_unconfigured(&[], false, String::new());
        let (driver, hub) = gb_driver(&host);
        let driver = driver.with_llm_profile(handle.clone());
        let token = hub.api_key.clone();

        // Initially unconfigured.
        driver
            .inner
            .lock()
            .unwrap()
            .publish_snapshot(host.graph(), true);
        let (st0, _) = in_memory_exchange(
            &hub,
            &format!(
                "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\n\r\n"
            ),
        );
        assert!(st0.starts_with("HTTP/1.1 200 OK"), "{st0}");
        assert!(st0.contains("\"llm_configured\":false"), "{st0}");

        // Reject unofficial remote host with key when allow_custom_auth_host is false.
        let bad_body = r#"{"action":"configure","provider":"openai","model":"gpt-4.1-mini","api_base":"https://evil.example/v1","api_key":"sk-ram-secret-999","allow_custom_auth_host":false}"#;
        let (bad_res, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/llm/config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{bad_body}",
                bad_body.len()
            ),
        );
        assert!(bad_res.starts_with("HTTP/1.1 400 Bad Request"), "{bad_res}");
        assert!(!handle.is_configured());

        // Configure valid session target in RAM.
        let ok_body = r#"{"action":"configure","provider":"openai","model":"gpt-4.1-mini","api_base":"http://127.0.0.1:11434/v1","api_key":"sk-ram-secret-999","effort":"medium"}"#;
        let (ok_res, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/llm/config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{ok_body}",
                ok_body.len()
            ),
        );
        assert!(ok_res.starts_with("HTTP/1.1 200 OK"), "{ok_res}");
        assert!(
            !ok_res.contains("sk-ram-secret-999"),
            "response must never echo key"
        );
        assert!(handle.is_configured());

        // Snapshot reflects configured=true and NEVER leaks the RAM key or api_key_env.
        driver
            .inner
            .lock()
            .unwrap()
            .publish_snapshot(host.graph(), true);
        let (st1, _) = in_memory_exchange(
            &hub,
            &format!(
                "GET /api/v1/state HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\n\r\n"
            ),
        );
        assert!(st1.starts_with("HTTP/1.1 200 OK"), "{st1}");
        assert!(st1.contains("\"llm_configured\":true"), "{st1}");
        assert!(st1.contains("\"llm_has_key\":true"), "{st1}");
        assert!(
            !st1.contains("sk-ram-secret-999"),
            "state must never leak RAM api_key"
        );
        assert!(
            !st1.contains("api_key_env"),
            "state must never leak api_key_env"
        );
        assert!(
            st1.contains("\"llm_presets\":["),
            "state must expose provider presets: {st1}"
        );
        assert!(
            st1.contains("\"llm_remembered\":"),
            "state must expose the remembered non-secret selection: {st1}"
        );
        assert!(
            st1.contains("\"id\":\"opencode-go\""),
            "OpenCode Go preset must be exposed: {st1}"
        );

        // Model listing action works against a loopback OpenAI-compatible server
        // (keyless) and never echoes the session key.
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(req.starts_with("GET /v1/models "), "{req}");
            let body = r#"{"data":[{"id":"qwen2.5-coder:14b"},{"id":"llama3:8b"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let list_body = format!(
            r#"{{"action":"list_models","provider":"openai","api_base":"http://{addr}/v1"}}"#
        );
        let (list_res, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/llm/config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{list_body}",
                list_body.len()
            ),
        );
        assert!(list_res.starts_with("HTTP/1.1 200 OK"), "{list_res}");
        assert!(list_res.contains("qwen2.5-coder:14b"), "{list_res}");
        assert!(list_res.contains("llama3:8b"), "{list_res}");
        assert!(!list_res.contains("sk-ram-secret-999"), "{list_res}");
        server.join().unwrap();

        // Known official OpenAI-compatible presets (OpenRouter/OpenCode) do not
        // require the arbitrary custom-host opt-in when configured with a key.
        let or_body = r#"{"action":"configure","provider":"openai","model":"openai/gpt-4o-mini","api_base":"https://openrouter.ai/api/v1","api_key":"or-ram-key-123"}"#;
        let (or_res, _) = in_memory_exchange(
            &hub,
            &format!(
                "POST /api/v1/llm/config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{or_body}",
                or_body.len()
            ),
        );
        assert!(or_res.starts_with("HTTP/1.1 200 OK"), "{or_res}");
        assert!(!or_res.contains("or-ram-key-123"), "{or_res}");
    }
}

//! Arnés de pruebas de navegador con Chrome headless (D-12: sin Node, sin npm, sin crates nuevos).
//!
//! - Nivel H (`dump_dom`, `run_level_h`): páginas HTML aisladas en `open-onyx/web/tests/*.html`
//!   con la CSP de producción copiada en `<meta http-equiv="Content-Security-Policy">`.
//! - Nivel C (`Cdp`, `#[cfg(unix)]`): Chrome DevTools Protocol sobre `--remote-debugging-pipe`
//!   contra un `openonyx serve` real (`ServeGuard`).
#![allow(dead_code)]

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

static PROFILE_COUNTER: AtomicU64 = AtomicU64::new(0);

const CHROME_CANDIDATES: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chrome",
];

const LEVEL_H_TIMEOUT: Duration = Duration::from_secs(30);

/// Flags herméticos comunes a todo Chrome headless del arnés: evitan que
/// actualizaciones, sync, extensiones o `/dev/shm` pequeno bloqueen el arranque
/// en runners CI con poca CPU/memoria.
const CHROME_HERMETIC_FLAGS: &[&str] = &[
    "--disable-gpu",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-sync",
    "--disable-extensions",
    "--disable-dev-shm-usage",
    "--no-first-run",
    "--no-default-browser-check",
];

/// Directorio temporal `--user-data-dir` borrado en `Drop`.
struct TempProfileDir(PathBuf);

impl TempProfileDir {
    fn new(tag: &str) -> Result<Self, String> {
        let n = PROFILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "onyx_chrome_{tag}_{}_{n}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).map_err(|e| {
            format!(
                "failed to create temp chrome profile `{}`: {e}",
                path.display()
            )
        })?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempProfileDir {
    fn drop(&mut self) {
        // En Windows Chrome puede tardar unos milisegundos en soltar ficheros de perfil.
        for _ in 0..5 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Descubre el ejecutable de Chrome/Chromium siguiendo la regla de `ci-front-browser-tests`:
/// 1. `ONYX_CHROME` si está definida y no vacía.
/// 2. Primero de `google-chrome`, `google-chrome-stable`, `chromium`, `chrome` en `PATH`.
/// 3. Rutas estándar de instalación (macOS y Windows).
pub fn find_chrome() -> Option<PathBuf> {
    let onyx_chrome = std::env::var_os("ONYX_CHROME");
    let path_var = std::env::var_os("PATH");
    let fallbacks = default_fallback_paths();
    find_chrome_in(onyx_chrome.as_deref(), path_var.as_deref(), &fallbacks)
}

/// Versión pura/inyectable de [`find_chrome`] para tests deterministas con un `PATH` falso.
pub fn find_chrome_in(
    onyx_chrome: Option<&OsStr>,
    path_var: Option<&OsStr>,
    fallback_paths: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(explicit) = onyx_chrome {
        if !explicit.is_empty() {
            return Some(PathBuf::from(explicit));
        }
    }

    if let Some(paths) = path_var {
        let dirs: Vec<PathBuf> = std::env::split_paths(paths).collect();
        for candidate in CHROME_CANDIDATES {
            for dir in &dirs {
                let p = dir.join(candidate);
                if is_runnable_file(&p) {
                    return Some(p);
                }
                #[cfg(windows)]
                {
                    let p_exe = dir.join(format!("{candidate}.exe"));
                    if is_runnable_file(&p_exe) {
                        return Some(p_exe);
                    }
                }
            }
        }
    }

    for fb in fallback_paths {
        if is_runnable_file(fb) {
            return Some(fb.clone());
        }
    }

    None
}

fn default_fallback_paths() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut out = vec![PathBuf::from(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    )];
    #[cfg(windows)]
    {
        out.push(PathBuf::from(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ));
        out.push(PathBuf::from(
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            out.push(
                PathBuf::from(local)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe"),
            );
        }
    }
    out
}

fn is_runnable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Regla skip/require testeable sin tocar el entorno del proceso.
pub fn resolve_chrome_or_skip(
    found: Option<PathBuf>,
    required: bool,
) -> Result<Option<PathBuf>, String> {
    match found {
        Some(path) => Ok(Some(path)),
        None if required => Err(
            "Chrome/Chromium browser not found (ONYX_REQUIRE_CHROME=1); install Google Chrome or set ONYX_CHROME"
                .to_string(),
        ),
        None => {
            println!("SKIP: no chrome");
            Ok(None)
        }
    }
}

/// Devuelve `Some(path)` si Chrome está disponible, `None` (imprimiendo `SKIP: no chrome`) si falta
/// en local, o hace `panic!` cuando `ONYX_REQUIRE_CHROME=1`.
pub fn require_chrome_or_skip() -> Option<PathBuf> {
    let required = std::env::var("ONYX_REQUIRE_CHROME").as_deref() == Ok("1");
    match resolve_chrome_or_skip(find_chrome(), required) {
        Ok(opt) => opt,
        Err(msg) => panic!("{msg}"),
    }
}

/// Flags adicionales procedentes de `ONYX_CHROME_FLAGS` (separados por espacios).
pub fn extra_chrome_flags() -> Vec<String> {
    std::env::var("ONYX_CHROME_FLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Convierte una ruta local en URL `file:///...` compatible con Unix y Windows.
pub fn file_url(path: &Path, query: Option<&str>) -> Result<String, String> {
    let canon = fs::canonicalize(path)
        .map_err(|e| format!("failed to canonicalize `{}`: {e}", path.display()))?;
    let raw = canon.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let slash = stripped.replace('\\', "/");
    let mut url = if slash.starts_with('/') {
        format!("file://{slash}")
    } else {
        format!("file:///{slash}")
    };
    if let Some(q) = query {
        url.push('?');
        url.push_str(q);
    }
    Ok(url)
}

/// Nivel H: ejecuta Chrome headless con `--dump-dom` y devuelve el HTML volcado.
pub fn dump_dom(chrome: &Path, url: &str) -> Result<String, String> {
    let profile = TempProfileDir::new("level_h")?;
    let mut cmd = Command::new(chrome);
    cmd.arg("--headless=new")
        .args(CHROME_HERMETIC_FLAGS)
        .arg("--virtual-time-budget=5000")
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .args(extra_chrome_flags())
        .arg("--dump-dom")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn Chrome `{}`: {e}", chrome.display()))?;

    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");

    let t_out = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let t_err = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + LEVEL_H_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let err_out = t_err.join().unwrap_or_default();
                    return Err(format!(
                        "Chrome --dump-dom timed out after {LEVEL_H_TIMEOUT:?} for {url}; stderr: {err_out}"
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("wait failed for Chrome --dump-dom: {e}"));
            }
        }
    };

    let dom = t_out.join().unwrap_or_default();
    let err_out = t_err.join().unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "Chrome --dump-dom exited with {status} for {url}; stderr: {err_out}"
        ));
    }
    Ok(dom)
}

/// Extrae y parsea el JSON dentro de `<pre id="result">…</pre>`.
pub fn extract_result_json(dom: &str) -> Result<Value, String> {
    let marker = r#"<pre id="result""#;
    let start_tag = dom.find(marker).ok_or_else(|| {
        format!(
            "missing `<pre id=\"result\">` in dumped DOM (len={})",
            dom.len()
        )
    })?;
    let after_marker = &dom[start_tag + marker.len()..];
    let gt = after_marker
        .find('>')
        .ok_or_else(|| "malformed `<pre id=\"result\">` opening tag".to_string())?;
    let body_start = &after_marker[gt + 1..];
    let end = body_start
        .find("</pre>")
        .ok_or_else(|| "missing closing `</pre>` for `#result`".to_string())?;
    let raw = unescape_html_entities(body_start[..end].trim());
    if raw.is_empty() {
        return Err("`<pre id=\"result\">` is empty (page script did not write JSON)".to_string());
    }
    serde_json::from_str(&raw)
        .map_err(|e| format!("invalid JSON inside `<pre id=\"result\">`: {e}; raw={raw:?}"))
}

fn unescape_html_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Ejecuta una página de Nivel H y falla si `ok != true` o si hubo violaciones CSP.
pub fn run_level_h(chrome: &Path, url: &str) -> Result<Value, String> {
    let dom = dump_dom(chrome, url)?;
    let result = extract_result_json(&dom)?;
    let violations = result
        .get("cspViolations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let ok = result.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if !violations.is_empty() || !ok {
        return Err(format!(
            "level H test page failed (ok={ok}, cspViolations={}): {result}",
            violations.len()
        ));
    }
    Ok(result)
}

/// Nivel C (`#[cfg(unix)]`): cliente mínimo de Chrome DevTools Protocol sobre
/// `--remote-debugging-pipe` (JSON terminado en NUL en fd 3/4, sin WebSocket ni crates nuevos).
#[cfg(unix)]
pub struct Cdp {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    rx: std::sync::mpsc::Receiver<Result<Value, String>>,
    buffered_events: std::collections::VecDeque<Value>,
    next_id: u64,
    session_id: Option<String>,
    profile: TempProfileDir,
}

#[cfg(unix)]
impl Cdp {
    /// Margen amplio para que Chrome arranque bajo carga en runners CI.
    const CALL_TIMEOUT: Duration = Duration::from_secs(60);

    /// Lanza Chrome headless conectado por `--remote-debugging-pipe` (fd 3 ← stdin, fd 4 → stdout;
    /// fd 0 y fd 1 de Chrome van a `/dev/null` tras duplicar los pipes para no contaminar el stream).
    pub fn launch(chrome: &Path) -> Result<Self, String> {
        let profile = TempProfileDir::new("level_c")?;
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(r#"exec "$0" "$@" 3<&0 4>&1 0</dev/null 1>/dev/null"#)
            .arg(chrome)
            .arg("--headless=new")
            .args(CHROME_HERMETIC_FLAGS)
            .arg("--remote-debugging-pipe")
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .args(extra_chrome_flags())
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn Chrome CDP `{}`: {e}", chrome.display()))?;

        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");

        // Drenar stderr en segundo plano para evitar bloqueos del proceso hijo.
        std::thread::spawn(move || {
            let mut sink = Vec::new();
            let _ = stderr.read_to_end(&mut sink);
        });

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let mut reader = std::io::BufReader::new(stdout);
            let mut frame = Vec::new();
            loop {
                frame.clear();
                match reader.read_until(0, &mut frame) {
                    Ok(0) => break,
                    Ok(_) => {
                        if frame.last() == Some(&0) {
                            frame.pop();
                        }
                        if frame.is_empty() {
                            continue;
                        }
                        let parsed = serde_json::from_slice::<Value>(&frame).map_err(|e| {
                            format!(
                                "invalid CDP JSON frame: {e}; raw={:?}",
                                String::from_utf8_lossy(&frame)
                            )
                        });
                        if tx.send(parsed).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(format!("CDP pipe read error: {e}")));
                        break;
                    }
                }
            }
        });

        let mut cdp = Self {
            child,
            stdin: Some(stdin),
            rx,
            buffered_events: std::collections::VecDeque::new(),
            next_id: 1,
            session_id: None,
            profile,
        };

        // Crear y adjuntar una pestaña limpia en modo flatten para comandos Page/Runtime.
        let created = cdp.call(
            "Target.createTarget",
            serde_json::json!({ "url": "about:blank" }),
        )?;
        let target_id = created
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Target.createTarget missing targetId: {created}"))?
            .to_string();
        let attached = cdp.call(
            "Target.attachToTarget",
            serde_json::json!({ "targetId": target_id, "flatten": true }),
        )?;
        let session_id = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Target.attachToTarget missing sessionId: {attached}"))?
            .to_string();
        cdp.session_id = Some(session_id);
        cdp.call_session("Page.enable", serde_json::json!({}))?;
        cdp.call_session("Runtime.enable", serde_json::json!({}))?;

        Ok(cdp)
    }

    /// Lanza Chrome CDP y navega a `url` esperando `Page.loadEventFired`.
    pub fn launch_at(chrome: &Path, url: &str) -> Result<Self, String> {
        let mut cdp = Self::launch(chrome)?;
        cdp.navigate(url)?;
        Ok(cdp)
    }

    pub fn user_data_dir(&self) -> &Path {
        self.profile.path()
    }

    /// Navega la pestaña activa a `url` y espera a `Page.loadEventFired`.
    pub fn navigate(&mut self, url: &str) -> Result<(), String> {
        self.buffered_events.clear();
        let nav = self.call_session("Page.navigate", serde_json::json!({ "url": url }))?;
        if let Some(err) = nav.get("errorText").and_then(Value::as_str) {
            return Err(format!("Page.navigate({url}) failed: {err}"));
        }
        self.wait_event("Page.loadEventFired", Self::CALL_TIMEOUT)?;
        Ok(())
    }

    /// Envía un comando CDP a nivel de navegador y devuelve `result`.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.call_inner(None, method, params)
    }

    /// Envía un comando CDP dentro de la sesión de página adjunta y devuelve `result`.
    pub fn call_session(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let sid = self
            .session_id
            .clone()
            .ok_or_else(|| "no attached CDP page session".to_string())?;
        self.call_inner(Some(&sid), method, params)
    }

    fn call_inner(
        &mut self,
        session_id: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        use std::io::Write;

        let id = self.next_id;
        self.next_id += 1;

        let mut msg = serde_json::Map::new();
        msg.insert("id".to_string(), Value::from(id));
        msg.insert("method".to_string(), Value::from(method));
        msg.insert("params".to_string(), params);
        if let Some(sid) = session_id {
            msg.insert("sessionId".to_string(), Value::from(sid));
        }

        let mut bytes = serde_json::to_vec(&Value::Object(msg))
            .map_err(|e| format!("failed to serialize CDP call {method}: {e}"))?;
        bytes.push(0);

        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "CDP stdin already closed".to_string())?;
        stdin
            .write_all(&bytes)
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("failed to write CDP call {method}: {e}"))?;

        let timeout = Self::CALL_TIMEOUT;
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!(
                    "CDP call `{method}` (id={id}) timed out after {timeout:?}"
                ));
            }
            let frame = match self.rx.recv_timeout(remaining) {
                Ok(Ok(frame)) => frame,
                Ok(Err(e)) => {
                    return Err(format!("CDP call `{method}` (id={id}) recv error: {e}"));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "CDP call `{method}` (id={id}) timed out after {timeout:?}"
                    ));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(format!(
                        "CDP pipe closed while waiting for `{method}` (id={id})"
                    ));
                }
            };
            if frame.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = frame.get("error") {
                    return Err(format!("CDP call `{method}` returned error: {err}"));
                }
                return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
            }
            if frame.get("method").is_some() {
                self.buffered_events.push_back(frame);
            }
        }
    }

    /// Espera un evento CDP concreto (revisando primero la cola ya recibida) hasta `timeout`.
    pub fn wait_event(&mut self, method: &str, timeout: Duration) -> Result<Value, String> {
        if let Some(pos) = self
            .buffered_events
            .iter()
            .position(|ev| ev.get("method").and_then(Value::as_str) == Some(method))
        {
            return Ok(self.buffered_events.remove(pos).unwrap());
        }

        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("timed out waiting for CDP event `{method}`"));
            }
            let frame = self
                .rx
                .recv_timeout(remaining)
                .map_err(|e| format!("error waiting for CDP event `{method}`: {e}"))??;
            if frame.get("method").and_then(Value::as_str) == Some(method) {
                return Ok(frame);
            }
            if frame.get("method").is_some() {
                self.buffered_events.push_back(frame);
            }
        }
    }

    /// Evalúa una expresión JS en la página activa y devuelve `result.value`.
    pub fn eval(&mut self, expression: &str) -> Result<Value, String> {
        let res = self.call_session(
            "Runtime.evaluate",
            serde_json::json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": true
            }),
        )?;
        if let Some(exc) = res.get("exceptionDetails") {
            return Err(format!("JS exception in Runtime.evaluate: {exc}"));
        }
        Ok(res
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// Drena los eventos CDP acumulados hasta el momento sin bloquear.
    pub fn drain_events(&mut self) -> Vec<Value> {
        let mut out: Vec<Value> = self.buffered_events.drain(..).collect();
        while let Ok(Ok(frame)) = self.rx.try_recv() {
            if frame.get("method").is_some() {
                out.push(frame);
            }
        }
        out
    }
}

#[cfg(unix)]
impl Drop for Cdp {
    fn drop(&mut self) {
        use std::io::Write;
        // Pedir cierre limpio por CDP para que Chrome cierre también sus procesos auxiliares.
        if let Some(mut stdin) = self.stdin.take() {
            let close_msg = br#"{"id":999999,"method":"Browser.close","params":{}}"#;
            let _ = stdin.write_all(close_msg);
            let _ = stdin.write_all(&[0]);
            let _ = stdin.flush();
            drop(stdin);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

//! Vista de solo lectura de cambios del workspace respecto a Git (`onyx.web.workspace.v1`).
//!
//! Implementación pura sobre `std` + `serde`/`serde_json`/`blake3` (0 crates nuevos, 0 `unsafe`):
//! - [`GitRunner`]: ejecuta `git` con entorno limpio, overrides `-c` defensivos, tiempo límite
//!   y tope duro de stdout/stderr.
//! - [`compute_status`]: calcula el estado live del workspace relativo a `HEAD` (o al árbol vacío),
//!   confinado a `workspace_root`, ocultando secretos/ignorados/denegados sin seguir symlinks ni
//!   abrir ficheros no regulares.
//! - [`WorkspaceWatch`]: hilo en segundo plano (`onyx-ws-watch`) con identidad `(boot, rev)`
//!   guiada por digest `blake3` y mutex compartido para procesos `git` del panel.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use onyx_workspace::{
    PermissionDecision, RecordedEffect, WorkspacePolicy, is_secret_like_rel_path, scrub_secrets,
};
use serde::Serialize;

pub const MAX_WS_FILES: usize = 2000;
pub const MAX_WS_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_WS_DIFF_BYTES: usize = 64 * 1024;
pub const MAX_WS_DIFF_LINES: usize = 2000;
pub const MAX_WS_LINE_CHARS: usize = 2000;
pub const WS_GIT_TIMEOUT_MS: u64 = 5000;
pub const WS_GIT_MAX_OUTPUT: usize = 1024 * 1024;
pub const WS_GIT_MAX_STDERR: usize = 16 * 1024;
pub const WS_FRESH_WAIT_MS: u64 = 6000;
pub const WS_TICK_MIN_INTERVAL_MS: u64 = 1000;
pub const WS_HISTORY_CAP: usize = 128;
pub const WS_TICK_CACHE: usize = 8;
pub const WS_REDACTION_MARK: &str = "██ redacted";

const BINARY_SNIFF_BYTES: usize = 8192;
const GIT_POLL_INTERVAL: Duration = Duration::from_millis(10);
const GIT_PIPE_DRAIN_GRACE: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct GitRunner {
    root: PathBuf,
    timeout: Duration,
    max_stdout: usize,
    max_stderr: usize,
    path_override: Option<OsString>,
}

#[derive(Debug)]
pub struct GitOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GitFailure {
    Missing,
    Timeout,
    OutputCap,
    Exit { code: i32, stderr: String },
}

impl GitRunner {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            timeout: Duration::from_millis(WS_GIT_TIMEOUT_MS),
            max_stdout: WS_GIT_MAX_OUTPUT,
            max_stderr: WS_GIT_MAX_STDERR,
            path_override: None,
        }
    }

    pub fn with_limits(
        root: PathBuf,
        timeout: Duration,
        max_stdout: usize,
        max_stderr: usize,
    ) -> Self {
        Self {
            root,
            timeout,
            max_stdout,
            max_stderr,
            path_override: None,
        }
    }

    pub fn with_path_override(mut self, path: OsString) -> Self {
        self.path_override = Some(path);
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn run(&self, args: &[&str]) -> Result<GitOutput, GitFailure> {
        let effective_path = self
            .path_override
            .clone()
            .or_else(|| std::env::var_os("PATH"));
        let git_bin = match effective_path.as_deref() {
            Some(path_val) => resolve_git_in_path(path_val).ok_or(GitFailure::Missing)?,
            None => return Err(GitFailure::Missing),
        };

        let mut cmd = Command::new(&git_bin);
        cmd.env_clear();
        if let Some(ref path_val) = effective_path {
            cmd.env("PATH", path_val);
        }
        if let Some(home) = std::env::var_os("HOME") {
            cmd.env("HOME", home);
        }
        #[cfg(windows)]
        {
            if let Some(sys_root) = std::env::var_os("SystemRoot") {
                cmd.env("SystemRoot", sys_root);
            }
            if let Some(temp) = std::env::var_os("TEMP") {
                cmd.env("TEMP", temp);
            }
        }
        cmd.env("LANG", "C")
            .env("LC_ALL", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_PAGER", "cat")
            .env("GIT_NO_LAZY_FETCH", "1")
            // Los paths que llegan de la query se pasan tras `--`, pero Git
            // sigue interpretando ahí la pathspec magic (`:(top)…`, `:!…`) y
            // los globs: forzamos pathspecs literales para que un fichero con
            // nombre mágico no pueda resolver a otro (p. ej. `.env`).
            .env("GIT_LITERAL_PATHSPECS", "1");

        // No usar `-c diff.external=`: Git interpreta el valor vacío como un
        // comando a ejecutar ("cannot run : No such file or directory"). Para
        // cualquier `git diff` inyectamos `--no-ext-diff`/`--no-textconv`, que
        // desactivan el diff externo del repositorio/config sin ejecutarlo.
        cmd.args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "color.ui=false",
        ]);
        if args.first() == Some(&"diff") {
            cmd.arg("diff");
            if !args.iter().any(|a| *a == "--no-ext-diff") {
                cmd.arg("--no-ext-diff");
            }
            if !args.iter().any(|a| *a == "--no-textconv") {
                cmd.arg("--no-textconv");
            }
            cmd.args(&args[1..]);
        } else {
            cmd.args(args);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(&self.root);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(GitFailure::Missing),
            Err(e) => {
                return Err(GitFailure::Exit {
                    code: -1,
                    stderr: format!("spawn git failed: {e}"),
                });
            }
        };

        let capped = Arc::new(AtomicBool::new(false));
        let stdout_rx =
            spawn_bounded_reader(child.stdout.take(), self.max_stdout, Arc::clone(&capped));
        let stderr_rx =
            spawn_bounded_reader(child.stderr.take(), self.max_stderr, Arc::clone(&capped));

        let deadline = Instant::now() + self.timeout;
        let status = loop {
            if capped.load(Ordering::Acquire) {
                kill_child_tree(&mut child);
                return Err(GitFailure::OutputCap);
            }
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(GIT_POLL_INTERVAL);
                }
                Ok(None) => {
                    kill_child_tree(&mut child);
                    return Err(GitFailure::Timeout);
                }
                Err(e) => {
                    kill_child_tree(&mut child);
                    return Err(GitFailure::Exit {
                        code: -1,
                        stderr: format!("wait git failed: {e}"),
                    });
                }
            }
        };

        let drain_deadline = Instant::now() + GIT_PIPE_DRAIN_GRACE;
        let stdout = match recv_bounded(&stdout_rx, drain_deadline) {
            Ok((buf, hit_cap)) => {
                if hit_cap || capped.load(Ordering::Acquire) {
                    return Err(GitFailure::OutputCap);
                }
                buf
            }
            Err(()) => return Err(GitFailure::Timeout),
        };
        let stderr = match recv_bounded(&stderr_rx, drain_deadline) {
            Ok((buf, hit_cap)) => {
                if hit_cap || capped.load(Ordering::Acquire) {
                    return Err(GitFailure::OutputCap);
                }
                buf
            }
            Err(()) => return Err(GitFailure::Timeout),
        };

        if !status.success() {
            return Err(GitFailure::Exit {
                code: status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&stderr).into_owned(),
            });
        }

        Ok(GitOutput { stdout, stderr })
    }
}

fn resolve_git_in_path(path_val: &std::ffi::OsStr) -> Option<PathBuf> {
    #[cfg(windows)]
    let names = ["git.exe", "git.cmd", "git.bat", "git"];
    #[cfg(not(windows))]
    let names = ["git"];

    for dir in std::env::split_paths(path_val) {
        for name in names {
            let candidate = dir.join(name);
            let Ok(meta) = fs::metadata(&candidate) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o111 == 0 {
                    continue;
                }
            }
            return Some(candidate);
        }
    }
    None
}

fn spawn_bounded_reader<R: Read + Send + 'static>(
    pipe: Option<R>,
    cap: usize,
    capped: Arc<AtomicBool>,
) -> mpsc::Receiver<(Vec<u8>, bool)> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut hit_cap = false;
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        if buf.len().saturating_add(n) > cap {
                            hit_cap = true;
                            capped.store(true, Ordering::Release);
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    Err(_) => break,
                }
            }
        }
        let _ = tx.send((buf, hit_cap));
    });
    rx
}

fn recv_bounded(
    rx: &mpsc::Receiver<(Vec<u8>, bool)>,
    deadline: Instant,
) -> Result<(Vec<u8>, bool), ()> {
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(v) => Ok(v),
        Err(mpsc::RecvTimeoutError::Disconnected) => Ok((Vec::new(), false)),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(()),
    }
}

fn kill_child_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsView {
    Live,
    Tick {
        tick: u64,
        resolved_tick: u64,
        approx: bool,
        base: String,
        tree: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WsStatus {
    Added,
    Modified,
    Deleted,
    TypeChanged,
}

impl WsStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Deleted => "deleted",
            Self::TypeChanged => "type_changed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WsKind {
    Text,
    Binary,
    Symlink,
    TooLarge,
}

impl WsKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Binary => "binary",
            Self::Symlink => "symlink",
            Self::TooLarge => "too_large",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WsFile {
    pub path: String,
    pub status: WsStatus,
    pub kind: WsKind,
    pub size: Option<u64>,
    pub added: Option<u64>,
    pub removed: Option<u64>,
    pub fp: String,
    pub untracked: bool,
    pub staged: bool,
    #[serde(skip_serializing)]
    mtime_ns: Option<i128>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusResult {
    pub available: bool,
    pub reason: Option<&'static str>,
    pub base: &'static str,
    pub head_oid: Option<String>,
    pub files: Vec<WsFile>,
    pub total: u64,
    pub truncated: bool,
    pub hidden: u64,
    pub digest: [u8; 32],
}

impl StatusResult {
    pub fn unavailable(reason: &'static str) -> Self {
        let mut res = Self {
            available: false,
            reason: Some(reason),
            base: "",
            head_oid: None,
            files: Vec::new(),
            total: 0,
            truncated: false,
            hidden: 0,
            digest: [0u8; 32],
        };
        res.digest = compute_digest(&res);
        res
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NumstatEntry {
    binary: bool,
    added: Option<u64>,
    removed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TickResolution {
    /// No later checkpoint exists and `requested_tick >= present_tick`: serve live view.
    Live,
    /// Resolved to the first recorded checkpoint strictly after `requested_tick`.
    Resolved(WsView),
    /// Unavailable (`"no_checkpoint"` or `"git_error"` on malformed recorded SHA).
    Unavailable(&'static str),
}

/// Valida un identificador de objeto Git hexadecimal minúsculo (SHA-1 de 40 o SHA-256 de 64).
pub fn is_valid_git_sha(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Resuelve de forma pura qué vista de workspace corresponde al `requested_tick`:
/// escoge el primer efecto grabado con `tick > requested_tick` y `tree_sha` no vacío
/// ordenado por `(tick, id)` — exactamente el árbol que restauraría `/rewind` al mismo tick.
pub fn resolve_tick_view(
    effects: &[RecordedEffect],
    requested_tick: u64,
    present_tick: u64,
) -> TickResolution {
    let mut later_with_tree: Vec<&RecordedEffect> = effects
        .iter()
        .filter(|e| {
            e.tick > requested_tick
                && e.tree_sha
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty())
        })
        .collect();
    later_with_tree.sort_by_key(|e| (e.tick, e.id.0));

    let Some(chosen) = later_with_tree.first().copied() else {
        return if requested_tick >= present_tick {
            TickResolution::Live
        } else {
            TickResolution::Unavailable("no_checkpoint")
        };
    };

    let tree = chosen
        .tree_sha
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    if !is_valid_git_sha(tree) {
        return TickResolution::Unavailable("git_error");
    }

    let base = chosen
        .head_sha
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    if !base.is_empty() && !is_valid_git_sha(base) {
        return TickResolution::Unavailable("git_error");
    }

    let resolved_tick = chosen.tick;
    let approx = effects.iter().any(|e| {
        e.tick > requested_tick
            && e.tick <= resolved_tick
            && e.tool != "fs_write"
            && e.tool != "fs_edit"
            && e.tool != "fs_delete"
            && e.tool != "fs_batch_edit"
    });

    TickResolution::Resolved(WsView::Tick {
        tick: requested_tick,
        resolved_tick,
        approx,
        base: base.to_string(),
        tree: tree.to_string(),
    })
}

/// Calcula el estado de ficheros modificados/añadidos/borrados respecto a Git.
pub fn compute_status(
    runner: &GitRunner,
    policy: Option<&WorkspacePolicy>,
    view: &WsView,
) -> StatusResult {
    match view {
        WsView::Live => compute_live_status(runner, policy),
        WsView::Tick { base, tree, .. } => compute_tick_status(runner, policy, base, tree),
    }
}

fn compute_tick_file_fp(tree: &str, path: &str, status: WsStatus) -> String {
    let mut h = blake3::Hasher::new();
    h.update(tree.as_bytes());
    h.update(b"\0");
    h.update(path.as_bytes());
    h.update(b"\0");
    h.update(status.as_str().as_bytes());
    let hex = h.finalize().to_hex();
    hex.as_str()[..16].to_string()
}

pub fn tick_view_id(boot: &str, tree: &str) -> String {
    let hex = blake3::hash(tree.as_bytes()).to_hex();
    format!("tick:{boot}:{}", &hex.as_str()[..16])
}

fn compute_tick_status(
    runner: &GitRunner,
    policy: Option<&WorkspacePolicy>,
    recorded_base: &str,
    tree_sha: &str,
) -> StatusResult {
    if !is_valid_git_sha(tree_sha)
        || (!recorded_base.is_empty() && !is_valid_git_sha(recorded_base))
    {
        return StatusResult::unavailable("git_error");
    }

    match runner.run(&["rev-parse", "--is-inside-work-tree"]) {
        Ok(out) => {
            if std::str::from_utf8(&out.stdout).map(str::trim) != Ok("true") {
                return StatusResult::unavailable("not_git");
            }
        }
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(GitFailure::Timeout | GitFailure::OutputCap) => {
            return StatusResult::unavailable("git_error");
        }
        Err(GitFailure::Exit { .. }) => return StatusResult::unavailable("not_git"),
    }

    let (base_label, head_oid, base_oid) = if recorded_base.is_empty() {
        match runner.run(&["hash-object", "-t", "tree", "--stdin"]) {
            Ok(out) => {
                let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if oid.is_empty() {
                    return StatusResult::unavailable("git_error");
                }
                ("empty-tree", None, oid)
            }
            Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
            Err(_) => return StatusResult::unavailable("git_error"),
        }
    } else {
        (
            "HEAD",
            Some(recorded_base.to_string()),
            recorded_base.to_string(),
        )
    };

    let name_status_out = match runner.run(&[
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        &base_oid,
        tree_sha,
        "--",
        ".",
    ]) {
        Ok(o) => o,
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(_) => return StatusResult::unavailable("git_error"),
    };

    let numstat_out = match runner.run(&[
        "diff",
        "--numstat",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        &base_oid,
        tree_sha,
        "--",
        ".",
    ]) {
        Ok(o) => o,
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(_) => return StatusResult::unavailable("git_error"),
    };

    let tracked_statuses = parse_name_status_z(&name_status_out.stdout);
    let numstats = parse_numstat_z(&numstat_out.stdout);

    let mut hidden: u64 = 0;
    let mut visible: Vec<WsFile> = Vec::new();
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();

    for (raw_path, status) in tracked_statuses {
        let Ok(rel_str) = std::str::from_utf8(&raw_path) else {
            hidden += 1;
            continue;
        };
        let norm = normalize_rel_path(rel_str);
        if norm.is_empty() {
            continue;
        }
        if is_hidden_path(runner.root(), &norm, policy) {
            hidden += 1;
            continue;
        }
        if !seen_paths.insert(norm.clone()) {
            continue;
        }

        let ns = numstats.get(&raw_path);
        let is_bin = ns.is_some_and(|n| n.binary);
        let (kind, added, removed) = if is_bin {
            (WsKind::Binary, None, None)
        } else {
            (
                WsKind::Text,
                ns.and_then(|n| n.added),
                ns.and_then(|n| n.removed),
            )
        };
        let fp = compute_tick_file_fp(tree_sha, &norm, status);
        visible.push(WsFile {
            path: norm,
            status,
            kind,
            size: None,
            added,
            removed,
            fp,
            untracked: false,
            staged: false,
            mtime_ns: None,
        });
    }

    visible.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    let total = visible.len() as u64;
    let truncated = visible.len() > MAX_WS_FILES;
    if truncated {
        visible.truncate(MAX_WS_FILES);
    }

    let mut res = StatusResult {
        available: true,
        reason: None,
        base: base_label,
        head_oid,
        files: visible,
        total,
        truncated,
        hidden,
        digest: [0u8; 32],
    };
    res.digest = compute_digest(&res);
    res
}

fn compute_live_status(runner: &GitRunner, policy: Option<&WorkspacePolicy>) -> StatusResult {
    // 1. Verificar que estamos dentro de un árbol de trabajo git.
    match runner.run(&["rev-parse", "--is-inside-work-tree"]) {
        Ok(out) => {
            if std::str::from_utf8(&out.stdout).map(str::trim) != Ok("true") {
                return StatusResult::unavailable("not_git");
            }
        }
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(GitFailure::Timeout | GitFailure::OutputCap) => {
            return StatusResult::unavailable("git_error");
        }
        Err(GitFailure::Exit { .. }) => return StatusResult::unavailable("not_git"),
    }

    // 2. Resolver base: `HEAD` o árbol vacío calculado con `git hash-object`.
    let (base, head_oid, base_oid) =
        match runner.run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]) {
            Ok(out) => {
                let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if oid.is_empty() {
                    return StatusResult::unavailable("git_error");
                }
                ("HEAD", Some(oid.clone()), oid)
            }
            Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
            Err(GitFailure::Timeout | GitFailure::OutputCap) => {
                return StatusResult::unavailable("git_error");
            }
            Err(GitFailure::Exit { .. }) => {
                match runner.run(&["hash-object", "-t", "tree", "--stdin"]) {
                    Ok(out) => {
                        let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if oid.is_empty() {
                            return StatusResult::unavailable("git_error");
                        }
                        ("empty-tree", None, oid)
                    }
                    Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
                    Err(_) => return StatusResult::unavailable("git_error"),
                }
            }
        };

    // 3. Cambios trackeados relativos al workspace (`--relative` confina subdirectorios).
    let name_status_out = match runner.run(&[
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        &base_oid,
        "--",
    ]) {
        Ok(o) => o,
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(_) => return StatusResult::unavailable("git_error"),
    };

    let numstat_out = match runner.run(&[
        "diff",
        "--numstat",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        &base_oid,
        "--",
    ]) {
        Ok(o) => o,
        Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
        Err(_) => return StatusResult::unavailable("git_error"),
    };

    // 3b. Rutas con cambios en el índice (staged respecto a base_oid), solo lectura.
    let staged_paths: BTreeSet<Vec<u8>> = match runner.run(&[
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        &base_oid,
        "--",
    ]) {
        Ok(o) => o
            .stdout
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_vec())
            .collect(),
        Err(_) => BTreeSet::new(),
    };

    // 4. Ficheros sin seguimiento (untracked).
    let untracked_out =
        match runner.run(&["ls-files", "--others", "--exclude-standard", "-z", "--"]) {
            Ok(o) => o,
            Err(GitFailure::Missing) => return StatusResult::unavailable("git_missing"),
            Err(_) => return StatusResult::unavailable("git_error"),
        };

    let tracked_statuses = parse_name_status_z(&name_status_out.stdout);
    let numstats = parse_numstat_z(&numstat_out.stdout);

    let mut hidden: u64 = 0;
    let mut visible: Vec<WsFile> = Vec::new();
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();

    for (raw_path, status) in tracked_statuses {
        let Ok(rel_str) = std::str::from_utf8(&raw_path) else {
            hidden += 1;
            continue;
        };
        let norm = normalize_rel_path(rel_str);
        if norm.is_empty() {
            continue;
        }
        if is_hidden_path(runner.root(), &norm, policy) {
            hidden += 1;
            continue;
        }
        if !seen_paths.insert(norm.clone()) {
            continue;
        }

        let ns = numstats.get(&raw_path);
        let staged = staged_paths.contains(&raw_path);
        let file = classify_tracked(runner.root(), norm, status, ns, staged);
        visible.push(file);
    }

    for raw_path in untracked_out.stdout.split(|&b| b == 0) {
        if raw_path.is_empty() {
            continue;
        }
        let Ok(rel_str) = std::str::from_utf8(raw_path) else {
            hidden += 1;
            continue;
        };
        let norm = normalize_rel_path(rel_str);
        if norm.is_empty() {
            continue;
        }
        if is_hidden_path(runner.root(), &norm, policy) {
            hidden += 1;
            continue;
        }
        if !seen_paths.insert(norm.clone()) {
            continue;
        }

        if let Some(file) = classify_untracked(runner.root(), norm) {
            visible.push(file);
        }
    }

    // 6. Orden byte a byte ascendente, recorte a MAX_WS_FILES y digest.
    visible.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    let total = visible.len() as u64;
    let truncated = visible.len() > MAX_WS_FILES;
    if truncated {
        visible.truncate(MAX_WS_FILES);
    }

    let mut res = StatusResult {
        available: true,
        reason: None,
        base,
        head_oid,
        files: visible,
        total,
        truncated,
        hidden,
        digest: [0u8; 32],
    };
    res.digest = compute_digest(&res);
    res
}

fn parse_name_status_z(bytes: &[u8]) -> Vec<(Vec<u8>, WsStatus)> {
    let mut out = Vec::new();
    let mut parts = bytes.split(|&b| b == 0).filter(|p| !p.is_empty());
    while let Some(code) = parts.next() {
        let Some(path) = parts.next() else { break };
        let status = match code.first().copied() {
            Some(b'A') => WsStatus::Added,
            Some(b'D') => WsStatus::Deleted,
            Some(b'T') => WsStatus::TypeChanged,
            _ => WsStatus::Modified,
        };
        out.push((path.to_vec(), status));
    }
    out
}

fn parse_numstat_z(bytes: &[u8]) -> BTreeMap<Vec<u8>, NumstatEntry> {
    let mut out = BTreeMap::new();
    for entry in bytes.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let mut tab_iter = entry.splitn(3, |&b| b == b'\t');
        let (Some(a), Some(r), Some(path)) = (tab_iter.next(), tab_iter.next(), tab_iter.next())
        else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        if a == b"-" && r == b"-" {
            out.insert(
                path.to_vec(),
                NumstatEntry {
                    binary: true,
                    added: None,
                    removed: None,
                },
            );
        } else {
            let added = std::str::from_utf8(a).ok().and_then(|s| s.parse().ok());
            let removed = std::str::from_utf8(r).ok().and_then(|s| s.parse().ok());
            out.insert(
                path.to_vec(),
                NumstatEntry {
                    binary: false,
                    added,
                    removed,
                },
            );
        }
    }
    out
}

fn normalize_rel_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    replaced.trim_start_matches("./").to_string()
}

fn is_hidden_path(root: &Path, rel: &str, policy: Option<&WorkspacePolicy>) -> bool {
    if is_secret_like_rel_path(rel) {
        return true;
    }
    let rel_path = Path::new(rel);
    if let Some(pol) = policy {
        if pol.is_ignored(&root.join(rel_path)) {
            return true;
        }
        let args = serde_json::json!({ "path": rel }).to_string();
        if pol.evaluate_permission("fs_read", &args) == PermissionDecision::Deny {
            return true;
        }
    }
    false
}

enum SafePathState {
    /// Algún componente padre es un symlink (no se sigue nunca).
    SymlinkParent,
    /// El propio destino es un symlink.
    SymlinkLeaf(Metadata),
    /// Fichero regular verificado sin ningún symlink en la cadena.
    RegularFile(PathBuf, Metadata),
    /// Fichero no regular (FIFO, socket, directorio, dispositivo).
    NonRegular(Metadata),
    /// Desaparecido o ruta inválida (p. ej. `..`).
    MissingOrInvalid,
}

fn inspect_confined_path(root: &Path, rel: &str) -> SafePathState {
    let rel_path = Path::new(rel);
    let mut cur = root.to_path_buf();
    let components: Vec<_> = rel_path.components().collect();
    if components.is_empty() {
        return SafePathState::MissingOrInvalid;
    }
    for (idx, comp) in components.iter().enumerate() {
        let Component::Normal(seg) = comp else {
            return SafePathState::MissingOrInvalid;
        };
        cur.push(seg);
        let Ok(meta) = fs::symlink_metadata(&cur) else {
            return SafePathState::MissingOrInvalid;
        };
        let is_last = idx + 1 == components.len();
        if meta.file_type().is_symlink() {
            if is_last {
                return SafePathState::SymlinkLeaf(meta);
            }
            return SafePathState::SymlinkParent;
        }
        if is_last {
            if meta.file_type().is_file() {
                return SafePathState::RegularFile(cur, meta);
            }
            return SafePathState::NonRegular(meta);
        }
    }
    SafePathState::MissingOrInvalid
}

fn file_mtime_ns(meta: &Metadata) -> Option<i128> {
    let modified = meta.modified().ok()?;
    match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => Some(d.as_nanos() as i128),
        Err(e) => Some(-(e.duration().as_nanos() as i128)),
    }
}

fn classify_tracked(
    root: &Path,
    path: String,
    status: WsStatus,
    numstat: Option<&NumstatEntry>,
    staged: bool,
) -> WsFile {
    if status == WsStatus::Deleted {
        let is_bin = numstat.is_some_and(|n| n.binary);
        let kind = if is_bin { WsKind::Binary } else { WsKind::Text };
        let (added, removed) = if is_bin {
            (None, None)
        } else {
            (
                numstat.and_then(|n| n.added),
                numstat.and_then(|n| n.removed),
            )
        };
        let fp = compute_file_fp(status, kind, None, None, added, removed);
        return WsFile {
            path,
            status,
            kind,
            size: None,
            added,
            removed,
            fp,
            mtime_ns: None,
            untracked: false,
            staged,
        };
    }

    match inspect_confined_path(root, &path) {
        SafePathState::SymlinkParent => {
            let fp = compute_file_fp(status, WsKind::Symlink, None, None, None, None);
            WsFile {
                path,
                status,
                kind: WsKind::Symlink,
                size: None,
                added: None,
                removed: None,
                fp,
                mtime_ns: None,
                untracked: false,
                staged,
            }
        }
        SafePathState::SymlinkLeaf(meta) => {
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            let fp = compute_file_fp(status, WsKind::Symlink, size, mtime_ns, None, None);
            WsFile {
                path,
                status,
                kind: WsKind::Symlink,
                size,
                added: None,
                removed: None,
                fp,
                mtime_ns,
                untracked: false,
                staged,
            }
        }
        SafePathState::NonRegular(meta) => {
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            let fp = compute_file_fp(status, WsKind::Binary, size, mtime_ns, None, None);
            WsFile {
                path,
                status,
                kind: WsKind::Binary,
                size,
                added: None,
                removed: None,
                fp,
                mtime_ns,
                untracked: false,
                staged,
            }
        }
        SafePathState::RegularFile(_, meta) => {
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            // Tracked files are diffed by git diff (bounded by MAX_WS_DIFF_BYTES / MAX_WS_DIFF_LINES)
            // without Rust reading the whole file, so a >256 KiB tracked source file still yields
            // real numstat counts and a bounded diff.
            let (kind, added, removed) = if numstat.is_some_and(|n| n.binary) {
                (WsKind::Binary, None, None)
            } else {
                (
                    WsKind::Text,
                    numstat.and_then(|n| n.added),
                    numstat.and_then(|n| n.removed),
                )
            };
            let fp = compute_file_fp(status, kind, size, mtime_ns, added, removed);
            WsFile {
                path,
                status,
                kind,
                size,
                added,
                removed,
                fp,
                mtime_ns,
                untracked: false,
                staged,
            }
        }
        SafePathState::MissingOrInvalid => {
            let is_bin = numstat.is_some_and(|n| n.binary);
            let kind = if is_bin { WsKind::Binary } else { WsKind::Text };
            let (added, removed) = if is_bin {
                (None, None)
            } else {
                (
                    numstat.and_then(|n| n.added),
                    numstat.and_then(|n| n.removed),
                )
            };
            let fp = compute_file_fp(status, kind, None, None, added, removed);
            WsFile {
                path,
                status,
                kind,
                size: None,
                added,
                removed,
                fp,
                mtime_ns: None,
                untracked: false,
                staged,
            }
        }
    }
}

fn classify_untracked(root: &Path, path: String) -> Option<WsFile> {
    let status = WsStatus::Added;
    match inspect_confined_path(root, &path) {
        // Nunca seguir un directorio enlazado simbólicamente.
        SafePathState::SymlinkParent | SafePathState::MissingOrInvalid => None,
        SafePathState::SymlinkLeaf(meta) => {
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            let fp = compute_file_fp(status, WsKind::Symlink, size, mtime_ns, None, None);
            Some(WsFile {
                path,
                status,
                kind: WsKind::Symlink,
                size,
                added: None,
                removed: None,
                fp,
                mtime_ns,
                untracked: true,
                staged: false,
            })
        }
        SafePathState::NonRegular(meta) => {
            // FIFO / socket / dispositivo: nunca abrirlo (evita bloqueos en named pipes).
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            let fp = compute_file_fp(status, WsKind::Binary, size, mtime_ns, None, None);
            Some(WsFile {
                path,
                status,
                kind: WsKind::Binary,
                size,
                added: None,
                removed: None,
                fp,
                mtime_ns,
                untracked: true,
                staged: false,
            })
        }
        SafePathState::RegularFile(full_path, meta) => {
            let size = Some(meta.len());
            let mtime_ns = file_mtime_ns(&meta);
            if meta.len() > MAX_WS_FILE_BYTES {
                let fp = compute_file_fp(status, WsKind::TooLarge, size, mtime_ns, None, None);
                return Some(WsFile {
                    path,
                    status,
                    kind: WsKind::TooLarge,
                    size,
                    added: None,
                    removed: None,
                    fp,
                    mtime_ns,
                    untracked: true,
                    staged: false,
                });
            }

            let Ok(f) = File::open(&full_path) else {
                let fp = compute_file_fp(status, WsKind::Binary, size, mtime_ns, None, None);
                return Some(WsFile {
                    path,
                    status,
                    kind: WsKind::Binary,
                    size,
                    added: None,
                    removed: None,
                    fp,
                    mtime_ns,
                    untracked: true,
                    staged: false,
                });
            };
            let mut buf = Vec::new();
            let limit = MAX_WS_FILE_BYTES + 1;
            if f.take(limit).read_to_end(&mut buf).is_err() {
                let fp = compute_file_fp(status, WsKind::Binary, size, mtime_ns, None, None);
                return Some(WsFile {
                    path,
                    status,
                    kind: WsKind::Binary,
                    size,
                    added: None,
                    removed: None,
                    fp,
                    mtime_ns,
                    untracked: true,
                    staged: false,
                });
            }
            if buf.len() as u64 > MAX_WS_FILE_BYTES {
                let fp = compute_file_fp(status, WsKind::TooLarge, size, mtime_ns, None, None);
                return Some(WsFile {
                    path,
                    status,
                    kind: WsKind::TooLarge,
                    size,
                    added: None,
                    removed: None,
                    fp,
                    mtime_ns,
                    untracked: true,
                    staged: false,
                });
            }
            if is_binary_bytes(&buf) {
                let fp = compute_file_fp(status, WsKind::Binary, size, mtime_ns, None, None);
                return Some(WsFile {
                    path,
                    status,
                    kind: WsKind::Binary,
                    size,
                    added: None,
                    removed: None,
                    fp,
                    mtime_ns,
                    untracked: true,
                    staged: false,
                });
            }
            let lines = count_lines(&buf);
            let added = Some(lines);
            let removed = Some(0);
            let fp = compute_file_fp(status, WsKind::Text, size, mtime_ns, added, removed);
            Some(WsFile {
                path,
                status,
                kind: WsKind::Text,
                size,
                added,
                removed,
                fp,
                mtime_ns,
                untracked: true,
                staged: false,
            })
        }
    }
}

fn is_binary_bytes(buf: &[u8]) -> bool {
    let prefix = &buf[..buf.len().min(BINARY_SNIFF_BYTES)];
    if prefix.contains(&0) {
        return true;
    }
    match std::str::from_utf8(prefix) {
        Ok(_) => false,
        Err(e) => {
            // Si el corte de 8 KiB partió un carácter UTF-8 multibyte al final del prefijo,
            // solo es inválido si `error_len()` es `Some(_)` o si llegamos al final del archivo.
            e.error_len().is_some() || buf.len() <= BINARY_SNIFF_BYTES
        }
    }
}

fn count_lines(buf: &[u8]) -> u64 {
    if buf.is_empty() {
        return 0;
    }
    let newlines = buf.iter().filter(|&&b| b == b'\n').count() as u64;
    if buf.ends_with(b"\n") {
        newlines
    } else {
        newlines + 1
    }
}

fn compute_file_fp(
    status: WsStatus,
    kind: WsKind,
    size: Option<u64>,
    mtime_ns: Option<i128>,
    added: Option<u64>,
    removed: Option<u64>,
) -> String {
    let mut h = blake3::Hasher::new();
    h.update(status.as_str().as_bytes());
    h.update(b"|");
    h.update(kind.as_str().as_bytes());
    h.update(b"|");
    if status != WsStatus::Deleted {
        hash_opt_u64(&mut h, size);
        h.update(b"|");
        hash_opt_i128(&mut h, mtime_ns);
    } else {
        h.update(b"none|none");
    }
    h.update(b"|");
    hash_opt_u64(&mut h, added);
    h.update(b"|");
    hash_opt_u64(&mut h, removed);
    let hex = h.finalize().to_hex();
    hex.as_str()[..16].to_string()
}

fn compute_digest(res: &StatusResult) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&[u8::from(res.available)]);
    h.update(b"|");
    h.update(res.reason.unwrap_or("").as_bytes());
    h.update(b"|");
    h.update(res.base.as_bytes());
    h.update(b"|");
    h.update(res.head_oid.as_deref().unwrap_or("").as_bytes());
    h.update(b"|");
    h.update(&res.hidden.to_le_bytes());
    h.update(&[u8::from(res.truncated)]);
    h.update(&res.total.to_le_bytes());
    for f in &res.files {
        h.update(b"\0");
        h.update(f.path.as_bytes());
        h.update(b"|");
        h.update(f.status.as_str().as_bytes());
        h.update(b"|");
        h.update(f.kind.as_str().as_bytes());
        h.update(b"|");
        hash_opt_u64(&mut h, f.added);
        h.update(b"|");
        hash_opt_u64(&mut h, f.removed);
        h.update(b"|");
        hash_opt_u64(&mut h, f.size);
        h.update(b"|");
        hash_opt_i128(&mut h, f.mtime_ns);
        h.update(&[u8::from(f.untracked), u8::from(f.staged)]);
    }
    *h.finalize().as_bytes()
}

fn hash_opt_u64(h: &mut blake3::Hasher, v: Option<u64>) {
    match v {
        Some(n) => {
            h.update(b"1:");
            h.update(&n.to_le_bytes());
        }
        None => {
            h.update(b"0");
        }
    }
}

fn hash_opt_i128(h: &mut blake3::Hasher, v: Option<i128>) {
    match v {
        Some(n) => {
            h.update(b"1:");
            h.update(&n.to_le_bytes());
        }
        None => {
            h.update(b"0");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WsCause {
    Initial,
    Tool,
    Tick,
    Rewind,
    Fresh,
}

impl WsCause {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Tool => "tool",
            Self::Tick => "tick",
            Self::Rewind => "rewind",
            Self::Fresh => "fresh",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WsEventSummary {
    pub files: u64,
    pub added: u64,
    pub removed: u64,
    pub hidden: u64,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WsHistoryEntry {
    pub rev: u64,
    pub tick: u64,
    pub anchor_tick: u64,
    pub cause: &'static str,
    pub available: bool,
    pub files: u64,
    pub added: u64,
    pub removed: u64,
}

#[derive(Serialize)]
struct WsEventPayload<'a> {
    schema: &'static str,
    boot: &'a str,
    rev: u64,
    tick: u64,
    cause: &'static str,
    available: bool,
    reason: Option<&'static str>,
    summary: WsEventSummary,
    history: &'a VecDeque<WsHistoryEntry>,
}

pub type WsEventSink = Arc<dyn Fn(String) + Send + Sync>;

fn summarize_result(result: &StatusResult) -> WsEventSummary {
    let mut added = 0u64;
    let mut removed = 0u64;
    for f in &result.files {
        if f.kind == WsKind::Text {
            added = added.saturating_add(f.added.unwrap_or(0));
            removed = removed.saturating_add(f.removed.unwrap_or(0));
        }
    }
    WsEventSummary {
        files: result.total,
        added,
        removed,
        hidden: result.hidden,
        truncated: result.truncated,
    }
}

pub fn serialize_workspace_event(
    boot: &str,
    rev: u64,
    tick: u64,
    cause: WsCause,
    result: &StatusResult,
    history: &VecDeque<WsHistoryEntry>,
) -> String {
    let payload = WsEventPayload {
        schema: "onyx.web.workspace.v1",
        boot,
        rev,
        tick,
        cause: cause.as_str(),
        available: result.available,
        reason: result.reason,
        summary: summarize_result(result),
        history,
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1 event")
}

#[derive(Clone, Debug)]
pub struct LiveSnapshot {
    pub boot: String,
    pub rev: u64,
    pub result: StatusResult,
    pub json: String,
}

#[derive(Serialize)]
struct LiveStatusResponse<'a> {
    schema: &'static str,
    boot: &'a str,
    rev: u64,
    view: LiveViewTag,
    view_id: String,
    available: bool,
    reason: Option<&'static str>,
    base: &'static str,
    files: &'a [WsFile],
    total: u64,
    truncated: bool,
    hidden: u64,
    limits: WorkspaceLimits,
}

#[derive(Serialize)]
struct LiveViewTag {
    kind: &'static str,
}

#[derive(Serialize)]
struct WorkspaceLimits {
    max_files: usize,
    max_diff_bytes: usize,
    max_diff_lines: usize,
    max_line_chars: usize,
}

pub fn serialize_live_status(boot: &str, rev: u64, result: &StatusResult) -> String {
    let payload = LiveStatusResponse {
        schema: "onyx.web.workspace.v1",
        boot,
        rev,
        view: LiveViewTag { kind: "live" },
        view_id: format!("live:{boot}:{rev}"),
        available: result.available,
        reason: result.reason,
        base: result.base,
        files: &result.files,
        total: result.total,
        truncated: result.truncated,
        hidden: result.hidden,
        limits: WorkspaceLimits {
            max_files: MAX_WS_FILES,
            max_diff_bytes: MAX_WS_DIFF_BYTES,
            max_diff_lines: MAX_WS_DIFF_LINES,
            max_line_chars: MAX_WS_LINE_CHARS,
        },
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1")
}

#[derive(Serialize)]
struct TickViewTag {
    kind: &'static str,
    tick: u64,
    resolved_tick: Option<u64>,
    approx: bool,
    source: &'static str,
}

#[derive(Serialize)]
struct TickStatusResponse<'a> {
    schema: &'static str,
    boot: &'a str,
    rev: u64,
    view: TickViewTag,
    view_id: String,
    available: bool,
    reason: Option<&'static str>,
    base: &'static str,
    files: &'a [WsFile],
    total: u64,
    truncated: bool,
    hidden: u64,
    limits: WorkspaceLimits,
}

pub fn serialize_tick_status(boot: &str, view: &WsView, result: &StatusResult) -> String {
    let (tick, resolved_tick, approx, view_id) = match view {
        WsView::Tick {
            tick,
            resolved_tick,
            approx,
            tree,
            ..
        } => (
            *tick,
            Some(*resolved_tick),
            *approx,
            tick_view_id(boot, tree),
        ),
        WsView::Live => (0, None, false, format!("live:{boot}:0")),
    };
    let payload = TickStatusResponse {
        schema: "onyx.web.workspace.v1",
        boot,
        rev: 0,
        view: TickViewTag {
            kind: "tick",
            tick,
            resolved_tick,
            approx,
            source: "checkpoint",
        },
        view_id,
        available: result.available,
        reason: result.reason,
        base: result.base,
        files: &result.files,
        total: result.total,
        truncated: result.truncated,
        hidden: result.hidden,
        limits: WorkspaceLimits {
            max_files: MAX_WS_FILES,
            max_diff_bytes: MAX_WS_DIFF_BYTES,
            max_diff_lines: MAX_WS_DIFF_LINES,
            max_line_chars: MAX_WS_LINE_CHARS,
        },
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1 tick status")
}

pub fn serialize_tick_unavailable(boot: &str, tick: u64, reason: &'static str) -> String {
    let unavailable = StatusResult::unavailable(reason);
    let payload = TickStatusResponse {
        schema: "onyx.web.workspace.v1",
        boot,
        rev: 0,
        view: TickViewTag {
            kind: "tick",
            tick,
            resolved_tick: None,
            approx: false,
            source: "checkpoint",
        },
        view_id: format!("tick:{boot}:unavailable:{tick}"),
        available: false,
        reason: unavailable.reason,
        base: "",
        files: &[],
        total: 0,
        truncated: false,
        hidden: 0,
        limits: WorkspaceLimits {
            max_files: MAX_WS_FILES,
            max_diff_bytes: MAX_WS_DIFF_BYTES,
            max_diff_lines: MAX_WS_DIFF_LINES,
            max_line_chars: MAX_WS_LINE_CHARS,
        },
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1 tick unavailable")
}

fn generate_boot_id() -> Result<String, String> {
    let mut bytes = [0u8; 8];
    crate::web::fill_os_random(&mut bytes)?;
    let mut hex = String::with_capacity(16);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

struct WatchState {
    pending_urgent: bool,
    pending_tick: bool,
    dirty: bool,
    pending_cause: Option<WsCause>,
    pending_tick_num: u64,
    request_seq: u64,
    completed_seq: u64,
    rev: u64,
    snapshot: Option<Arc<LiveSnapshot>>,
    history: VecDeque<WsHistoryEntry>,
    last_event_json: Option<String>,
    last_tick_run_at: Option<Instant>,
    last_computed_at: Option<Instant>,
}

struct TickStatusCache {
    cap: usize,
    entries: VecDeque<(String, Arc<StatusResult>)>,
}

impl TickStatusCache {
    fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            entries: VecDeque::new(),
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<StatusResult>> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(pos)?;
        let val = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(val)
    }

    fn insert(&mut self, key: String, val: Arc<StatusResult>) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        self.entries.push_back((key, val));
        while self.entries.len() > self.cap {
            self.entries.pop_front();
        }
    }
}

/// Watcher de workspace en hilo dedicado (`onyx-ws-watch`).
pub struct WorkspaceWatch {
    boot: String,
    state: Arc<Mutex<WatchState>>,
    cv: Arc<Condvar>,
    git_lock: Arc<Mutex<()>>,
    tick_cache: Mutex<TickStatusCache>,
    sse_clients: Arc<AtomicUsize>,
    quit: Arc<AtomicBool>,
    worker: Mutex<Option<thread::JoinHandle<()>>>,
}

impl WorkspaceWatch {
    pub fn spawn_live(
        workspace_root: Option<PathBuf>,
        policy: Option<WorkspacePolicy>,
        quit: Arc<AtomicBool>,
        sse_clients: Arc<AtomicUsize>,
    ) -> Result<Arc<Self>, String> {
        Self::spawn_live_with_sink(workspace_root, policy, quit, sse_clients, None)
    }

    pub fn spawn_live_with_sink(
        workspace_root: Option<PathBuf>,
        policy: Option<WorkspacePolicy>,
        quit: Arc<AtomicBool>,
        sse_clients: Arc<AtomicUsize>,
        event_sink: Option<WsEventSink>,
    ) -> Result<Arc<Self>, String> {
        let boot = generate_boot_id()?;
        let compute: Box<dyn Fn(&WsView) -> StatusResult + Send> = Box::new(move |view| {
            let Some(ref root) = workspace_root else {
                return StatusResult::unavailable("no_workspace");
            };
            let runner = GitRunner::new(root.clone());
            compute_status(&runner, policy.as_ref(), view)
        });
        Self::spawn_with_options(
            boot,
            quit,
            sse_clients,
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            event_sink,
            compute,
            Box::new(Instant::now),
        )
    }

    pub fn spawn_with(
        boot: String,
        quit: Arc<AtomicBool>,
        compute: Box<dyn Fn(&WsView) -> StatusResult + Send>,
        clock: Box<dyn Fn() -> Instant + Send>,
    ) -> Result<Arc<Self>, String> {
        Self::spawn_with_viewers(
            boot,
            quit,
            Arc::new(AtomicUsize::new(1)),
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            compute,
            clock,
        )
    }

    pub fn spawn_with_viewers(
        boot: String,
        quit: Arc<AtomicBool>,
        sse_clients: Arc<AtomicUsize>,
        tick_min_interval: Duration,
        compute: Box<dyn Fn(&WsView) -> StatusResult + Send>,
        clock: Box<dyn Fn() -> Instant + Send>,
    ) -> Result<Arc<Self>, String> {
        Self::spawn_with_options(
            boot,
            quit,
            sse_clients,
            tick_min_interval,
            None,
            compute,
            clock,
        )
    }

    pub fn spawn_with_options(
        boot: String,
        quit: Arc<AtomicBool>,
        sse_clients: Arc<AtomicUsize>,
        tick_min_interval: Duration,
        event_sink: Option<WsEventSink>,
        compute: Box<dyn Fn(&WsView) -> StatusResult + Send>,
        clock: Box<dyn Fn() -> Instant + Send>,
    ) -> Result<Arc<Self>, String> {
        let state = Arc::new(Mutex::new(WatchState {
            pending_urgent: false,
            pending_tick: false,
            dirty: false,
            pending_cause: None,
            pending_tick_num: 0,
            request_seq: 0,
            completed_seq: 0,
            rev: 0,
            snapshot: None,
            history: VecDeque::new(),
            last_event_json: None,
            last_tick_run_at: None,
            last_computed_at: None,
        }));
        let cv = Arc::new(Condvar::new());
        let git_lock = Arc::new(Mutex::new(()));

        let w_boot = boot.clone();
        let w_state = Arc::clone(&state);
        let w_cv = Arc::clone(&cv);
        let w_git = Arc::clone(&git_lock);
        let w_quit = Arc::clone(&quit);

        let handle = thread::Builder::new()
            .name("onyx-ws-watch".into())
            .spawn(move || {
                loop {
                    let (target_seq, cause_ran, tick_ran) = {
                        let mut guard = match w_state.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        loop {
                            if w_quit.load(Ordering::Acquire) {
                                return;
                            }
                            if guard.pending_urgent {
                                guard.pending_urgent = false;
                                guard.pending_tick = false;
                                guard.dirty = false;
                                let cause = guard.pending_cause.take().unwrap_or(WsCause::Fresh);
                                let tick = guard.pending_tick_num;
                                break (guard.request_seq, cause, tick);
                            }
                            if guard.pending_tick {
                                let now = clock();
                                let wait_for = match guard.last_tick_run_at {
                                    None => Duration::ZERO,
                                    Some(prev) => tick_min_interval
                                        .saturating_sub(now.saturating_duration_since(prev)),
                                };
                                if wait_for.is_zero() {
                                    guard.pending_tick = false;
                                    guard.dirty = false;
                                    let cause = guard.pending_cause.take().unwrap_or(WsCause::Tick);
                                    let tick = guard.pending_tick_num;
                                    break (guard.request_seq, cause, tick);
                                }
                                let (next_guard, _) = match w_cv.wait_timeout(guard, wait_for) {
                                    Ok(pair) => pair,
                                    Err(poisoned) => poisoned.into_inner(),
                                };
                                guard = next_guard;
                                continue;
                            }
                            guard = match w_cv.wait(guard) {
                                Ok(g) => g,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                        }
                    };

                    // En Rewind: recortar historial posterior al tick antes del recálculo.
                    if cause_ran == WsCause::Rewind {
                        let mut guard = match w_state.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        guard.history.retain(|entry| entry.tick <= tick_ran);
                    }

                    // Un solo proceso git del panel a la vez.
                    let result = {
                        let _git_guard = match w_git.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        compute(&WsView::Live)
                    };
                    let now = clock();

                    let emit_json: Option<String> = {
                        let mut guard = match w_state.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        let changed = match guard.snapshot.as_ref() {
                            None => true,
                            Some(prev) => prev.result.digest != result.digest,
                        };
                        if changed {
                            guard.rev = guard.rev.saturating_add(1);
                            let new_rev = guard.rev;
                            let summary = summarize_result(&result);
                            let anchor_tick = if cause_ran == WsCause::Tool {
                                tick_ran.saturating_add(1)
                            } else {
                                tick_ran
                            };
                            guard.history.push_back(WsHistoryEntry {
                                rev: new_rev,
                                tick: tick_ran,
                                anchor_tick,
                                cause: cause_ran.as_str(),
                                available: result.available,
                                files: summary.files,
                                added: summary.added,
                                removed: summary.removed,
                            });
                            while guard.history.len() > WS_HISTORY_CAP {
                                guard.history.pop_front();
                            }
                        }
                        let rev = guard.rev;
                        let json = serialize_live_status(&w_boot, rev, &result);
                        let event_out = if changed || cause_ran == WsCause::Rewind {
                            let ev = serialize_workspace_event(
                                &w_boot,
                                rev,
                                tick_ran,
                                cause_ran,
                                &result,
                                &guard.history,
                            );
                            guard.last_event_json = Some(ev.clone());
                            Some(ev)
                        } else {
                            None
                        };
                        guard.snapshot = Some(Arc::new(LiveSnapshot {
                            boot: w_boot.clone(),
                            rev,
                            result,
                            json,
                        }));
                        guard.last_computed_at = Some(now);
                        if cause_ran == WsCause::Tick {
                            guard.last_tick_run_at = Some(now);
                        }
                        if target_seq > guard.completed_seq {
                            guard.completed_seq = target_seq;
                        }
                        w_cv.notify_all();
                        event_out
                    };

                    if let (Some(ev), Some(sink)) = (emit_json, event_sink.as_ref()) {
                        sink(ev);
                    }
                }
            })
            .map_err(|e| format!("failed to spawn onyx-ws-watch thread: {e}"))?;

        Ok(Arc::new(Self {
            boot,
            state,
            cv,
            git_lock,
            tick_cache: Mutex::new(TickStatusCache::new(WS_TICK_CACHE)),
            sse_clients,
            quit,
            worker: Mutex::new(Some(handle)),
        }))
    }

    pub fn get_cached_tick_status(&self, key: &str) -> Option<Arc<StatusResult>> {
        let mut cache = match self.tick_cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        cache.get(key)
    }

    pub fn put_cached_tick_status(&self, key: String, status: Arc<StatusResult>) {
        let mut cache = match self.tick_cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        cache.insert(key, status);
    }

    pub fn last_event_json(&self) -> Option<String> {
        let guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.last_event_json.clone()
    }

    pub fn boot(&self) -> &str {
        &self.boot
    }

    pub fn git_lock(&self) -> &Arc<Mutex<()>> {
        &self.git_lock
    }

    /// Nunca bloquea en I/O: solo adquiere el mutex de estado, marca campos y notifica.
    pub fn trigger(&self, cause: WsCause, session_tick: u64) {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        match cause {
            WsCause::Initial | WsCause::Fresh => {
                guard.dirty = false;
                guard.pending_urgent = true;
                guard.pending_cause = Some(cause);
                guard.pending_tick_num = session_tick;
                guard.request_seq = guard.request_seq.saturating_add(1);
                self.cv.notify_one();
            }
            WsCause::Tool | WsCause::Rewind => {
                if self.sse_clients.load(Ordering::Acquire) == 0 {
                    guard.dirty = true;
                    guard.pending_cause = Some(cause);
                    guard.pending_tick_num = session_tick;
                } else {
                    guard.dirty = false;
                    guard.pending_urgent = true;
                    guard.pending_cause = Some(cause);
                    guard.pending_tick_num = session_tick;
                    guard.request_seq = guard.request_seq.saturating_add(1);
                    self.cv.notify_one();
                }
            }
            WsCause::Tick => {
                if self.sse_clients.load(Ordering::Acquire) == 0 {
                    guard.dirty = true;
                    guard.pending_tick_num = session_tick;
                    if guard.pending_cause.is_none() {
                        guard.pending_cause = Some(WsCause::Tick);
                    }
                } else {
                    guard.dirty = false;
                    guard.pending_tick = true;
                    guard.pending_tick_num = session_tick;
                    if !guard.pending_urgent {
                        guard.pending_cause = Some(WsCause::Tick);
                    }
                    guard.request_seq = guard.request_seq.saturating_add(1);
                    self.cv.notify_one();
                }
            }
        }
    }

    /// Llamado al conectarse un cliente SSE del chat: si estaba sucio o sin foto, recomputa.
    pub fn on_subscriber_connected(&self) {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.dirty || guard.snapshot.is_none() {
            guard.dirty = false;
            guard.pending_urgent = true;
            guard.pending_cause = Some(WsCause::Initial);
            guard.request_seq = guard.request_seq.saturating_add(1);
            self.cv.notify_one();
        }
    }

    pub fn current(&self) -> Option<Arc<LiveSnapshot>> {
        let guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.snapshot.clone()
    }

    /// Devuelve el último resultado cacheado si existe y no está sucio (D-20);
    /// si no existe o está sucio (disparadores llegados sin clientes SSE), recomputa como `fresh=1`.
    pub fn initial_or_current(&self, wait: Duration) -> Option<Arc<LiveSnapshot>> {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.snapshot.is_some() && !guard.dirty {
            return guard.snapshot.clone();
        }
        let cause = if guard.snapshot.is_none() {
            WsCause::Initial
        } else {
            WsCause::Fresh
        };
        guard.dirty = false;
        guard.pending_urgent = true;
        guard.pending_cause = Some(cause);
        guard.request_seq = guard.request_seq.saturating_add(1);
        let target_seq = guard.request_seq;
        self.cv.notify_one();

        let deadline = Instant::now() + wait;
        while guard.completed_seq < target_seq && !self.quit.load(Ordering::Acquire) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let (next_guard, timeout_res) = match self.cv.wait_timeout(guard, remaining) {
                Ok(pair) => pair,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard = next_guard;
            if timeout_res.timed_out() {
                break;
            }
        }
        guard.snapshot.clone()
    }

    /// Dispara un recálculo `WsCause::Fresh` y espera hasta `wait`; en timeout devuelve
    /// el último resultado cacheado sin cambios.
    pub fn fresh(&self, wait: Duration) -> Option<Arc<LiveSnapshot>> {
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.dirty = false;
        guard.pending_urgent = true;
        guard.pending_cause = Some(WsCause::Fresh);
        guard.request_seq = guard.request_seq.saturating_add(1);
        let target_seq = guard.request_seq;
        self.cv.notify_one();

        let deadline = Instant::now() + wait;
        while guard.completed_seq < target_seq && !self.quit.load(Ordering::Acquire) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let (next_guard, timeout_res) = match self.cv.wait_timeout(guard, remaining) {
                Ok(pair) => pair,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard = next_guard;
            if timeout_res.timed_out() {
                break;
            }
        }
        guard.snapshot.clone()
    }

    #[cfg(test)]
    fn notify_clock(&self) {
        self.cv.notify_all();
    }

    pub fn notify_shutdown(&self) {
        self.cv.notify_all();
    }

    pub fn join(&self) {
        if let Ok(mut slot) = self.worker.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Diff de un fichero modificado (`GET /api/v1/workspace/diff`) — SDD U1 diff
// ---------------------------------------------------------------------------

const MAX_REL_PATH_BYTES: usize = 4096;
const LINE_TRUNCATED_SUFFIX: &str = "… (line truncated)";

#[derive(Debug, PartialEq, Eq)]
pub enum DiffError {
    BadPath,
    NotChanged,
    Git(GitFailure),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffResult {
    pub path: String,
    pub status: WsStatus,
    pub kind: WsKind,
    pub truncated: bool,
    pub redacted: bool,
    pub diff: Option<String>,
}

#[derive(Serialize)]
struct LiveDiffResponse<'a> {
    schema: &'static str,
    boot: &'a str,
    rev: u64,
    view: LiveViewTag,
    view_id: String,
    path: &'a str,
    status: WsStatus,
    kind: WsKind,
    truncated: bool,
    redacted: bool,
    diff: Option<&'a str>,
}

pub fn serialize_live_diff(boot: &str, rev: u64, result: &DiffResult) -> String {
    let payload = LiveDiffResponse {
        schema: "onyx.web.workspace.v1",
        boot,
        rev,
        view: LiveViewTag { kind: "live" },
        view_id: format!("live:{boot}:{rev}"),
        path: &result.path,
        status: result.status,
        kind: result.kind,
        truncated: result.truncated,
        redacted: result.redacted,
        diff: result.diff.as_deref(),
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1 diff")
}

#[derive(Serialize)]
struct TickDiffResponse<'a> {
    schema: &'static str,
    boot: &'a str,
    rev: u64,
    view: TickViewTag,
    view_id: String,
    path: &'a str,
    status: WsStatus,
    kind: WsKind,
    truncated: bool,
    redacted: bool,
    diff: Option<&'a str>,
}

pub fn serialize_tick_diff(boot: &str, view: &WsView, result: &DiffResult) -> String {
    let (tick, resolved_tick, approx, view_id) = match view {
        WsView::Tick {
            tick,
            resolved_tick,
            approx,
            tree,
            ..
        } => (
            *tick,
            Some(*resolved_tick),
            *approx,
            tick_view_id(boot, tree),
        ),
        WsView::Live => (0, None, false, format!("live:{boot}:0")),
    };
    let payload = TickDiffResponse {
        schema: "onyx.web.workspace.v1",
        boot,
        rev: 0,
        view: TickViewTag {
            kind: "tick",
            tick,
            resolved_tick,
            approx,
            source: "checkpoint",
        },
        view_id,
        path: &result.path,
        status: result.status,
        kind: result.kind,
        truncated: result.truncated,
        redacted: result.redacted,
        diff: result.diff.as_deref(),
    };
    serde_json::to_string(&payload).expect("serialize onyx.web.workspace.v1 tick diff")
}

fn is_clean_rel_path(p: &str) -> bool {
    if p.is_empty()
        || p.len() > MAX_REL_PATH_BYTES
        || p.contains('\0')
        || p.contains('\\')
        || p.starts_with('/')
        || p.starts_with('-')
        // Pathspec magic y globs: `git diff … -- <path>` los interpreta aunque
        // vayan tras `--`. El runner además fuerza GIT_LITERAL_PATHSPECS=1 como
        // defensa en profundidad; aquí los rechazamos en la frontera HTTP.
        || p.starts_with(':')
        || p.starts_with('!')
        || p.starts_with('^')
        || p.chars().any(|c| matches!(c, '*' | '?' | '[' | ']'))
        || p.chars().any(|c| c.is_control())
    {
        return false;
    }
    for comp in p.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." {
            return false;
        }
    }
    true
}

fn percent_decode_once(raw: &str) -> String {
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
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Valida una ruta relativa ya decodificada de la query (`bad_path` en 400).
/// También rechaza dobles codificaciones que oculten traversal (`%252e%252e%252f...`).
pub fn validate_rel_path(p: &str) -> Result<(), DiffError> {
    if !is_clean_rel_path(p) {
        return Err(DiffError::BadPath);
    }
    let decoded_again = percent_decode_once(p);
    if decoded_again != p && !is_clean_rel_path(&decoded_again) {
        return Err(DiffError::BadPath);
    }
    Ok(())
}

/// Calcula el diff unificado (con cabeceras eliminadas, secretos redactados y límites aplicados)
/// de un fichero perteneciente al conjunto `members`.
pub fn compute_diff(
    runner: &GitRunner,
    policy: Option<&WorkspacePolicy>,
    view: &WsView,
    members: &StatusResult,
    path: &str,
) -> Result<DiffResult, DiffError> {
    validate_rel_path(path)?;
    if !members.available {
        return Err(DiffError::NotChanged);
    }
    let member = members
        .files
        .iter()
        .find(|f| f.path == path)
        .ok_or(DiffError::NotChanged)?;

    if is_hidden_path(runner.root(), path, policy) {
        return Err(DiffError::NotChanged);
    }

    if member.kind != WsKind::Text {
        return Ok(DiffResult {
            path: member.path.clone(),
            status: member.status,
            kind: member.kind,
            truncated: false,
            redacted: false,
            diff: None,
        });
    }

    let raw_diff = match view {
        WsView::Tick { base, tree, .. } => {
            if !is_valid_git_sha(tree) || (!base.is_empty() && !is_valid_git_sha(base)) {
                return Err(DiffError::NotChanged);
            }
            let base_oid = if base.is_empty() {
                let out = runner
                    .run(&["hash-object", "-t", "tree", "--stdin"])
                    .map_err(DiffError::Git)?;
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            } else {
                base.clone()
            };
            let out = runner
                .run(&[
                    "diff",
                    "-U3",
                    "--no-color",
                    "--no-renames",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--relative",
                    &base_oid,
                    tree,
                    "--",
                    path,
                ])
                .map_err(DiffError::Git)?;
            let text = String::from_utf8_lossy(&out.stdout);
            strip_diff_headers(&text)
        }
        WsView::Live => {
            if member.untracked {
                match synthesize_untracked_diff(runner.root(), path)? {
                    SynthesizedUntracked::Text(diff) => diff,
                    SynthesizedUntracked::NonText(kind) => {
                        return Ok(DiffResult {
                            path: member.path.clone(),
                            status: member.status,
                            kind,
                            truncated: false,
                            redacted: false,
                            diff: None,
                        });
                    }
                }
            } else {
                let base_oid = if members.base == "HEAD" {
                    members
                        .head_oid
                        .clone()
                        .unwrap_or_else(|| "HEAD".to_string())
                } else {
                    let out = runner
                        .run(&["hash-object", "-t", "tree", "--stdin"])
                        .map_err(DiffError::Git)?;
                    String::from_utf8_lossy(&out.stdout).trim().to_string()
                };
                let out = runner
                    .run(&[
                        "diff",
                        "-U3",
                        "--no-color",
                        "--no-renames",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--relative",
                        &base_oid,
                        "--",
                        path,
                    ])
                    .map_err(DiffError::Git)?;
                let text = String::from_utf8_lossy(&out.stdout);
                strip_diff_headers(&text)
            }
        }
    };

    let (bounded, redacted, truncated) = redact_and_bound_diff(&raw_diff);
    Ok(DiffResult {
        path: member.path.clone(),
        status: member.status,
        kind: member.kind,
        truncated,
        redacted,
        diff: Some(bounded),
    })
}

enum SynthesizedUntracked {
    Text(String),
    NonText(WsKind),
}

fn synthesize_untracked_diff(root: &Path, path: &str) -> Result<SynthesizedUntracked, DiffError> {
    match inspect_confined_path(root, path) {
        SafePathState::SymlinkParent | SafePathState::SymlinkLeaf(_) => {
            Ok(SynthesizedUntracked::NonText(WsKind::Symlink))
        }
        SafePathState::NonRegular(_) => Ok(SynthesizedUntracked::NonText(WsKind::Binary)),
        SafePathState::MissingOrInvalid => Err(DiffError::NotChanged),
        SafePathState::RegularFile(full_path, meta) => {
            if meta.len() > MAX_WS_FILE_BYTES {
                return Ok(SynthesizedUntracked::NonText(WsKind::TooLarge));
            }
            let f = File::open(&full_path).map_err(|_| DiffError::NotChanged)?;
            let mut buf = Vec::new();
            let limit = MAX_WS_FILE_BYTES + 1;
            f.take(limit)
                .read_to_end(&mut buf)
                .map_err(|_| DiffError::NotChanged)?;
            if buf.len() as u64 > MAX_WS_FILE_BYTES {
                return Ok(SynthesizedUntracked::NonText(WsKind::TooLarge));
            }
            if is_binary_bytes(&buf) {
                return Ok(SynthesizedUntracked::NonText(WsKind::Binary));
            }
            let text = String::from_utf8_lossy(&buf);
            let lines: Vec<&str> = text.lines().collect();
            if lines.is_empty() {
                return Ok(SynthesizedUntracked::Text(String::new()));
            }
            let mut out = format!("@@ -0,0 +1,{} @@\n", lines.len());
            for line in lines {
                out.push('+');
                out.push_str(line);
                out.push('\n');
            }
            Ok(SynthesizedUntracked::Text(out))
        }
    }
}

fn strip_diff_headers(raw: &str) -> String {
    let mut out = String::new();
    let mut in_hunks = false;
    for line in raw.lines() {
        if !in_hunks {
            if line.starts_with("@@") {
                in_hunks = true;
            } else {
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn redact_and_bound_diff(raw: &str) -> (String, bool, bool) {
    let mut out = String::new();
    let mut redacted = false;
    let mut truncated = false;
    let suffix_chars = LINE_TRUNCATED_SUFFIX.chars().count();
    let max_prefix_chars = MAX_WS_LINE_CHARS.saturating_sub(suffix_chars);

    for (emitted_lines, line) in raw.lines().enumerate() {
        // 1. Redactar secretos por línea manteniendo el signo inicial (`+`, `-`, ` `).
        let (prefix, content) =
            if line.starts_with('+') || line.starts_with('-') || line.starts_with(' ') {
                (&line[..1], &line[1..])
            } else {
                ("", line)
            };
        let scrubbed = scrub_secrets(content);
        let replaced = scrubbed.replace("[REDACTED]", WS_REDACTION_MARK);
        if scrubbed != content || replaced != scrubbed {
            redacted = true;
        }
        let mut rendered = String::with_capacity(prefix.len() + replaced.len());
        rendered.push_str(prefix);
        rendered.push_str(&replaced);

        // 2. Truncar líneas demasiado largas tras la redacción.
        if rendered.chars().count() > MAX_WS_LINE_CHARS {
            let cut: String = rendered.chars().take(max_prefix_chars).collect();
            rendered = format!("{cut}{LINE_TRUNCATED_SUFFIX}");
            truncated = true;
        }

        // 3. Tope de líneas y bytes tras la redacción.
        if emitted_lines >= MAX_WS_DIFF_LINES {
            truncated = true;
            break;
        }
        let needed = rendered.len() + 1;
        if out.len().saturating_add(needed) > MAX_WS_DIFF_BYTES {
            truncated = true;
            break;
        }
        out.push_str(&rendered);
        out.push('\n');
    }

    (out, redacted, truncated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "onyx_ws_view_{tag}_{}_{n}_{nanos}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn git_in(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output()
            .expect("spawn git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn init_repo(dir: &Path) {
        git_in(dir, &["init", "-q"]);
        git_in(dir, &["config", "user.name", "Test"]);
        git_in(dir, &["config", "user.email", "test@example.com"]);
    }

    #[test]
    fn git_runner_ignores_repo_fsmonitor_and_external_diff() {
        let tmp = TempDir::new("canaries");
        init_repo(tmp.path());
        fs::write(tmp.path().join("a.txt"), "hello\n").unwrap();
        git_in(tmp.path(), &["add", "a.txt"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);
        fs::write(tmp.path().join("a.txt"), "hello world\n").unwrap();

        let fsm_canary = tmp.path().join("fsm_canary");
        let diff_canary = tmp.path().join("diff_canary");
        #[cfg(unix)]
        {
            let fsm_script = tmp.path().join("fsm.sh");
            let diff_script = tmp.path().join("diff.sh");
            fs::write(
                &fsm_script,
                format!("#!/bin/sh\necho hit > \"{}\"\n", fsm_canary.display()),
            )
            .unwrap();
            fs::write(
                &diff_script,
                format!("#!/bin/sh\necho hit > \"{}\"\n", diff_canary.display()),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            for p in [&fsm_script, &diff_script] {
                let mut perm = fs::metadata(p).unwrap().permissions();
                perm.set_mode(0o755);
                fs::set_permissions(p, perm).unwrap();
            }
            git_in(
                tmp.path(),
                &["config", "core.fsmonitor", fsm_script.to_str().unwrap()],
            );
            git_in(
                tmp.path(),
                &["config", "diff.external", diff_script.to_str().unwrap()],
            );
        }
        #[cfg(windows)]
        {
            let fsm_cmd = format!("cmd /c echo hit > \"{}\"", fsm_canary.display());
            let diff_cmd = format!("cmd /c echo hit > \"{}\"", diff_canary.display());
            git_in(tmp.path(), &["config", "core.fsmonitor", &fsm_cmd]);
            git_in(tmp.path(), &["config", "diff.external", &diff_cmd]);
        }

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert!(!fsm_canary.exists(), "core.fsmonitor canary must not run");
        assert!(!diff_canary.exists(), "diff.external canary must not run");
    }

    #[test]
    fn git_runner_does_not_rewrite_index() {
        let tmp = TempDir::new("index");
        init_repo(tmp.path());
        fs::write(tmp.path().join("a.txt"), "v1\n").unwrap();
        git_in(tmp.path(), &["add", "a.txt"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        let index_path = tmp.path().join(".git").join("index");
        let before_bytes = fs::read(&index_path).unwrap();
        let before_mtime = fs::metadata(&index_path).unwrap().modified().unwrap();

        fs::write(tmp.path().join("a.txt"), "v2\n").unwrap();
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);

        let after_bytes = fs::read(&index_path).unwrap();
        let after_mtime = fs::metadata(&index_path).unwrap().modified().unwrap();
        assert_eq!(before_bytes, after_bytes);
        assert_eq!(before_mtime, after_mtime);
    }

    #[test]
    fn git_runner_kills_on_timeout() {
        let tmp = TempDir::new("timeout");
        let bin_dir = tmp.path().join("bin");
        fs::create_dir_all(&bin_dir).unwrap();

        #[cfg(unix)]
        {
            let fake_git = bin_dir.join("git");
            fs::write(&fake_git, "#!/bin/sh\nexec sleep 30\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&fake_git).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&fake_git, perms).unwrap();
        }
        #[cfg(windows)]
        {
            let fake_git = bin_dir.join("git.cmd");
            fs::write(&fake_git, "@echo off\r\nping -n 31 127.0.0.1 >nul\r\n").unwrap();
        }

        let mut paths = vec![bin_dir];
        if let Some(sys) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&sys));
        }
        let joined = std::env::join_paths(paths).unwrap();
        let runner = GitRunner::with_limits(
            tmp.path().to_path_buf(),
            Duration::from_millis(400),
            WS_GIT_MAX_OUTPUT,
            WS_GIT_MAX_STDERR,
        )
        .with_path_override(joined);

        let start = Instant::now();
        let err = runner.run(&["status"]).expect_err("must time out");
        let elapsed = start.elapsed();
        assert_eq!(err, GitFailure::Timeout);
        assert!(
            elapsed < Duration::from_secs(7),
            "timeout must kill quickly, took {elapsed:?}"
        );
    }

    #[test]
    fn git_runner_caps_output() {
        let tmp = TempDir::new("cap");
        init_repo(tmp.path());
        fs::write(tmp.path().join("big.txt"), "x".repeat(4096)).unwrap();
        git_in(tmp.path(), &["add", "big.txt"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        let runner = GitRunner::with_limits(
            tmp.path().to_path_buf(),
            Duration::from_secs(5),
            256,
            WS_GIT_MAX_STDERR,
        );
        let err = runner
            .run(&["show", "HEAD:big.txt"])
            .expect_err("must hit output cap");
        assert_eq!(err, GitFailure::OutputCap);
    }

    #[test]
    fn status_lists_added_modified_deleted_untracked_sorted_by_path() {
        let tmp = TempDir::new("basic");
        init_repo(tmp.path());
        fs::write(tmp.path().join("stats.py"), "a = 1\nb = 2\n").unwrap();
        fs::write(tmp.path().join("old.py"), "old = True\n").unwrap();
        git_in(tmp.path(), &["add", "stats.py", "old.py"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        fs::write(tmp.path().join("notes.txt"), "hello\nworld\n").unwrap();
        fs::write(tmp.path().join("stats.py"), "a = 1\nb = 3\nc = 4\n").unwrap();
        fs::remove_file(tmp.path().join("old.py")).unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert_eq!(res.reason, None);
        assert_eq!(res.base, "HEAD");
        assert_eq!(res.total, 3);
        assert!(!res.truncated);
        assert_eq!(res.hidden, 0);

        let paths: Vec<_> = res.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["notes.txt", "old.py", "stats.py"]);

        assert_eq!(res.files[0].status, WsStatus::Added);
        assert_eq!(res.files[0].kind, WsKind::Text);
        assert_eq!(res.files[0].added, Some(2));
        assert_eq!(res.files[0].removed, Some(0));
        assert_eq!(res.files[0].fp.len(), 16);

        assert_eq!(res.files[1].status, WsStatus::Deleted);
        assert_eq!(res.files[1].size, None);
        assert_eq!(res.files[1].removed, Some(1));

        assert_eq!(res.files[2].status, WsStatus::Modified);
        assert_eq!(res.files[2].added, Some(2));
        assert_eq!(res.files[2].removed, Some(1));
    }

    #[test]
    fn status_uses_empty_tree_before_first_commit() {
        let tmp = TempDir::new("empty_tree");
        init_repo(tmp.path());
        fs::write(tmp.path().join("first.txt"), "hi\n").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert_eq!(res.base, "empty-tree");
        assert_eq!(res.head_oid, None);
        assert_eq!(res.total, 1);
        assert_eq!(res.files[0].path, "first.txt");
        assert_eq!(res.files[0].status, WsStatus::Added);
    }

    #[test]
    fn status_reports_not_git_and_git_missing() {
        let tmp = TempDir::new("not_git");
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(!res.available);
        assert_eq!(res.reason, Some("not_git"));
        assert!(res.files.is_empty());
        assert_eq!(res.total, 0);

        let empty_bin = tmp.path().join("empty_bin");
        fs::create_dir_all(&empty_bin).unwrap();
        let runner_missing =
            GitRunner::new(tmp.path().to_path_buf()).with_path_override(empty_bin.into_os_string());
        let res_missing = compute_status(&runner_missing, None, &WsView::Live);
        assert!(!res_missing.available);
        assert_eq!(res_missing.reason, Some("git_missing"));
    }

    #[test]
    fn status_in_repo_subdirectory_is_relative_and_ignores_outside_changes() {
        let tmp = TempDir::new("subdir");
        init_repo(tmp.path());
        fs::create_dir_all(tmp.path().join("sub")).unwrap();
        fs::create_dir_all(tmp.path().join("other")).unwrap();
        fs::write(tmp.path().join("sub/a.txt"), "v1\n").unwrap();
        fs::write(tmp.path().join("other/b.txt"), "v1\n").unwrap();
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        fs::write(tmp.path().join("sub/a.txt"), "v2\n").unwrap();
        fs::write(tmp.path().join("other/b.txt"), "v2\n").unwrap();
        fs::write(tmp.path().join("other/new.txt"), "outside\n").unwrap();

        let runner = GitRunner::new(tmp.path().join("sub"));
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        let paths: Vec<_> = res.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["a.txt"]);
    }

    #[test]
    fn status_digest_changes_on_same_counts_edit() {
        let tmp = TempDir::new("digest_edit");
        init_repo(tmp.path());
        fs::write(tmp.path().join("stats.py"), "x = 0\n").unwrap();
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        fs::write(tmp.path().join("stats.py"), "x = 1\n").unwrap();
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let first = compute_status(&runner, None, &WsView::Live);

        // Sigue siendo +1 -1, pero distinto contenido/tamaño.
        fs::write(tmp.path().join("stats.py"), "x = 22\n").unwrap();
        let second = compute_status(&runner, None, &WsView::Live);

        assert_eq!(first.files[0].added, Some(1));
        assert_eq!(first.files[0].removed, Some(1));
        assert_eq!(second.files[0].added, Some(1));
        assert_eq!(second.files[0].removed, Some(1));
        assert_ne!(first.digest, second.digest);
    }

    #[test]
    fn status_digest_stable_without_changes() {
        let tmp = TempDir::new("digest_stable");
        init_repo(tmp.path());
        fs::write(tmp.path().join("a.txt"), "v1\n").unwrap();
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);
        fs::write(tmp.path().join("a.txt"), "v2\n").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let a = compute_status(&runner, None, &WsView::Live);
        let b = compute_status(&runner, None, &WsView::Live);
        assert_eq!(a.digest, b.digest);
    }

    #[test]
    fn status_file_fp_changes_on_same_counts_edit_and_is_stable_otherwise() {
        let tmp = TempDir::new("fp_edit");
        init_repo(tmp.path());
        fs::write(tmp.path().join("stats.py"), "x = 0\n").unwrap();
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        fs::write(tmp.path().join("stats.py"), "x = 1\n").unwrap();
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let first = compute_status(&runner, None, &WsView::Live);
        let repeat = compute_status(&runner, None, &WsView::Live);
        assert_eq!(first.files[0].fp, repeat.files[0].fp);

        fs::write(tmp.path().join("stats.py"), "x = 222\n").unwrap();
        let second = compute_status(&runner, None, &WsView::Live);
        assert_ne!(first.files[0].fp, second.files[0].fp);
    }

    #[test]
    fn status_hides_secret_like_ignored_and_fs_read_denied_paths_and_counts_them() {
        let tmp = TempDir::new("hidden");
        init_repo(tmp.path());
        fs::write(tmp.path().join("notes.txt"), "ok\n").unwrap();
        fs::write(tmp.path().join(".env"), "API_KEY=secret\n").unwrap();
        fs::create_dir_all(tmp.path().join("snapshots")).unwrap();
        fs::write(tmp.path().join("snapshots/snap.bin"), "ignored\n").unwrap();
        fs::write(tmp.path().join("private.txt"), "denied\n").unwrap();

        let mut policy = WorkspacePolicy::new(tmp.path()).unwrap();
        policy.permissions.deny.push("fs_read(private.txt)".into());

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, Some(&policy), &WsView::Live);
        assert!(res.available);
        let paths: Vec<_> = res.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["notes.txt"]);
        assert_eq!(res.hidden, 3);
    }

    #[test]
    fn status_caps_files_and_sets_truncated() {
        let tmp = TempDir::new("cap_files");
        init_repo(tmp.path());
        for i in 0..2100 {
            let name = format!("f_{i:04}.txt");
            fs::write(tmp.path().join(name), "a\n").unwrap();
        }
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert_eq!(res.files.len(), MAX_WS_FILES);
        assert_eq!(res.total, 2100);
        assert!(res.truncated);
    }

    #[test]
    fn untracked_binary_and_too_large_are_classified_without_full_read() {
        let tmp = TempDir::new("classify");
        init_repo(tmp.path());
        fs::write(tmp.path().join("big.txt"), "a".repeat(300 * 1024)).unwrap();
        fs::write(tmp.path().join("bin.dat"), b"hello\0world").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert_eq!(res.files.len(), 2);

        let bin = res.files.iter().find(|f| f.path == "bin.dat").unwrap();
        assert_eq!(bin.kind, WsKind::Binary);
        assert_eq!(bin.added, None);
        assert_eq!(bin.removed, None);

        let big = res.files.iter().find(|f| f.path == "big.txt").unwrap();
        assert_eq!(big.kind, WsKind::TooLarge);
        assert_eq!(big.added, None);
        assert_eq!(big.removed, None);
    }

    #[test]
    fn tracked_file_over_256k_still_reports_text_and_diff() {
        let tmp = TempDir::new("tracked_large");
        init_repo(tmp.path());
        let mut body = String::with_capacity(300 * 1024);
        for i in 0..8000 {
            body.push_str(&format!("line {i:05} padding text for size\n"));
        }
        assert!(body.len() as u64 > MAX_WS_FILE_BYTES);
        fs::write(tmp.path().join("large.rs"), &body).unwrap();
        git_in(tmp.path(), &["add", "large.rs"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "add large"]);

        body.push_str("// appended single line\n");
        fs::write(tmp.path().join("large.rs"), &body).unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        assert!(status.available);
        let entry = status.files.iter().find(|f| f.path == "large.rs").unwrap();
        assert_eq!(entry.kind, WsKind::Text);
        assert_eq!(entry.added, Some(1));
        assert_eq!(entry.removed, Some(0));

        let diff = compute_diff(&runner, None, &WsView::Live, &status, "large.rs").unwrap();
        assert_eq!(diff.kind, WsKind::Text);
        assert!(
            diff.diff
                .as_deref()
                .unwrap_or("")
                .contains("+// appended single line")
        );
    }

    #[test]
    fn tracked_staged_unstaged_and_untracked_flags_are_reported() {
        let tmp = TempDir::new("git_flags");
        init_repo(tmp.path());
        fs::write(tmp.path().join("mod.rs"), "v1\n").unwrap();
        git_in(tmp.path(), &["add", "mod.rs"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        // 1. Staged added file
        fs::write(tmp.path().join("staged_new.rs"), "new\n").unwrap();
        git_in(tmp.path(), &["add", "staged_new.rs"]);
        // 2. Unstaged modified tracked file
        fs::write(tmp.path().join("mod.rs"), "v2\n").unwrap();
        // 3. Untracked file
        fs::write(tmp.path().join("scratch.txt"), "hello\n").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        assert!(status.available);

        let staged_new = status
            .files
            .iter()
            .find(|f| f.path == "staged_new.rs")
            .unwrap();
        assert!(!staged_new.untracked);
        assert!(staged_new.staged);

        let modified = status.files.iter().find(|f| f.path == "mod.rs").unwrap();
        assert!(!modified.untracked);
        assert!(!modified.staged);

        let scratch = status
            .files
            .iter()
            .find(|f| f.path == "scratch.txt")
            .unwrap();
        assert!(scratch.untracked);
        assert!(!scratch.staged);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_listed_as_symlink_and_never_read() {
        let tmp = TempDir::new("symlink");
        let outside = TempDir::new("symlink_outside");
        init_repo(tmp.path());
        let secret = outside.path().join("secret.txt");
        fs::write(&secret, "CANARY-OUTSIDE\n").unwrap();
        std::os::unix::fs::symlink(&secret, tmp.path().join("link.txt")).unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.files[0].path, "link.txt");
        assert_eq!(res.files[0].kind, WsKind::Symlink);
        assert_eq!(res.files[0].added, None);
        assert_eq!(res.files[0].removed, None);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_parent_directory_is_not_followed() {
        let tmp = TempDir::new("symlink_dir");
        let outside = TempDir::new("symlink_dir_outside");
        init_repo(tmp.path());
        fs::write(outside.path().join("canary.txt"), "DO-NOT-READ\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("link")).unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert!(
            res.files.iter().all(|f| !f.path.starts_with("link/")),
            "must never list paths under symlinked dir: {:?}",
            res.files
        );
        if let Some(entry) = res.files.iter().find(|f| f.path == "link") {
            assert_eq!(entry.kind, WsKind::Symlink);
        }
        // Verificación directa del guard de confinamiento con ruta hija sintética.
        assert!(classify_untracked(tmp.path(), "link/canary.txt".to_string()).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn fifo_is_never_opened() {
        let tmp = TempDir::new("fifo");
        init_repo(tmp.path());
        let fifo = tmp.path().join("pipe_in");
        let status = Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo");
        assert!(status.success(), "mkfifo failed");

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let start = Instant::now();
        let res = compute_status(&runner, None, &WsView::Live);
        assert!(res.available);
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "compute_status must never block on FIFO"
        );
        // También comprobar la clasificación directa del FIFO: no debe bloquearse ni abrirlo.
        let classified = classify_untracked(tmp.path(), "pipe_in".to_string());
        assert!(classified.is_some());
        assert_eq!(classified.unwrap().kind, WsKind::Binary);
    }

    fn fake_result(hidden: u64, head_oid: &str) -> StatusResult {
        let mut res = StatusResult {
            available: true,
            reason: None,
            base: "HEAD",
            head_oid: Some(head_oid.to_string()),
            files: Vec::new(),
            total: 0,
            truncated: false,
            hidden,
            digest: [0u8; 32],
        };
        res.digest = compute_digest(&res);
        res
    }

    #[test]
    fn unchanged_digest_does_not_bump_rev() {
        let quit = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);
        let watch = WorkspaceWatch::spawn_with(
            "0123456789abcdef".to_string(),
            Arc::clone(&quit),
            Box::new(move |_| {
                calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(0, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        let first = watch.fresh(Duration::from_secs(2)).expect("first snapshot");
        let second = watch
            .fresh(Duration::from_secs(2))
            .expect("second snapshot");
        assert_eq!(first.rev, 1);
        assert_eq!(second.rev, 1);
        assert_eq!(first.boot, "0123456789abcdef");
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn changed_digest_bumps_rev() {
        let quit = Arc::new(AtomicBool::new(false));
        let step = Arc::new(AtomicU64::new(0));
        let step_cl = Arc::clone(&step);
        let watch = WorkspaceWatch::spawn_with(
            "fedcba9876543210".to_string(),
            Arc::clone(&quit),
            Box::new(move |_| {
                let n = step_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        let first = watch.fresh(Duration::from_secs(2)).unwrap();
        let second = watch.fresh(Duration::from_secs(2)).unwrap();
        assert_eq!(first.rev, 1);
        assert_eq!(second.rev, 2);
        let parsed: serde_json::Value = serde_json::from_str(&second.json).unwrap();
        assert_eq!(parsed["schema"], "onyx.web.workspace.v1");
        assert_eq!(parsed["view_id"], "live:fedcba9876543210:2");

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn fresh_waits_for_result_and_times_out_with_cached() {
        let quit = Arc::new(AtomicBool::new(false));
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let gate_cl = Arc::clone(&gate);
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);

        let watch = WorkspaceWatch::spawn_with(
            "1111222233334444".to_string(),
            Arc::clone(&quit),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                if n == 1 {
                    let (lock, cv) = &*gate_cl;
                    let mut open = lock.lock().unwrap();
                    while !*open {
                        open = cv.wait(open).unwrap();
                    }
                }
                fake_result(n, "bbbbbbbbbbbbbbbb")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        let cached = watch.fresh(Duration::from_secs(2)).unwrap();
        assert_eq!(cached.rev, 1);

        // El segundo cálculo queda bloqueado en `gate`: fresh debe vencer y devolver el cacheado.
        let start = Instant::now();
        let timed_out = watch.fresh(Duration::from_millis(120)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(timed_out.rev, 1);

        // Liberar el gate y verificar que el nuevo resultado sí se publica.
        {
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if watch.current().is_some_and(|s| s.rev == 2) {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(watch.current().unwrap().rev, 2);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn watch_thread_exits_on_quit() {
        let quit = Arc::new(AtomicBool::new(false));
        let watch = WorkspaceWatch::spawn_with(
            "abcdef0123456789".to_string(),
            Arc::clone(&quit),
            Box::new(|_| fake_result(0, "cccccccccccccccc")),
            Box::new(Instant::now),
        )
        .unwrap();

        let start = Instant::now();
        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "onyx-ws-watch must join within 1 s, took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn diff_rejects_bad_paths() {
        let tmp = TempDir::new("diff_bad_paths");
        init_repo(tmp.path());
        fs::write(tmp.path().join("ok.txt"), "hi\n").unwrap();
        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);

        let sentinel = Path::new("/tmp/x");
        let sentinel_existed_before = sentinel.exists();

        let bad_cases = [
            "",
            "/etc/passwd",
            "../x",
            "a/../b",
            "./a",
            "-x",
            "--output=/tmp/x",
            "a\0b",
            "a\\b",
            "%2e%2e%2fsecret",
            // Pathspec magic/globs: nunca deben llegar a `git diff -- <path>`.
            ":(top).env",
            ":(glob)**/*.rs",
            ":!README.md",
            "^README.md",
            "*.rs",
            "a?b.txt",
            "[ab].txt",
            "a\nb",
        ];
        for bad in bad_cases {
            assert_eq!(
                validate_rel_path(bad),
                Err(DiffError::BadPath),
                "expected BadPath for {bad:?}"
            );
            assert_eq!(
                compute_diff(&runner, None, &WsView::Live, &status, bad),
                Err(DiffError::BadPath),
                "compute_diff must reject {bad:?}"
            );
        }
        let too_long = "a".repeat(MAX_REL_PATH_BYTES + 1);
        assert_eq!(validate_rel_path(&too_long), Err(DiffError::BadPath));
        if !sentinel_existed_before {
            assert!(!sentinel.exists(), "/tmp/x must never be created");
        }
    }

    #[cfg(unix)]
    #[test]
    fn diff_literal_pathspec_cannot_read_control_plane_secret() {
        // Regresión: un fichero cambiado con nombre `:(top).env` no debe servir
        // de pathspec mágico para leer el diff de `.env` (control plane oculto).
        let tmp = TempDir::new("diff_pathspec_magic");
        init_repo(tmp.path());
        fs::write(tmp.path().join(".env"), "SECRET=initial\n").unwrap();
        fs::write(tmp.path().join(":(top).env"), "literal v1\n").unwrap();
        git_in(tmp.path(), &["add", "-A"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);
        fs::write(tmp.path().join(".env"), "SECRET=initial\nSECRET=leaked\n").unwrap();
        fs::write(tmp.path().join(":(top).env"), "literal v2\n").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        assert!(
            status.files.iter().all(|f| f.path != ".env"),
            ".env must stay hidden from the status changeset"
        );
        assert!(
            status.files.iter().any(|f| f.path == ":(top).env"),
            "the literal magic-named file is a normal changed member"
        );
        // Frontera HTTP: la ruta con pathspec magic se rechaza directamente.
        assert_eq!(
            compute_diff(&runner, None, &WsView::Live, &status, ":(top).env"),
            Err(DiffError::BadPath)
        );
        // Defensa en profundidad: incluso invocando git con ese argumento,
        // GIT_LITERAL_PATHSPECS lo trata como el fichero literal.
        let out = runner
            .run(&["diff", "--no-color", "HEAD", "--", ":(top).env"])
            .expect("git diff runs");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("literal v2"),
            "diff must show the literal file: {text}"
        );
        assert!(
            !text.contains("SECRET=leaked"),
            "must not leak .env content: {text}"
        );
    }

    #[test]
    fn diff_rejects_paths_not_in_changeset() {
        let tmp = TempDir::new("diff_not_changed");
        init_repo(tmp.path());
        fs::write(tmp.path().join("README.md"), "hello\n").unwrap();
        git_in(tmp.path(), &["add", "README.md"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        assert_eq!(
            compute_diff(&runner, None, &WsView::Live, &status, "README.md"),
            Err(DiffError::NotChanged)
        );
    }

    #[test]
    fn diff_strips_headers_and_starts_at_hunk() {
        let tmp = TempDir::new("diff_headers");
        init_repo(tmp.path());
        fs::write(tmp.path().join("stats.py"), "a\nb\nc\n").unwrap();
        git_in(tmp.path(), &["add", "stats.py"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);
        fs::write(tmp.path().join("stats.py"), "a\nB\nc\nd\n").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        let res = compute_diff(&runner, None, &WsView::Live, &status, "stats.py").unwrap();
        assert_eq!(res.status, WsStatus::Modified);
        assert_eq!(res.kind, WsKind::Text);
        assert!(!res.truncated);
        assert!(!res.redacted);
        let diff = res.diff.expect("text diff");
        assert_eq!(diff, "@@ -1,3 +1,4 @@\n a\n-b\n+B\n c\n+d\n");
        assert!(!diff.contains("diff --git"));
        assert!(!diff.contains("+++ "));
        assert!(!diff.contains("--- "));
    }

    #[test]
    fn diff_synthesizes_untracked_file() {
        let tmp = TempDir::new("diff_untracked");
        init_repo(tmp.path());
        fs::write(tmp.path().join("notes.txt"), "hello\n").unwrap();
        fs::write(tmp.path().join("bin.dat"), b"a\0b").unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);

        let res = compute_diff(&runner, None, &WsView::Live, &status, "notes.txt").unwrap();
        assert_eq!(res.status, WsStatus::Added);
        assert_eq!(res.kind, WsKind::Text);
        assert_eq!(res.diff.as_deref(), Some("@@ -0,0 +1,1 @@\n+hello\n"));

        let bin = compute_diff(&runner, None, &WsView::Live, &status, "bin.dat").unwrap();
        assert_eq!(bin.kind, WsKind::Binary);
        assert_eq!(bin.diff, None);
    }

    #[test]
    fn diff_truncates_bytes_lines_and_long_lines() {
        let tmp = TempDir::new("diff_truncate");
        init_repo(tmp.path());
        fs::write(tmp.path().join("huge.txt"), "header\n").unwrap();
        git_in(tmp.path(), &["add", "huge.txt"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);

        let mut modified = format!("{}\n", "x".repeat(10_000));
        for i in 0..5000 {
            modified.push_str(&format!("new_line_{i:04}_payload_padding_for_bytes\n"));
        }
        fs::write(tmp.path().join("huge.txt"), &modified).unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        let res = compute_diff(&runner, None, &WsView::Live, &status, "huge.txt").unwrap();
        assert!(res.truncated);
        let diff = res.diff.unwrap();
        assert!(diff.len() <= MAX_WS_DIFF_BYTES);
        assert!(diff.lines().count() <= MAX_WS_DIFF_LINES);
        assert!(
            diff.lines().any(|l| l.ends_with(LINE_TRUNCATED_SUFFIX)),
            "long line must end with truncation suffix"
        );
    }

    #[test]
    fn diff_scrubs_secrets_and_sets_redacted() {
        let tmp = TempDir::new("diff_scrub");
        init_repo(tmp.path());
        fs::write(tmp.path().join("config.py"), "key = none\n").unwrap();
        git_in(tmp.path(), &["add", "config.py"]);
        git_in(tmp.path(), &["commit", "-q", "-m", "init"]);
        fs::write(
            tmp.path().join("config.py"),
            "key = sk-abcdefghijklmnopqrstuvwxyz\n",
        )
        .unwrap();

        let runner = GitRunner::new(tmp.path().to_path_buf());
        let status = compute_status(&runner, None, &WsView::Live);
        let res = compute_diff(&runner, None, &WsView::Live, &status, "config.py").unwrap();
        assert!(res.redacted);
        let diff = res.diff.unwrap();
        assert!(
            diff.contains(&format!("+key = {WS_REDACTION_MARK}")),
            "got diff:\n{diff}"
        );
    }

    #[test]
    fn diff_replaces_redacted_with_presentation_mark() {
        let (out, redacted, truncated) =
            redact_and_bound_diff("@@ -1,1 +1,1 @@\n+token = sk-abcdefghijklmnopqrstuvwxyz\n");
        assert!(redacted);
        assert!(!truncated);
        assert!(out.contains(&format!("+token = {WS_REDACTION_MARK}")));
        assert!(!out.contains("[REDACTED]"));
    }

    #[test]
    fn diff_never_emits_raw_secret() {
        let secret = "sk-abcdefghijklmnopqrstuvwxyz";
        let (out, redacted, _) =
            redact_and_bound_diff(&format!("@@ -1,1 +1,1 @@\n-old = 1\n+new = {secret}\n"));
        assert!(redacted);
        assert!(!out.contains(secret));
        assert!(!out.contains("[REDACTED]"));
    }

    #[test]
    fn scrub_secrets_token_unchanged_outside_panel() {
        let scrubbed = scrub_secrets("key = sk-abcdefghijklmnopqrstuvwxyz");
        assert!(scrubbed.contains("[REDACTED]"));
        assert!(!scrubbed.contains(WS_REDACTION_MARK));
    }

    fn wait_calls(calls: &AtomicU64, want: u64, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if calls.load(Ordering::SeqCst) >= want {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        calls.load(Ordering::SeqCst) >= want
    }

    #[test]
    fn tick_triggers_are_rate_limited_to_one_per_interval() {
        let quit = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicUsize::new(1));
        let now = Arc::new(Mutex::new(Instant::now()));
        let now_cl = Arc::clone(&now);
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);

        let watch = WorkspaceWatch::spawn_with_viewers(
            "aaaa0000bbbb1111".to_string(),
            Arc::clone(&quit),
            viewers,
            Duration::from_millis(1000),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(move || *now_cl.lock().unwrap()),
        )
        .unwrap();

        // 1er tick en t=0 corre inmediatamente.
        watch.trigger(WsCause::Tick, 1);
        assert!(wait_calls(&calls, 1, Duration::from_secs(1)));

        // 9 ticks más dentro de la ventana de 1 s quedan coalescidos.
        for t in 2..=10 {
            *now.lock().unwrap() += Duration::from_millis(80);
            watch.trigger(WsCause::Tick, t);
        }
        thread::sleep(Duration::from_millis(80));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "ticks inside the 1s window must not run early"
        );

        // Al cumplirse el intervalo de 1 s, se ejecuta una sola recomputación coalescida.
        *now.lock().unwrap() += Duration::from_millis(500);
        watch.notify_clock();
        assert!(wait_calls(&calls, 2, Duration::from_secs(1)));
        thread::sleep(Duration::from_millis(60));
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn tool_trigger_is_urgent_and_bypasses_interval() {
        let quit = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicUsize::new(1));
        let now = Arc::new(Mutex::new(Instant::now()));
        let now_cl = Arc::clone(&now);
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);

        let watch = WorkspaceWatch::spawn_with_viewers(
            "aaaa0000bbbb2222".to_string(),
            Arc::clone(&quit),
            viewers,
            Duration::from_secs(10),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(move || *now_cl.lock().unwrap()),
        )
        .unwrap();

        // Un Tick deja abierta la ventana de 10 s.
        watch.trigger(WsCause::Tick, 1);
        assert!(wait_calls(&calls, 1, Duration::from_secs(1)));

        // Sin avanzar el reloj, un trigger Tool salta la ventana inmediatamente.
        watch.trigger(WsCause::Tool, 1);
        assert!(
            wait_calls(&calls, 2, Duration::from_secs(1)),
            "Tool trigger must bypass tick interval"
        );

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn trigger_during_run_causes_exactly_one_rerun() {
        let quit = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicUsize::new(1));
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);
        let entered = Arc::new((Mutex::new(false), Condvar::new()));
        let entered_cl = Arc::clone(&entered);
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let release_cl = Arc::clone(&release);

        let watch = WorkspaceWatch::spawn_with_viewers(
            "aaaa0000bbbb3333".to_string(),
            Arc::clone(&quit),
            viewers,
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    {
                        let (l, cv) = &*entered_cl;
                        *l.lock().unwrap() = true;
                        cv.notify_all();
                    }
                    let (l, cv) = &*release_cl;
                    let mut ok = l.lock().unwrap();
                    while !*ok {
                        ok = cv.wait(ok).unwrap();
                    }
                }
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        watch.trigger(WsCause::Tool, 1);
        {
            let (l, cv) = &*entered;
            let mut started = l.lock().unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while !*started && Instant::now() < deadline {
                let rem = deadline.saturating_duration_since(Instant::now());
                let (next, _) = cv.wait_timeout(started, rem).unwrap();
                started = next;
            }
            assert!(*started, "first run never started");
        }

        // Tres triggers durante la ejecución activa → exactamente 1 rerun al terminar.
        watch.trigger(WsCause::Tool, 2);
        watch.trigger(WsCause::Tool, 3);
        watch.trigger(WsCause::Tick, 4);

        {
            let (l, cv) = &*release;
            *l.lock().unwrap() = true;
            cv.notify_all();
        }

        assert!(wait_calls(&calls, 2, Duration::from_secs(2)));
        thread::sleep(Duration::from_millis(80));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "multiple triggers during a run must coalesce into exactly one rerun"
        );

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn no_subscribers_marks_dirty_and_connect_recomputes() {
        let quit = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);

        let watch = WorkspaceWatch::spawn_with_viewers(
            "aaaa0000bbbb4444".to_string(),
            Arc::clone(&quit),
            Arc::clone(&viewers),
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        for i in 0..5 {
            watch.trigger(WsCause::Tool, i);
        }
        thread::sleep(Duration::from_millis(80));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "idle server with 0 SSE clients must not run recomputations"
        );

        viewers.store(1, Ordering::Release);
        watch.on_subscriber_connected();
        assert!(wait_calls(&calls, 1, Duration::from_secs(2)));

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn status_request_while_dirty_recomputes() {
        let quit = Arc::new(AtomicBool::new(false));
        let viewers = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);

        let watch = WorkspaceWatch::spawn_with_viewers(
            "aaaa0000bbbb5555".to_string(),
            Arc::clone(&quit),
            viewers,
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            Box::new(move |_| {
                let n = calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        let s1 = watch.initial_or_current(Duration::from_secs(2)).unwrap();
        assert_eq!(s1.rev, 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Con 0 suscriptores SSE, un trigger marca `dirty` sin ejecutar git todavía.
        watch.trigger(WsCause::Tool, 1);
        thread::sleep(Duration::from_millis(60));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // D-20: una petición de status sin `fresh` estando dirty recomputa.
        let s2 = watch.initial_or_current(Duration::from_secs(2)).unwrap();
        assert_eq!(s2.rev, 2);
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn changed_digest_bumps_rev_and_appends_history() {
        let quit = Arc::new(AtomicBool::new(false));
        let step = Arc::new(AtomicU64::new(0));
        let step_cl = Arc::clone(&step);
        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let events_cl = Arc::clone(&events);

        let watch = WorkspaceWatch::spawn_with_options(
            "3f9a1c0d5e7b2a64".to_string(),
            Arc::clone(&quit),
            Arc::new(AtomicUsize::new(1)),
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            Some(Arc::new(move |ev| {
                events_cl.lock().unwrap().push(ev);
            })),
            Box::new(move |_| {
                let n = step_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "aaaaaaaaaaaaaaaa")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        watch.trigger(WsCause::Initial, 0);
        assert!(wait_calls(&step, 1, Duration::from_secs(2)));
        watch.trigger(WsCause::Tool, 42);
        assert!(wait_calls(&step, 2, Duration::from_secs(2)));

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && events.lock().unwrap().len() < 2 {
            thread::sleep(Duration::from_millis(10));
        }
        let evs = events.lock().unwrap();
        assert_eq!(evs.len(), 2);
        let parsed: serde_json::Value = serde_json::from_str(&evs[1]).unwrap();
        assert_eq!(parsed["schema"], "onyx.web.workspace.v1");
        assert_eq!(parsed["boot"], "3f9a1c0d5e7b2a64");
        assert_eq!(parsed["rev"], 2);
        assert_eq!(parsed["tick"], 42);
        assert_eq!(parsed["cause"], "tool");
        let hist = parsed["history"].as_array().unwrap();
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0]["rev"], 1);
        assert_eq!(hist[0]["tick"], 0);
        assert_eq!(hist[0]["anchor_tick"], 0);
        assert_eq!(hist[1]["rev"], 2);
        assert_eq!(hist[1]["tick"], 42);
        assert_eq!(hist[1]["anchor_tick"], 43);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn history_is_capped_at_128() {
        let quit = Arc::new(AtomicBool::new(false));
        let step = Arc::new(AtomicU64::new(0));
        let step_cl = Arc::clone(&step);

        let watch = WorkspaceWatch::spawn_with_options(
            "1111000022220000".to_string(),
            Arc::clone(&quit),
            Arc::new(AtomicUsize::new(1)),
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            None,
            Box::new(move |_| {
                let n = step_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(n, "bbbbbbbbbbbbbbbb")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        for i in 1..=130u64 {
            let snap = watch.fresh(Duration::from_secs(2)).unwrap();
            assert_eq!(snap.rev, i);
        }
        let ev: serde_json::Value =
            serde_json::from_str(&watch.last_event_json().unwrap()).unwrap();
        let hist = ev["history"].as_array().unwrap();
        assert_eq!(hist.len(), WS_HISTORY_CAP);
        assert_eq!(hist.first().unwrap()["rev"], 3);
        assert_eq!(hist.last().unwrap()["rev"], 130);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn rewind_truncates_history_after_tick_and_emits_once() {
        let quit = Arc::new(AtomicBool::new(false));
        let current_hidden = Arc::new(AtomicU64::new(0));
        let hidden_cl = Arc::clone(&current_hidden);
        let calls = Arc::new(AtomicU64::new(0));
        let calls_cl = Arc::clone(&calls);
        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let events_cl = Arc::clone(&events);

        let watch = WorkspaceWatch::spawn_with_options(
            "2222000033330000".to_string(),
            Arc::clone(&quit),
            Arc::new(AtomicUsize::new(1)),
            Duration::from_millis(WS_TICK_MIN_INTERVAL_MS),
            Some(Arc::new(move |ev| {
                events_cl.lock().unwrap().push(ev);
            })),
            Box::new(move |_| {
                calls_cl.fetch_add(1, Ordering::SeqCst);
                fake_result(hidden_cl.load(Ordering::SeqCst), "cccccccccccccccc")
            }),
            Box::new(Instant::now),
        )
        .unwrap();

        // Crear entradas en ticks 10, 20 y 30.
        for (idx, tick) in [10u64, 20, 30].into_iter().enumerate() {
            current_hidden.store((idx + 1) as u64, Ordering::SeqCst);
            watch.trigger(WsCause::Tool, tick);
            assert!(wait_calls(&calls, (idx + 1) as u64, Duration::from_secs(2)));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && events.lock().unwrap().len() < 3 {
            thread::sleep(Duration::from_millis(10));
        }

        // Rewind a tick 15 SIN cambiar el digest → debe truncar >15 y emitir exactamente 1 evento.
        watch.trigger(WsCause::Rewind, 15);
        assert!(wait_calls(&calls, 4, Duration::from_secs(2)));
        let deadline2 = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline2 && events.lock().unwrap().len() < 4 {
            thread::sleep(Duration::from_millis(10));
        }

        let evs = events.lock().unwrap();
        assert_eq!(evs.len(), 4);
        let parsed: serde_json::Value = serde_json::from_str(&evs[3]).unwrap();
        assert_eq!(parsed["cause"], "rewind");
        assert_eq!(parsed["rev"], 3, "unchanged digest keeps rev");
        let hist = parsed["history"].as_array().unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0]["tick"], 10);

        quit.store(true, Ordering::Release);
        watch.notify_shutdown();
        watch.join();
    }

    #[test]
    fn event_json_has_no_paths() {
        let mut res = StatusResult {
            available: true,
            reason: None,
            base: "HEAD",
            head_oid: Some("deadbeef".to_string()),
            files: vec![
                WsFile {
                    path: "zebra-canary-5512.txt".to_string(),
                    status: WsStatus::Added,
                    kind: WsKind::Text,
                    size: Some(20),
                    added: Some(5),
                    removed: Some(0),
                    fp: "0123456789abcdef".to_string(),
                    mtime_ns: None,
                    untracked: true,
                    staged: false,
                },
                WsFile {
                    path: "img.png".to_string(),
                    status: WsStatus::Modified,
                    kind: WsKind::Binary,
                    size: Some(100),
                    added: Some(99),
                    removed: Some(99),
                    fp: "fedcba9876543210".to_string(),
                    mtime_ns: None,
                    untracked: false,
                    staged: false,
                },
            ],
            total: 2,
            truncated: false,
            hidden: 1,
            digest: [0u8; 32],
        };
        res.digest = compute_digest(&res);
        let hist = VecDeque::new();
        let json = serialize_workspace_event("aaaaaaaaaaaaaaaa", 1, 7, WsCause::Tool, &res, &hist);
        assert!(!json.contains("zebra-canary-5512"));
        assert!(!json.contains("img.png"));
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        // Solo cuenta added/removed de ficheros Text (5/0, no los 99 del Binary).
        assert_eq!(parsed["summary"]["files"], 2);
        assert_eq!(parsed["summary"]["added"], 5);
        assert_eq!(parsed["summary"]["removed"], 0);
        assert_eq!(parsed["summary"]["hidden"], 1);
        assert_eq!(parsed["summary"]["truncated"], false);
        let keys: BTreeSet<&str> = parsed
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let expected: BTreeSet<&str> = [
            "schema",
            "boot",
            "rev",
            "tick",
            "cause",
            "available",
            "reason",
            "summary",
            "history",
        ]
        .into_iter()
        .collect();
        assert_eq!(keys, expected);
    }

    fn make_effect(
        id: u64,
        tick: u64,
        tool: &str,
        head_sha: Option<&str>,
        tree_sha: Option<&str>,
    ) -> RecordedEffect {
        RecordedEffect {
            id: onyx_soul_agents::ConceptId(id),
            tick,
            agent: 1,
            tool: tool.to_string(),
            target: "a.txt".to_string(),
            reversibility: "reversible".to_string(),
            summary: String::new(),
            head_sha: head_sha.map(str::to_string),
            tree_sha: tree_sha.map(str::to_string),
            symbols: Vec::new(),
        }
    }

    #[test]
    fn tick_resolution_picks_first_later_effect_with_tree() {
        let sha_h1 = "1111111111111111111111111111111111111111";
        let sha_t1 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sha_t2 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let sha_t3 = "cccccccccccccccccccccccccccccccccccccccc";
        let effects = vec![
            // Earlier effect at tick 5 (<= requested tick 6): ignored
            make_effect(1, 5, "fs_write", Some(sha_h1), Some(sha_t1)),
            // Effect at tick 7 without tree_sha: skipped for tree selection
            make_effect(2, 7, "fs_edit", Some(sha_h1), None),
            // Two effects at tick 9: lower ConceptId (10 < 12) MUST win even if given out of order
            make_effect(12, 9, "fs_write", Some(sha_h1), Some(sha_t3)),
            make_effect(10, 9, "fs_write", Some(sha_h1), Some(sha_t2)),
        ];

        let res = resolve_tick_view(&effects, 6, 15);
        assert_eq!(
            res,
            TickResolution::Resolved(WsView::Tick {
                tick: 6,
                resolved_tick: 9,
                approx: false,
                base: sha_h1.to_string(),
                tree: sha_t2.to_string(),
            })
        );

        // No later checkpoint and requested < present -> no_checkpoint
        assert_eq!(
            resolve_tick_view(&effects, 9, 15),
            TickResolution::Unavailable("no_checkpoint")
        );
        // No later checkpoint and requested >= present -> Live
        assert_eq!(resolve_tick_view(&effects, 15, 15), TickResolution::Live);
        assert_eq!(resolve_tick_view(&effects, 20, 15), TickResolution::Live);
    }

    #[test]
    fn tick_resolution_marks_approx_when_non_fs_effect_in_between() {
        let sha_h = "2222222222222222222222222222222222222222";
        let sha_t = "dddddddddddddddddddddddddddddddddddddddd";
        let effects = vec![
            make_effect(1, 7, "shell_exec", Some(sha_h), None),
            make_effect(2, 9, "fs_write", Some(sha_h), Some(sha_t)),
        ];

        assert_eq!(
            resolve_tick_view(&effects, 6, 12),
            TickResolution::Resolved(WsView::Tick {
                tick: 6,
                resolved_tick: 9,
                approx: true,
                base: sha_h.to_string(),
                tree: sha_t.to_string(),
            })
        );

        // Asking at tick 7 excludes tick 7 (strictly > N), so no non-fs effect in (7, 9].
        assert_eq!(
            resolve_tick_view(&effects, 7, 12),
            TickResolution::Resolved(WsView::Tick {
                tick: 7,
                resolved_tick: 9,
                approx: false,
                base: sha_h.to_string(),
                tree: sha_t.to_string(),
            })
        );
    }

    #[test]
    fn tick_resolution_rejects_malformed_shas() {
        let good_sha = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
        let good_sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

        // Option-like tree_sha rejected
        let bad_tree = vec![make_effect(
            1,
            5,
            "fs_write",
            Some(good_sha),
            Some("--upload-pack=evil"),
        )];
        assert_eq!(
            resolve_tick_view(&bad_tree, 2, 10),
            TickResolution::Unavailable("git_error")
        );

        // Uppercase hex or wrong length rejected
        let upper_tree = vec![make_effect(
            1,
            5,
            "fs_write",
            Some(good_sha),
            Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        )];
        assert_eq!(
            resolve_tick_view(&upper_tree, 2, 10),
            TickResolution::Unavailable("git_error")
        );

        // Malformed head_sha rejected
        let bad_head = vec![make_effect(
            1,
            5,
            "fs_write",
            Some("HEAD~1"),
            Some(good_sha),
        )];
        assert_eq!(
            resolve_tick_view(&bad_head, 2, 10),
            TickResolution::Unavailable("git_error")
        );

        // Valid 64-hex SHA-256 + empty head_sha (empty-tree) accepted
        let sha256_ok = vec![make_effect(1, 5, "fs_write", Some(""), Some(good_sha256))];
        assert_eq!(
            resolve_tick_view(&sha256_ok, 2, 10),
            TickResolution::Resolved(WsView::Tick {
                tick: 2,
                resolved_tick: 5,
                approx: false,
                base: String::new(),
                tree: good_sha256.to_string(),
            })
        );
    }
}

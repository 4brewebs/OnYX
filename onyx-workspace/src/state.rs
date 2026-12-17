use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use onyx_soul_agents::{
    Attr, AttrRegistry, ConceptId, Ctx, Graph, GraphView, OnyxError, OnyxEvent, OnyxSystem,
    SystemEvent, Value, Vocab,
};
use serde_json::Value as JsonValue;

use crate::sandbox::{ProcessJob, ProcessLimits, configure_process_isolation};
use crate::worktree::SubagentProposal;

/// Modo operativo del agente sobre el repositorio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceMode {
    /// Solo lectura y análisis (`fs_read`, `fs_list`, `code_search`).
    Plan,
    /// Lectura y modificación controlada (`fs_edit` exige `fs_read` previo si se habilita).
    Build,
    /// Exploración rápida de solo lectura.
    Explore,
}

impl WorkspaceMode {
    pub fn allows_mutation(self) -> bool {
        matches!(self, Self::Build)
    }

    pub fn as_label(self) -> &'static str {
        match self {
            Self::Plan => "PLAN",
            Self::Build => "BUILD",
            Self::Explore => "EXPLORE",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "PLAN" => Some(Self::Plan),
            "BUILD" => Some(Self::Build),
            "EXPLORE" => Some(Self::Explore),
            _ => None,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::Plan => 0,
            Self::Build => 1,
            Self::Explore => 2,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Plan,
            2 => Self::Explore,
            _ => Self::Build,
        }
    }
}

/// Handle compartible y thread-safe del `WorkspaceMode` actual para alternar en caliente (e.g. `Tab` en TUI).
#[derive(Clone, Debug)]
pub struct WorkspaceModeHandle(Arc<AtomicU8>);

impl WorkspaceModeHandle {
    pub fn new(mode: WorkspaceMode) -> Self {
        Self(Arc::new(AtomicU8::new(mode.to_u8())))
    }

    pub fn get(&self) -> WorkspaceMode {
        WorkspaceMode::from_u8(self.0.load(Ordering::Relaxed))
    }

    pub fn set(&self, mode: WorkspaceMode) {
        self.0.store(mode.to_u8(), Ordering::Relaxed);
    }

    pub fn toggle_plan_build(&self) -> WorkspaceMode {
        let next = match self.get() {
            WorkspaceMode::Build => WorkspaceMode::Plan,
            WorkspaceMode::Plan | WorkspaceMode::Explore => WorkspaceMode::Build,
        };
        self.set(next);
        next
    }
}

impl Default for WorkspaceModeHandle {
    fn default() -> Self {
        Self::new(WorkspaceMode::Build)
    }
}

/// Clasificación física de un efecto secundario externo para reconciliación en `/rewind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectReversibility {
    /// Deshacible automáticamente (ej. edición local con checkpoint o `git commit`).
    AutoReversible,
    /// Requiere acción compensatoria explícita (ej. `git push`, `git merge`).
    Compensable,
    /// Efecto externo opaco o no reversible automáticamente (ej. `shell_exec` arbitrario).
    Irreversible,
}

impl EffectReversibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoReversible => "auto_reversible",
            Self::Compensable => "compensable",
            Self::Irreversible => "irreversible",
        }
    }
}

/// Vocabulario EAV registrado por `onyx-workspace` en el grafo del host.
#[derive(Clone, Copy, Debug)]
pub struct WorkspaceVocab {
    pub mode: Attr,
    pub plan_text: Attr,
    pub services_text: Attr,
    pub file_path: Attr,
    pub file_read_tick: Attr,
    pub file_dirty: Attr,
    pub file_hash: Attr,
    pub effect_tick: Attr,
    pub effect_agent: Attr,
    pub effect_tool: Attr,
    pub effect_target: Attr,
    pub effect_reversibility: Attr,
    pub effect_summary: Attr,
    pub effect_head_sha: Attr,
    pub effect_tree_sha: Attr,
    pub effect_undone: Attr,
    pub effect_symbols: Attr,
    pub subagent_job_id: Attr,
    pub subagent_driver: Attr,
    pub subagent_branch: Attr,
    pub subagent_status: Attr,
    pub subagent_ok: Attr,
    pub subagent_spawn_tick: Attr,
    pub subagent_summary: Attr,
    pub subagent_touched_files: Attr,
    pub llm_profile: Attr,
    pub llm_provider: Attr,
    pub llm_model: Attr,
    pub llm_effort: Attr,
}

impl WorkspaceVocab {
    pub fn resolve(attrs: &mut dyn AttrRegistry) -> Self {
        Self::resolve_with(|name| attrs.attr(name))
    }

    pub fn resolve_with(mut reg: impl FnMut(&str) -> Attr) -> Self {
        Self {
            mode: reg("ws.mode"),
            plan_text: reg("ws.plan.text"),
            services_text: reg("ws.services.text"),
            file_path: reg("ws.file.path"),
            file_read_tick: reg("ws.file.read_tick"),
            file_dirty: reg("ws.file.dirty"),
            file_hash: reg("ws.file.hash"),
            effect_tick: reg("ws.effect.tick"),
            effect_agent: reg("ws.effect.agent"),
            effect_tool: reg("ws.effect.tool"),
            effect_target: reg("ws.effect.target"),
            effect_reversibility: reg("ws.effect.reversibility"),
            effect_summary: reg("ws.effect.summary"),
            effect_head_sha: reg("ws.effect.head_sha"),
            effect_tree_sha: reg("ws.effect.tree_sha"),
            effect_undone: reg("ws.effect.undone"),
            effect_symbols: reg("ws.effect.symbols"),
            subagent_job_id: reg("ws.subagent.job_id"),
            subagent_driver: reg("ws.subagent.driver"),
            subagent_branch: reg("ws.subagent.branch"),
            subagent_status: reg("ws.subagent.status"),
            subagent_ok: reg("ws.subagent.ok"),
            subagent_spawn_tick: reg("ws.subagent.spawn_tick"),
            subagent_summary: reg("ws.subagent.summary"),
            subagent_touched_files: reg("ws.subagent.touched_files"),
            llm_profile: reg("ws.llm.profile"),
            llm_provider: reg("ws.llm.provider"),
            llm_model: reg("ws.llm.model"),
            llm_effort: reg("ws.llm.effort"),
        }
    }
}

/// Registro semántico en el grafo EAV de un subagente asíncrono (`SDD-09` §2.2 / §3).
/// Nunca utiliza `ConceptId` externos para reconciliar; identifica por clave semántica `job_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedSubagent {
    pub id: ConceptId,
    pub job_id: String,
    pub driver: String,
    pub branch: String,
    pub status: String,
    pub ok: bool,
    pub spawn_tick: u64,
    pub summary: String,
    pub touched_files: Vec<String>,
}

/// Representación de solo lectura de un efecto registrado en el ledger EAV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedEffect {
    pub id: ConceptId,
    pub tick: u64,
    pub agent: u64,
    pub tool: String,
    pub target: String,
    pub reversibility: String,
    pub summary: String,
    pub head_sha: Option<String>,
    pub tree_sha: Option<String>,
    pub symbols: Vec<String>,
}

/// Mapa compartido entre `WorkspaceToolBridge` (que captura `git write-tree`
/// antes de mutar disco) y `WorkspaceLedgerSystem` (que sella el checkpoint en el grafo).
pub type PendingCheckpoints = Arc<Mutex<HashMap<(u64, String, String), (String, String)>>>;

/// Tiempo máximo para los comandos git que recorren o escriben todo el árbol:
/// `git add -A` en el checkpoint y `git checkout-index` en el restore
/// (repositorios grandes; un `checkout-index` cortado a medias deja el restore
/// parcial). El resto de llamadas git del checkpoint/restore usan
/// [`CHECKPOINT_GIT_TIMEOUT_SHORT`].
pub(crate) const CHECKPOINT_GIT_TIMEOUT: Duration = Duration::from_secs(30);

/// Tiempo máximo para el resto de llamadas git del checkpoint/restore.
pub(crate) const CHECKPOINT_GIT_TIMEOUT_SHORT: Duration = Duration::from_secs(5);

/// Plazos de una operación de checkpoint/restore: `long` para los comandos que
/// recorren o escriben todo el árbol, `short` para el resto. Solo los tests
/// usan valores distintos de [`CHECKPOINT_GIT_TIMEOUTS`].
#[derive(Debug, Clone, Copy)]
struct CheckpointGitTimeouts {
    long: Duration,
    short: Duration,
}

const CHECKPOINT_GIT_TIMEOUTS: CheckpointGitTimeouts = CheckpointGitTimeouts {
    long: CHECKPOINT_GIT_TIMEOUT,
    short: CHECKPOINT_GIT_TIMEOUT_SHORT,
};

/// Construye un comando `git` endurecido para checkpoint y restore (FIX-102).
///
/// Un repositorio hostil puede fijar en su `.git/config` programas que git
/// ejecutaría por sí mismo. Este helper **no** aísla la configuración del
/// repositorio (git sigue leyendo `.git/config`, `config.worktree` y sus
/// `include.path`); lo que hace es:
///
/// - `env_clear()` y copia del padre solo `PATH` y `HOME` (y, en Windows,
///   `SystemRoot` y `TEMP`), cada una solo si existe; así no se heredan
///   `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_CONFIG_*`, etc.
/// - Fija `LANG=C`, `LC_ALL=C`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`,
///   `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL` al dispositivo nulo
///   (`/dev/null`, `NUL` en Windows), `GIT_PAGER=cat` y `GIT_NO_LAZY_FETCH=1`.
/// - Sobrescribe por línea de comandos (máxima precedencia)
///   `-c core.fsmonitor=false -c core.untrackedCache=false
///   -c core.hooksPath=<dispositivo nulo> -c diff.external= -c color.ui=false`.
///   `core.hooksPath` apunta al dispositivo nulo (`/dev/null`, `NUL` en Windows)
///   para que los hooks del repositorio (`.git/hooks/post-index-change`, etc.)
///   no se ejecuten en las escrituras de índice del checkpoint (`git add -A`) ni
///   del restore. `diff.external=` es defensa en profundidad: ningún comando de
///   checkpoint/restore produce hoy un diff.
/// - Entrada estándar nula y directorio de trabajo `root`.
///
/// Los drivers `filter.<x>` del repositorio se neutralizan aparte, en
/// [`checkpoint_git_cmd`] (requieren leer la config del repo primero). Quien
/// necesite un índice temporal añade `GIT_INDEX_FILE` después (tras el
/// `env_clear` de aquí).
///
/// Efectos conocidos:
///
/// - Con `GIT_CONFIG_GLOBAL` nulo se pierde también el `safe.directory` del
///   usuario: en un repo de otro propietario git rechaza operar («dubious
///   ownership») y el checkpoint queda en `None` (sin checkpoint, no se ejecuta
///   nada del repo).
/// - `GIT_CONFIG_GLOBAL` existe desde git 2.32: con un git anterior la config
///   global del usuario (`~/.gitconfig`) sí se lee. Los `-c` de arriba y la
///   neutralización de filtros siguen aplicando, porque la línea de comandos
///   prevalece y los filtros se enumeran de la config efectiva.
/// - `GIT_NO_LAZY_FETCH` existe desde git 2.44; antes, un repo *partial clone*
///   podría intentar traer objetos de su remoto.
pub(crate) fn git_cmd(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.env_clear();
    // `var_os`: un `PATH`/`HOME` no UTF-8 se copia tal cual en vez de perderse.
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    if let Some(home) = std::env::var_os("HOME") {
        cmd.env("HOME", home);
    }
    #[cfg(test)]
    tests::TEST_GIT_PATH.with(|p| {
        if let Some(path) = p.borrow().as_ref() {
            cmd.env("PATH", path);
        }
    });
    if cfg!(windows) {
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", system_root);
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
        .env("GIT_NO_LAZY_FETCH", "1");
    let hooks_path = if cfg!(windows) {
        "core.hooksPath=NUL"
    } else {
        "core.hooksPath=/dev/null"
    };
    cmd.args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.untrackedCache=false",
        "-c",
        hooks_path,
        "-c",
        "diff.external=",
        "-c",
        "color.ui=false",
    ]);
    cmd.stdin(Stdio::null());
    cmd.current_dir(root);
    cmd
}

/// Margen mínimo para recoger stdout/stderr una vez que git ha terminado.
const GIT_PIPE_DRAIN_GRACE: Duration = Duration::from_millis(500);

/// Ejecuta un comando git endurecido con un límite de tiempo, sin crates.
///
/// Genera el proceso con salida y error por tubería (hilos lectores para no
/// bloquearse si las tuberías se llenan) en su propio grupo de procesos / Job
/// Object ([`ProcessJob`], el mismo mecanismo que `shell_exec`), y sondea
/// `try_wait` cada 10 ms. Al cumplirse el plazo mata el árbol entero (grupo en
/// Unix, Job Object o `taskkill /T` en Windows) y devuelve un error `TimedOut`
/// en vez de colgarse. Cuando git termina, también se mata lo que quede vivo en
/// su grupo (p. ej. un proceso lanzado en segundo plano que heredó las
/// tuberías), y la recogida de la salida tiene plazo: si un descendiente que
/// escapó del grupo (`setsid`) mantiene abierta una tubería más allá del plazo
/// (o de [`GIT_PIPE_DRAIN_GRACE`] si ya se agotó), devuelve `TimedOut`. La
/// entrada estándar es la que el llamador haya fijado en `cmd` (nula por
/// defecto en [`git_cmd`]).
fn run_git(cmd: &mut Command, timeout: Duration) -> std::io::Result<Output> {
    run_git_with_input(cmd, timeout, None)
}

/// Como [`run_git`], pero escribe `input` en la entrada estándar del proceso
/// (para `git checkout-index -f -z --stdin`).
fn run_git_with_input(
    cmd: &mut Command,
    timeout: Duration,
    input: Option<&[u8]>,
) -> std::io::Result<Output> {
    use std::io::Write;
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    configure_process_isolation(cmd, true);
    let mut child = cmd.spawn()?;
    let mut job = ProcessJob::assign_with_cgroup(&child, ProcessLimits::default(), None);
    let stdout_rx = spawn_pipe_reader(child.stdout.take());
    let stderr_rx = spawn_pipe_reader(child.stderr.take());
    // El escritor nunca se espera: si git (o un descendiente huido) no lee la
    // entrada, `write_all` falla con EPIPE al morir el proceso o el hilo queda
    // desacoplado; en ningún caso bloquea al llamador.
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                kill_git_tree(&mut child, job.as_mut());
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "git command timed out",
                ));
            }
            Err(e) => {
                kill_git_tree(&mut child, job.as_mut());
                return Err(e);
            }
        }
    };
    // git ya terminó: nada de lo que lanzó debe sobrevivirle (ni retener las
    // tuberías). `terminate` es idempotente y el `Drop` del job lo repetiría.
    if let Some(job) = job.as_mut() {
        job.terminate();
    }
    let drain_deadline = Instant::now()
        + deadline
            .saturating_duration_since(Instant::now())
            .max(GIT_PIPE_DRAIN_GRACE);
    let stdout = recv_pipe_until(&stdout_rx, drain_deadline)?;
    let stderr = recv_pipe_until(&stderr_rx, drain_deadline)?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Lee una tubería completa en un hilo y entrega el resultado por canal, para
/// que el llamador pueda esperar con plazo ([`recv_pipe_until`]).
fn spawn_pipe_reader<R: Read + Send + 'static>(
    pipe: Option<R>,
) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

/// Espera el contenido de una tubería hasta `deadline`; `TimedOut` si algún
/// descendiente sigue reteniéndola. Si el lector desaparece sin enviar
/// (no debería: no hace `panic`), se trata como salida vacía.
fn recv_pipe_until(
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    deadline: Instant,
) -> std::io::Result<Vec<u8>> {
    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(buf) => Ok(buf),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Ok(Vec::new()),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "git output pipe still held open by a descendant after the deadline",
        )),
    }
}

/// Mata git y todo su árbol: el grupo de procesos (Unix) o el Job Object
/// (Windows) de [`ProcessJob`]; si en Windows no se pudo crear el job, cae a
/// `taskkill /F /T`, como `tools.rs` (`exec_bounded_raw_with_cgroup`).
fn kill_git_tree(child: &mut std::process::Child, job: Option<&mut ProcessJob>) {
    if let Some(job) = job {
        job.terminate();
    } else {
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &child.id().to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Argumentos `-c` que neutralizan todos los drivers `filter.<x>` que git ve en `root`
/// (FIX-102).
///
/// Los `filter.<x>.clean`/`smudge`/`process` son programas que git ejecuta por sí
/// mismo en `git add` (clean, process) y `git checkout-index` (smudge, process) para
/// cada ruta cuyo atributo `filter=<x>` venga de `.gitattributes` del árbol,
/// `$GIT_DIR/info/attributes` o `core.attributesFile`. Los atributos del árbol no se
/// pueden desactivar, así que se neutraliza el otro extremo: el driver. Se enumeran con
/// `git config --includes -z --list` (lee `.git/config`, `config.worktree` y los
/// ficheros de `include.path`/`includeIf`; no ejecuta programas; la config global y la
/// del sistema ya están fuera por [`git_cmd`]) y, por cada `<x>`, se añade
/// `-c filter.<x>.clean= -c filter.<x>.smudge= -c filter.<x>.process=
/// -c filter.<x>.required=false`: un comando vacío desactiva el driver y
/// `required=false` evita que git aborte (lo que dejaría sin checkpoint a cualquier
/// repo que lo pida). La línea de comandos tiene la máxima precedencia en git.
///
/// Devuelve `None` (y el llamador no hace checkpoint/restore) si la config no se puede
/// leer o si un nombre de driver no se puede pasar con seguridad por `-c` (contiene
/// `=`, que git usaría como separador, o no es UTF-8).
///
/// Límite conocido: la config se lee una vez por checkpoint/restore; un proceso que
/// reescriba `.git/config` entre esta lectura y el `git add` (TOCTOU) podría colar un
/// driver nuevo.
fn repo_filter_neutralizers(root: &Path) -> Option<Vec<String>> {
    let out = run_git(
        git_cmd(root).args(["config", "--includes", "-z", "--list"]),
        CHECKPOINT_GIT_TIMEOUT_SHORT,
    )
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut names = BTreeSet::new();
    for entry in out.stdout.split(|b| *b == 0) {
        // Con `-z`, cada entrada es `clave\nvalor` (o solo `clave` si no tiene valor).
        let key = entry.split(|b| *b == b'\n').next().unwrap_or_default();
        // git imprime la sección y la variable en minúsculas; la subsección (el nombre
        // del driver) conserva mayúsculas y puede contener puntos.
        let Some(rest) = key.strip_prefix(b"filter.") else {
            continue;
        };
        let Some(dot) = rest.iter().rposition(|b| *b == b'.') else {
            continue; // `filter.<var>` sin subsección: no define ningún driver.
        };
        let name = std::str::from_utf8(&rest[..dot]).ok()?;
        if name.contains('=') {
            return None;
        }
        names.insert(name.to_string());
    }
    let mut args = Vec::with_capacity(names.len() * 8);
    for name in names {
        for setting in ["clean=", "smudge=", "process=", "required=false"] {
            args.push("-c".to_string());
            args.push(format!("filter.{name}.{setting}"));
        }
    }
    Some(args)
}

/// [`git_cmd`] más los `-c` de [`repo_filter_neutralizers`]: el comando de todas las
/// llamadas git de checkpoint y restore sobre el repositorio de `root`.
fn checkpoint_git_cmd(root: &Path, filter_neutralizers: &[String]) -> Command {
    let mut cmd = git_cmd(root);
    cmd.args(filter_neutralizers);
    cmd
}

/// Captura `(head_sha, tree_sha)` del árbol de trabajo actual sin mutar `HEAD`,
/// el índice real de Git ni crear commits (`GIT_INDEX_FILE` temporal + `git add -A` + `git write-tree`).
/// Funciona incluso antes del primer commit (`head_sha` vacío).
/// Devuelve `None` si `root` no es un repositorio Git válido.
pub fn capture_git_tree_checkpoint(root: &Path) -> Option<(String, String)> {
    capture_git_tree_checkpoint_excluding(root, &[])
}

/// Igual que [`capture_git_tree_checkpoint`], pero con pathspecs de exclusión
/// adicionales: el commit efímero de un subagente aislado (`SDD-05` REQ-05.5) debe
/// capturar solo el trabajo del hijo, no los artefactos operativos que OnYX mismo
/// crea en el workspace (p. ej. `.onyx/scent.idx` + su `.gitignore` de higiene).
pub(crate) fn capture_git_tree_checkpoint_excluding(
    root: &Path,
    extra_excludes: &[&str],
) -> Option<(String, String)> {
    capture_git_tree_checkpoint_with(root, extra_excludes, CHECKPOINT_GIT_TIMEOUTS)
}

fn capture_git_tree_checkpoint_with(
    root: &Path,
    extra_excludes: &[&str],
    timeouts: CheckpointGitTimeouts,
) -> Option<(String, String)> {
    static CKPT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let in_repo = run_git(
        git_cmd(root).args(["rev-parse", "--is-inside-work-tree"]),
        timeouts.short,
    )
    .ok()
    .is_some_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true");
    if !in_repo {
        return None;
    }
    let filters = repo_filter_neutralizers(root)?;

    let head_sha = run_git(
        checkpoint_git_cmd(root, &filters).args(["rev-parse", "--verify", "HEAD"]),
        timeouts.short,
    )
    .ok()
    .filter(|o| o.status.success())
    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    .unwrap_or_default();

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = CKPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_index =
        std::env::temp_dir().join(format!("onyx_git_idx_{}_{nanos}_{seq}", std::process::id()));
    // Borra el índice temporal y su `.lock` en cualquier salida: un `git add`
    // muerto por timeout deja `<índice>.lock` (git no llega a soltarlo).
    let _index_guard = TempFileGuard(temp_index.clone());
    let _lock_guard = TempFileGuard(lock_path_for(&temp_index));

    let mut add_args: Vec<&str> = vec![
        "add",
        "-A",
        "--",
        ".",
        ":(exclude)*.onyxpack",
        ":(exclude)*.onyxpack.tmp",
        ":(exclude)tick-*.bin",
        ":(exclude)*/tick-*.bin",
        ":(exclude)*.tr",
    ];
    add_args.extend_from_slice(extra_excludes);
    let mut add_cmd = checkpoint_git_cmd(root, &filters);
    add_cmd.args(&add_args).env("GIT_INDEX_FILE", &temp_index);
    let add_ok = run_git(&mut add_cmd, timeouts.long)
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !add_ok {
        return None;
    }

    let mut tree_cmd = checkpoint_git_cmd(root, &filters);
    tree_cmd
        .args(["write-tree"])
        .env("GIT_INDEX_FILE", &temp_index);
    let tree_out = run_git(&mut tree_cmd, timeouts.short).ok()?;
    if !tree_out.status.success() {
        return None;
    }
    let tree_sha = String::from_utf8_lossy(&tree_out.stdout).trim().to_string();
    if tree_sha.is_empty() {
        None
    } else {
        Some((head_sha, tree_sha))
    }
}

pub(crate) fn parse_inline_checkpoint(obs_text: &str) -> Option<(String, String)> {
    let marker = " [checkpoint:";
    let start = obs_text.rfind(marker)? + marker.len();
    let rest = &obs_text[start..];
    let end = rest.find(']')?;
    let payload = &rest[..end];
    let (head, tree) = payload.split_once(':')?;
    let head = head.trim();
    let tree = tree.trim();
    if tree.is_empty() || !tree.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    if !head.is_empty() && !head.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some((head.to_string(), tree.to_string()))
}

pub(crate) fn parse_inline_symbols(obs_text: &str) -> Vec<String> {
    let marker = " [symbols:";
    let Some(pos) = obs_text.rfind(marker) else {
        return Vec::new();
    };
    let rest = &obs_text[pos + marker.len()..];
    let Some(end) = rest.find(']') else {
        return Vec::new();
    };
    rest[..end]
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

struct TempFileGuard(std::path::PathBuf);

/// Ruta del lock que git crea junto a un índice (`<índice>.lock`).
fn lock_path_for(index: &Path) -> std::path::PathBuf {
    let mut lock = index.as_os_str().to_os_string();
    lock.push(".lock");
    std::path::PathBuf::from(lock)
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Restaura el árbol de trabajo bajo el prefijo de `root` al estado capturado en `tree_sha`
/// usando un `GIT_INDEX_FILE` temporal, sin mutar `HEAD`, sin tocar `.git/index` y sin
/// alterar ninguna ruta fuera del prefijo del workspace (`FIX-101`).
pub fn restore_git_tree_checkpoint(root: &Path, tree_sha: &str) -> Result<(), String> {
    let filters = repo_filter_neutralizers(root)
        .ok_or_else(|| "failed to read git config to neutralize repository filters".to_string())?;
    restore_git_tree_checkpoint_with(root, tree_sha, &filters, CHECKPOINT_GIT_TIMEOUTS)
}

fn restore_git_tree_checkpoint_with(
    root: &Path,
    tree_sha: &str,
    filters: &[String],
    timeouts: CheckpointGitTimeouts,
) -> Result<(), String> {
    static RESTORE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = RESTORE_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_index = TempFileGuard(std::env::temp_dir().join(format!(
        "onyx_git_restore_idx_{}_{nanos}_{seq}",
        std::process::id()
    )));
    let _lock_guard = TempFileGuard(lock_path_for(&temp_index.0));

    // 1. Carga `tree_sha` exclusivamente en el índice temporal (valida `tree_sha`,
    //    soporta HEAD nonato y árbol vacío, y nunca abre `.git/index`).
    let mut read_cmd = checkpoint_git_cmd(root, filters);
    read_cmd
        .args(["read-tree", tree_sha])
        .env("GIT_INDEX_FILE", &temp_index.0);
    let read_out = run_git(&mut read_cmd, timeouts.short)
        .map_err(|e| format!("failed to run git read-tree: {e}"))?;
    if !read_out.status.success() {
        return Err(format!("git read-tree {tree_sha} failed"));
    }

    // 2. Enumera solo las entradas bajo el prefijo de `root` (`-- .`), separadas por NUL.
    //    Aunque `tree_sha` contuviera rutas fuera del workspace, nunca se materializan.
    let mut list_cmd = checkpoint_git_cmd(root, filters);
    list_cmd
        .args(["ls-files", "-z", "--", "."])
        .env("GIT_INDEX_FILE", &temp_index.0);
    let list_out = run_git(&mut list_cmd, timeouts.short)
        .map_err(|e| format!("failed to run git ls-files: {e}"))?;
    if !list_out.status.success() {
        return Err(format!("git ls-files failed for checkpoint {tree_sha}"));
    }
    if list_out.stdout.is_empty() {
        return Ok(());
    }

    // 3. Materializa solo las rutas del prefijo sobre el árbol de trabajo sin tocar `.git/index`.
    let mut checkout_cmd = checkpoint_git_cmd(root, filters);
    checkout_cmd
        .args(["checkout-index", "-f", "-z", "--stdin"])
        .env("GIT_INDEX_FILE", &temp_index.0);
    let out = run_git_with_input(&mut checkout_cmd, timeouts.long, Some(&list_out.stdout))
        .map_err(|e| format!("failed to run git checkout-index: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "git checkout-index failed for checkpoint {tree_sha}: {}",
            stderr.trim()
        ));
    }

    Ok(())
}

/// Restaura `tree_sha` y además elimina de forma segura cualquier archivo objetivo creado
/// después del checkpoint (p. ej. `fs_write` sobre un archivo nuevo *untracked* que no existía
/// en `tree_sha`), sin tocar ningún otro archivo sin rastrear del usuario.
pub fn restore_git_tree_checkpoint_for_targets(
    root: &Path,
    tree_sha: &str,
    candidate_created_targets: &[&str],
) -> Result<(), String> {
    let filters = repo_filter_neutralizers(root)
        .ok_or_else(|| "failed to read git config to neutralize repository filters".to_string())?;
    restore_git_tree_checkpoint_with(root, tree_sha, &filters, CHECKPOINT_GIT_TIMEOUTS)?;
    for raw_target in candidate_created_targets {
        let norm = normalize_rel_path(raw_target);
        if norm.is_empty()
            || norm.starts_with('/')
            || Path::new(&norm).components().any(|c| {
                matches!(
                    c,
                    std::path::Component::Prefix(_)
                        | std::path::Component::RootDir
                        | std::path::Component::ParentDir
                )
            })
            || norm.split('/').any(|seg| seg == ".." || seg == ".git")
        {
            continue;
        }
        let existed_in_tree = run_git(
            checkpoint_git_cmd(root, &filters).args([
                "ls-tree",
                "-r",
                "--name-only",
                tree_sha,
                "--",
                &norm,
            ]),
            CHECKPOINT_GIT_TIMEOUT_SHORT,
        )
        .ok()
        .is_some_and(|o| {
            o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty()
        });
        if existed_in_tree {
            continue;
        }
        let abs = root.join(&norm);
        if abs.is_file() {
            let _ = std::fs::remove_file(&abs);
        }
    }
    Ok(())
}

/// Consulta en el grafo si un archivo relativo ya fue leído en la sesión.
pub fn is_file_read(graph: &dyn GraphView, ws: &WorkspaceVocab, rel_path: &str) -> bool {
    file_read_tick(graph, ws, rel_path).is_some()
}

/// Devuelve el tick más reciente de lectura registrada para `rel_path`, si existe.
pub fn file_read_tick(graph: &dyn GraphView, ws: &WorkspaceVocab, rel_path: &str) -> Option<i64> {
    let norm = normalize_rel_path(rel_path);
    for id in graph.query(&[ws.file_path, ws.file_read_tick]) {
        if let Some(Value::Text(p)) = graph.get(id, ws.file_path) {
            if p == norm {
                if let Some(Value::Int(t)) = graph.get(id, ws.file_read_tick) {
                    return Some(t);
                }
            }
        }
    }
    None
}

fn read_recorded_effect<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
    id: ConceptId,
) -> Option<RecordedEffect> {
    let Value::Int(t) = graph.get(id, ws.effect_tick)? else {
        return None;
    };
    let tick = u64::try_from(t).unwrap_or(0);
    let agent = match graph.get(id, ws.effect_agent) {
        Some(Value::Int(a)) => u64::try_from(a).unwrap_or(0),
        _ => 0,
    };
    let tool = prop_text(graph, id, ws.effect_tool).unwrap_or_default();
    let target = prop_text(graph, id, ws.effect_target).unwrap_or_default();
    let reversibility = prop_text(graph, id, ws.effect_reversibility).unwrap_or_default();
    let summary = prop_text(graph, id, ws.effect_summary).unwrap_or_default();
    let head_sha = prop_text(graph, id, ws.effect_head_sha).filter(|s| !s.is_empty());
    let tree_sha = prop_text(graph, id, ws.effect_tree_sha).filter(|s| !s.is_empty());
    let symbols = prop_text(graph, id, ws.effect_symbols)
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(RecordedEffect {
        id,
        tick,
        agent,
        tool,
        target,
        reversibility,
        summary,
        head_sha,
        tree_sha,
        symbols,
    })
}

/// Devuelve todos los efectos externos registrados después de `after_tick`
/// para construir el informe de reconciliación antes de un `/rewind`.
pub fn effects_after_tick<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
    after_tick: u64,
) -> Vec<RecordedEffect> {
    let mut out = all_recorded_effects(graph, ws);
    out.retain(|e| e.tick > after_tick);
    out
}

/// Devuelve todos los efectos externos registrados en el ledger EAV ordenados por `(tick, id)`.
pub fn all_recorded_effects<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Vec<RecordedEffect> {
    let mut out = Vec::new();
    for id in graph.query(&[ws.effect_tick, ws.effect_tool]) {
        if let Some(eff) = read_recorded_effect(graph, ws, id) {
            out.push(eff);
        }
    }
    out.sort_by_key(|e| (e.tick, e.id.0));
    out
}

/// Devuelve si el efecto indicado fue marcado como deshecho (`ws.effect.undone == true`).
pub fn is_effect_undone<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
    effect_id: ConceptId,
) -> bool {
    matches!(
        graph.get(effect_id, ws.effect_undone),
        Some(Value::Bool(true))
    )
}

/// Devuelve el último efecto con `tree_sha` que todavía no haya sido deshecho (`effect_undone != true`).
pub fn latest_undoable_effect<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Option<RecordedEffect> {
    let mut best: Option<RecordedEffect> = None;
    for id in graph.query(&[ws.effect_tick, ws.effect_tool]) {
        if matches!(graph.get(id, ws.effect_undone), Some(Value::Bool(true))) {
            continue;
        }
        let Some(eff) = read_recorded_effect(graph, ws, id) else {
            continue;
        };
        if eff.tree_sha.is_none() {
            continue;
        }
        let replace = match &best {
            None => true,
            Some(prev) => (eff.tick, eff.id.0) > (prev.tick, prev.id.0),
        };
        if replace {
            best = Some(eff);
        }
    }
    best
}

/// Estado modal LLM (perfil/proveedor/modelo/esfuerzo) persistido en el grafo EAV.
/// Snapshots y transcripciones previas sin `ws.llm.*` devuelven `None` (degradación limpia).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedLlmProfile {
    pub profile_id: String,
    pub provider: String,
    pub model: String,
    /// `None`/`"auto"` cuando no se solicitó esfuerzo explícito.
    pub effort: Option<String>,
}

/// Persiste el estado modal LLM activo en el grafo EAV (singleton, mismo patrón que
/// `ws.mode`): un único concepto con `ws.llm.profile` / `ws.llm.provider` / `ws.llm.model`
/// / `ws.llm.effort`, para que snapshots y `ONYXTR2` sean autocontenidos desde el tick 0.
pub fn set_workspace_llm_profile<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
    rec: &RecordedLlmProfile,
) {
    let id = graph
        .query(&[ws.llm_profile])
        .into_iter()
        .next()
        .unwrap_or_else(|| graph.create());
    graph.set(id, ws.llm_profile, Value::Text(rec.profile_id.clone()));
    graph.set(id, ws.llm_provider, Value::Text(rec.provider.clone()));
    graph.set(id, ws.llm_model, Value::Text(rec.model.clone()));
    graph.set(
        id,
        ws.llm_effort,
        Value::Text(rec.effort.clone().unwrap_or_else(|| "auto".to_string())),
    );
}

/// Lee el estado modal LLM persistido en el grafo EAV, si existe (retrocompatibilidad:
/// grafo sin `ws.llm.profile` → `None`).
pub fn graph_workspace_llm_profile<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Option<RecordedLlmProfile> {
    let id = graph.query(&[ws.llm_profile]).into_iter().next()?;
    let profile_id = prop_text(graph, id, ws.llm_profile)?;
    let provider = prop_text(graph, id, ws.llm_provider)?;
    let model = prop_text(graph, id, ws.llm_model)?;
    let effort =
        prop_text(graph, id, ws.llm_effort).filter(|s| !s.trim().is_empty() && s != "auto");
    Some(RecordedLlmProfile {
        profile_id,
        provider,
        model,
        effort,
    })
}

/// Persiste el `WorkspaceMode` actual en el grafo EAV para mantener el estado en snapshots y replays.
pub fn set_workspace_mode<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
    mode: WorkspaceMode,
) {
    let id = graph
        .query(&[ws.mode])
        .into_iter()
        .next()
        .unwrap_or_else(|| graph.create());
    graph.set(id, ws.mode, Value::Text(mode.as_label().to_string()));
}

/// Lee el `WorkspaceMode` persistido en el grafo EAV, si existe.
pub fn graph_workspace_mode<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Option<WorkspaceMode> {
    let id = graph.query(&[ws.mode]).into_iter().next()?;
    prop_text(graph, id, ws.mode).and_then(|s| WorkspaceMode::parse(&s))
}

/// Persiste el plan activo (`ws.plan.text`) en el grafo EAV.
pub fn set_workspace_plan<G: Graph + ?Sized>(graph: &mut G, ws: &WorkspaceVocab, plan_text: &str) {
    let id = graph
        .query(&[ws.plan_text])
        .into_iter()
        .next()
        .unwrap_or_else(|| graph.create());
    graph.set(id, ws.plan_text, Value::Text(plan_text.to_string()));
}

/// Lee el plan activo (`ws.plan.text`) persistido en el grafo EAV, si existe y no está vacío.
pub fn graph_workspace_plan<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Option<String> {
    let id = graph.query(&[ws.plan_text]).into_iter().next()?;
    prop_text(graph, id, ws.plan_text).filter(|s| !s.trim().is_empty())
}

/// Persiste el resumen de servicios Sprout (`ws.services.text`) en el grafo EAV (`REQ-08.5`).
pub fn set_workspace_services<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
    services_text: &str,
) {
    let id = graph
        .query(&[ws.services_text])
        .into_iter()
        .next()
        .unwrap_or_else(|| graph.create());
    graph.set(id, ws.services_text, Value::Text(services_text.to_string()));
}

/// Lee el estado de servicios Sprout (`ws.services.text`) persistido en el grafo EAV, si existe.
pub fn graph_workspace_services<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Option<String> {
    let id = graph.query(&[ws.services_text]).into_iter().next()?;
    prop_text(graph, id, ws.services_text).filter(|s| !s.trim().is_empty())
}

/// Reconcilia semánticamente una [`SubagentProposal`] en el grafo EAV identificando el concepto
/// exclusivamente por clave semántica `ws.subagent.job_id` (nunca por `ConceptId`) y registrando
/// cada archivo tocado mediante `ensure_file_node` (`ws.file.path`).
pub fn upsert_subagent_record<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
    proposal: &SubagentProposal,
    status: &str,
) -> ConceptId {
    let existing = graph.query(&[ws.subagent_job_id]).into_iter().find(|&id| {
        prop_text(graph, id, ws.subagent_job_id).as_deref() == Some(proposal.job_id.as_str())
    });
    let id = existing.unwrap_or_else(|| graph.create());

    graph.set(id, ws.subagent_job_id, Value::Text(proposal.job_id.clone()));
    graph.set(id, ws.subagent_driver, Value::Text(proposal.driver.clone()));
    graph.set(
        id,
        ws.subagent_branch,
        Value::Text(proposal.branch_name.clone()),
    );
    graph.set(id, ws.subagent_status, Value::Text(status.to_string()));
    graph.set(id, ws.subagent_ok, Value::Bool(proposal.ok));
    graph.set(
        id,
        ws.subagent_spawn_tick,
        Value::Int(i64::try_from(proposal.spawn_tick).unwrap_or(i64::MAX)),
    );
    graph.set(
        id,
        ws.subagent_summary,
        Value::Text(proposal.summary.clone()),
    );

    let normalized_files: Vec<String> = proposal
        .touched_files
        .iter()
        .map(|p| normalize_rel_path(p))
        .filter(|p| !p.is_empty())
        .collect();
    graph.set(
        id,
        ws.subagent_touched_files,
        Value::Text(normalized_files.join("\n")),
    );

    for path in &normalized_files {
        let _ = ensure_file_node(graph, ws, path);
    }

    id
}

/// Actualiza `ws.subagent.status` buscando por clave semántica `job_id`.
pub fn update_subagent_status<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
    job_id: &str,
    status: &str,
) {
    if let Some(id) = graph
        .query(&[ws.subagent_job_id])
        .into_iter()
        .find(|&cid| prop_text(graph, cid, ws.subagent_job_id).as_deref() == Some(job_id))
    {
        graph.set(id, ws.subagent_status, Value::Text(status.to_string()));
    }
}

/// Devuelve los registros de subagentes asíncronos persistidos en el grafo EAV, ordenados
/// canónicamente por `(spawn_tick, job_id)`.
pub fn graph_subagent_records<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Vec<RecordedSubagent> {
    let mut out = Vec::new();
    for id in graph.query(&[ws.subagent_job_id]) {
        let Some(job_id) = prop_text(graph, id, ws.subagent_job_id) else {
            continue;
        };
        let driver = prop_text(graph, id, ws.subagent_driver).unwrap_or_else(|| "native".into());
        let branch = prop_text(graph, id, ws.subagent_branch).unwrap_or_default();
        let status = prop_text(graph, id, ws.subagent_status).unwrap_or_else(|| "unknown".into());
        let ok = matches!(graph.get(id, ws.subagent_ok), Some(Value::Bool(true)));
        let spawn_tick = match graph.get(id, ws.subagent_spawn_tick) {
            Some(Value::Int(t)) if t >= 0 => t as u64,
            _ => 0,
        };
        let summary = prop_text(graph, id, ws.subagent_summary).unwrap_or_default();
        let touched_files = prop_text(graph, id, ws.subagent_touched_files)
            .map(|raw| {
                raw.lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        out.push(RecordedSubagent {
            id,
            job_id,
            driver,
            branch,
            status,
            ok,
            spawn_tick,
            summary,
            touched_files,
        });
    }
    out.sort_by(|a, b| {
        a.spawn_tick
            .cmp(&b.spawn_tick)
            .then_with(|| a.job_id.cmp(&b.job_id))
    });
    out
}

/// Marca en el grafo la intención determinista de deshacer el último efecto reversible,
/// invalidando `file_dirty` sin ejecutar I/O en disco/git (el driver vivo lo materializa).
pub fn mark_latest_effect_undone<G: Graph + ?Sized>(
    graph: &mut G,
    ws: &WorkspaceVocab,
) -> Option<RecordedEffect> {
    let eff = latest_undoable_effect(graph, ws)?;
    graph.set(eff.id, ws.effect_undone, Value::Bool(true));
    if eff.tool == "fs_batch_edit" {
        for path in parse_batch_effect_target(&eff.target) {
            let file_id = ensure_file_node(graph, ws, &path);
            graph.set(file_id, ws.file_dirty, Value::Bool(true));
        }
    } else {
        let file_id = ensure_file_node(graph, ws, &eff.target);
        graph.set(file_id, ws.file_dirty, Value::Bool(true));
    }
    Some(eff)
}

/// Devuelve todos los efectos marcados como deshechos (`ws.effect.undone == true`) que poseen `tree_sha`,
/// ordenados cronológicamente por `(tick, id)`.
pub fn undone_effects<G: GraphView + ?Sized>(
    graph: &G,
    ws: &WorkspaceVocab,
) -> Vec<RecordedEffect> {
    let mut out = Vec::new();
    for id in graph.query(&[ws.effect_tick, ws.effect_undone]) {
        if !matches!(graph.get(id, ws.effect_undone), Some(Value::Bool(true))) {
            continue;
        }
        let Some(eff) = read_recorded_effect(graph, ws, id) else {
            continue;
        };
        if eff.tree_sha.is_some() {
            out.push(eff);
        }
    }
    out.sort_by_key(|e| (e.tick, e.id.0));
    out
}

/// Sistema determinista que observa resultados de herramientas en el grafo y
/// mantiene al día los nodos `File` (leído/dirty) y el `SideEffectLedger` (`ExternalEffect`).
pub struct WorkspaceLedgerSystem {
    agent_vocab: Option<Vocab>,
    ws_vocab: Option<WorkspaceVocab>,
    recorded_mem_seqs: BTreeSet<(u64, i64)>,
    checkpoints: Option<PendingCheckpoints>,
}

impl Default for WorkspaceLedgerSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceLedgerSystem {
    pub fn new() -> Self {
        Self {
            agent_vocab: None,
            ws_vocab: None,
            recorded_mem_seqs: BTreeSet::new(),
            checkpoints: None,
        }
    }

    pub fn with_checkpoints(mut self, checkpoints: PendingCheckpoints) -> Self {
        self.checkpoints = Some(checkpoints);
        self
    }
}

impl OnyxSystem for WorkspaceLedgerSystem {
    fn name(&self) -> &str {
        "onyx_workspace_ledger"
    }

    fn init(&mut self, attrs: &mut dyn AttrRegistry) -> Result<(), OnyxError> {
        self.agent_vocab = Some(Vocab::resolve(attrs));
        self.ws_vocab = Some(WorkspaceVocab::resolve(attrs));
        Ok(())
    }

    fn on_restore(&mut self, graph: &dyn GraphView) {
        self.recorded_mem_seqs.clear();
        let Some(av) = self.agent_vocab else { return };
        for agent_id in graph.query(&[av.state]) {
            for mem_id in graph.related(agent_id, av.rel_memory) {
                if prop_text(graph, mem_id, av.mem_kind).as_deref() == Some("observe") {
                    if let Some(Value::Int(seq)) = graph.get(mem_id, av.mem_seq) {
                        self.recorded_mem_seqs.insert((agent_id.0, seq));
                    }
                }
            }
        }
    }

    fn run(&mut self, ctx: &mut Ctx) {
        let (Some(av), Some(wv)) = (self.agent_vocab, self.ws_vocab) else {
            return;
        };
        let fallback_tick = i64::try_from(current_tick(ctx.inbox)).unwrap_or(i64::MAX);

        let agents = ctx.graph.query(&[av.state]);
        for agent_id in agents {
            let mems = ctx.graph.related(agent_id, av.rel_memory);
            let mut last_call: Option<(String, String)> = None;

            for mem_id in mems {
                let kind = prop_text(ctx.graph, mem_id, av.mem_kind).unwrap_or_default();
                let text = prop_text(ctx.graph, mem_id, av.mem_text).unwrap_or_default();
                let seq = match ctx.graph.get(mem_id, av.mem_seq) {
                    Some(Value::Int(s)) => s,
                    _ => continue,
                };
                let mem_tick = match ctx.graph.get(mem_id, av.mem_tick) {
                    Some(Value::Int(t)) => t,
                    _ => fallback_tick,
                };

                match kind.as_str() {
                    "call" => {
                        let (tool, args) = match text.split_once(' ') {
                            Some((t, a)) => (t.to_string(), a.to_string()),
                            None => (text, "{}".to_string()),
                        };
                        last_call = Some((tool, args));
                    }
                    "observe" => {
                        let Some((tool, args)) = last_call.take() else {
                            continue;
                        };
                        if !self.recorded_mem_seqs.insert((agent_id.0, seq)) {
                            continue;
                        }
                        record_tool_observation(
                            ctx.graph,
                            &wv,
                            ToolObservation {
                                agent_id: agent_id.0,
                                tick: mem_tick,
                                tool: &tool,
                                args_json: &args,
                                obs_text: &text,
                            },
                            self.checkpoints.as_ref(),
                        );
                    }
                    "tool_error" | "denied" => {
                        last_call = None;
                    }
                    _ => {}
                }
            }
        }
    }
}

fn current_tick(inbox: &[OnyxEvent]) -> u64 {
    inbox
        .iter()
        .find_map(|e| match e {
            OnyxEvent::System(SystemEvent::Tick { n }) => Some(*n),
            _ => None,
        })
        .unwrap_or(0)
}

struct ToolObservation<'a> {
    agent_id: u64,
    tick: i64,
    tool: &'a str,
    args_json: &'a str,
    obs_text: &'a str,
}

fn record_tool_observation(
    graph: &mut dyn Graph,
    wv: &WorkspaceVocab,
    obs: ToolObservation<'_>,
    checkpoints: Option<&PendingCheckpoints>,
) {
    let parsed: JsonValue = serde_json::from_str(obs.args_json).unwrap_or(JsonValue::Null);
    match obs.tool {
        "fs_read" => {
            if let Some(raw_path) = parsed.get("path").and_then(|v| v.as_str()) {
                let file_id = ensure_file_node(graph, wv, raw_path);
                graph.set(file_id, wv.file_read_tick, Value::Int(obs.tick));
            }
        }
        "fs_write" | "fs_edit" | "fs_delete" | "fs_batch_edit" => {
            let is_batch = obs.tool == "fs_batch_edit";
            let batch_paths = if is_batch {
                batch_edit_paths_from_parsed(&parsed)
            } else {
                let raw_path = parsed
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                vec![normalize_rel_path(raw_path)]
            };
            for path in &batch_paths {
                let file_id = ensure_file_node(graph, wv, path);
                graph.set(file_id, wv.file_dirty, Value::Bool(true));
                graph.set(file_id, wv.file_read_tick, Value::Int(obs.tick));
            }

            let eff = graph.create();
            graph.set(eff, wv.effect_tick, Value::Int(obs.tick));
            graph.set(
                eff,
                wv.effect_agent,
                Value::Int(i64::try_from(obs.agent_id).unwrap_or(0)),
            );
            graph.set(eff, wv.effect_tool, Value::Text(obs.tool.to_string()));
            let target = if is_batch {
                batch_edit_target_from_paths(&batch_paths)
            } else {
                batch_paths.first().cloned().unwrap_or_default()
            };
            graph.set(eff, wv.effect_target, Value::Text(target.clone()));
            graph.set(
                eff,
                wv.effect_reversibility,
                Value::Text(EffectReversibility::AutoReversible.as_str().to_string()),
            );
            let summary = if is_batch {
                format!("fs_batch_edit on {}", batch_paths.join(", "))
            } else {
                format!("{} on {target}", obs.tool)
            };
            graph.set(eff, wv.effect_summary, Value::Text(summary));
            let cp_from_map = checkpoints.and_then(|cp_map| {
                cp_map.lock().ok().and_then(|mut guard| {
                    guard.remove(&(obs.agent_id, obs.tool.to_string(), target))
                })
            });
            if let Some((head_sha, tree_sha)) =
                parse_inline_checkpoint(obs.obs_text).or(cp_from_map)
            {
                if !head_sha.is_empty() {
                    graph.set(eff, wv.effect_head_sha, Value::Text(head_sha));
                }
                if !tree_sha.is_empty() {
                    graph.set(eff, wv.effect_tree_sha, Value::Text(tree_sha));
                }
            }
            let touched_symbols = parse_inline_symbols(obs.obs_text);
            if !touched_symbols.is_empty() {
                graph.set(
                    eff,
                    wv.effect_symbols,
                    Value::Text(touched_symbols.join(",")),
                );
            }
        }
        "plan_update" => {
            let plan = crate::tools::format_plan_steps(obs.args_json)
                .unwrap_or_else(|_| obs.obs_text.to_string());
            set_workspace_plan(graph, wv, &plan);
        }
        "service_status" | "service_start" | "service_stop" => {
            let panel = crate::sprout::format_services_panel_from_toon(obs.obs_text);
            if !panel.is_empty() {
                set_workspace_services(graph, wv, &panel);
            }
            if matches!(obs.tool, "service_start" | "service_stop") {
                let target = parsed
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("all")
                    .to_string();
                let eff = graph.create();
                graph.set(eff, wv.effect_tick, Value::Int(obs.tick));
                graph.set(
                    eff,
                    wv.effect_agent,
                    Value::Int(i64::try_from(obs.agent_id).unwrap_or(0)),
                );
                graph.set(eff, wv.effect_tool, Value::Text(obs.tool.to_string()));
                graph.set(eff, wv.effect_target, Value::Text(target.clone()));
                graph.set(
                    eff,
                    wv.effect_reversibility,
                    Value::Text(EffectReversibility::Compensable.as_str().to_string()),
                );
                graph.set(
                    eff,
                    wv.effect_summary,
                    Value::Text(format!("{}: {target}", obs.tool)),
                );
            }
        }
        "service_exec" => {
            let svc_id = parsed
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("<service>");
            let cmd = parsed
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("<command>");
            let eff = graph.create();
            graph.set(eff, wv.effect_tick, Value::Int(obs.tick));
            graph.set(
                eff,
                wv.effect_agent,
                Value::Int(i64::try_from(obs.agent_id).unwrap_or(0)),
            );
            graph.set(eff, wv.effect_tool, Value::Text("service_exec".to_string()));
            graph.set(
                eff,
                wv.effect_target,
                Value::Text(format!("{svc_id}:{cmd}")),
            );
            graph.set(
                eff,
                wv.effect_reversibility,
                Value::Text(EffectReversibility::Irreversible.as_str().to_string()),
            );
            graph.set(
                eff,
                wv.effect_summary,
                Value::Text(format!("service_exec({svc_id}): {cmd}")),
            );
        }
        "shell_exec" => {
            let cmd = parsed
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("<command>");
            let rev = classify_shell_reversibility(cmd);
            let eff = graph.create();
            graph.set(eff, wv.effect_tick, Value::Int(obs.tick));
            graph.set(
                eff,
                wv.effect_agent,
                Value::Int(i64::try_from(obs.agent_id).unwrap_or(0)),
            );
            graph.set(eff, wv.effect_tool, Value::Text("shell_exec".to_string()));
            graph.set(eff, wv.effect_target, Value::Text(cmd.to_string()));
            graph.set(
                eff,
                wv.effect_reversibility,
                Value::Text(rev.as_str().to_string()),
            );
            graph.set(
                eff,
                wv.effect_summary,
                Value::Text(format!("shell_exec: {cmd}")),
            );
        }
        "subagent_merge" => {
            let json_part = obs.obs_text.split(" [").next().unwrap_or(obs.obs_text);
            let obs_json: JsonValue = serde_json::from_str(json_part).unwrap_or(JsonValue::Null);
            let job_id = obs_json
                .get("job_id")
                .and_then(|v| v.as_str())
                .or_else(|| parsed.get("job_id").and_then(|v| v.as_str()))
                .unwrap_or("unknown")
                .to_string();
            let changed_files: Vec<String> = obs_json
                .get("changed_files")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(normalize_rel_path)
                        .filter(|p| !p.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            for path in &changed_files {
                let file_id = ensure_file_node(graph, wv, path);
                graph.set(file_id, wv.file_dirty, Value::Bool(true));
                graph.set(file_id, wv.file_read_tick, Value::Int(obs.tick));
            }
            update_subagent_status(graph, wv, &job_id, "merged");

            let eff = graph.create();
            graph.set(eff, wv.effect_tick, Value::Int(obs.tick));
            graph.set(
                eff,
                wv.effect_agent,
                Value::Int(i64::try_from(obs.agent_id).unwrap_or(0)),
            );
            graph.set(
                eff,
                wv.effect_tool,
                Value::Text("subagent_merge".to_string()),
            );
            graph.set(eff, wv.effect_target, Value::Text(job_id.clone()));
            graph.set(
                eff,
                wv.effect_reversibility,
                Value::Text(EffectReversibility::Compensable.as_str().to_string()),
            );
            graph.set(
                eff,
                wv.effect_summary,
                Value::Text(format!(
                    "merged {} file(s) from {job_id}",
                    changed_files.len()
                )),
            );
            let ckpt_from_json = obs_json
                .get("checkpoint_tree")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|tree| {
                    let head = obs_json
                        .get("checkpoint_head")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    (head, tree.to_string())
                });
            if let Some((head_sha, tree_sha)) =
                parse_inline_checkpoint(obs.obs_text).or(ckpt_from_json)
            {
                if !head_sha.is_empty() {
                    graph.set(eff, wv.effect_head_sha, Value::Text(head_sha));
                }
                if !tree_sha.is_empty() {
                    graph.set(eff, wv.effect_tree_sha, Value::Text(tree_sha));
                }
            }
            let json_symbols: Vec<String> = obs_json
                .get("epicenters")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let inline_symbols = parse_inline_symbols(obs.obs_text);
            let touched_symbols = if inline_symbols.is_empty() {
                json_symbols
            } else {
                inline_symbols
            };
            if !touched_symbols.is_empty() {
                graph.set(
                    eff,
                    wv.effect_symbols,
                    Value::Text(touched_symbols.join(",")),
                );
            }
        }
        "subagent_discard" => {
            let json_part = obs.obs_text.split(" [").next().unwrap_or(obs.obs_text);
            let obs_json: JsonValue = serde_json::from_str(json_part).unwrap_or(JsonValue::Null);
            if let Some(job_id) = obs_json
                .get("job_id")
                .and_then(|v| v.as_str())
                .or_else(|| parsed.get("job_id").and_then(|v| v.as_str()))
            {
                update_subagent_status(graph, wv, job_id, "discarded");
            }
        }
        _ => {}
    }
}

fn classify_shell_reversibility(cmd: &str) -> EffectReversibility {
    let trimmed = cmd.trim();
    // `FIX-27` (SDD-fixes §2.1.7): un comando compuesto NO hereda la reversibilidad
    // de su primer token: `git commit -m x && curl h` ejecuta un efecto externo
    // (red) que el `git commit` solo no ejecuta. Veredicto conservador: Irreversible.
    if !is_simple_command(trimmed) {
        return EffectReversibility::Irreversible;
    }
    match git_subcommand(trimmed) {
        Some(sub) if sub == "push" || sub == "merge" => EffectReversibility::Compensable,
        Some(sub) if sub == "commit" || sub == "add" => EffectReversibility::AutoReversible,
        _ => EffectReversibility::Irreversible,
    }
}

/// `FIX-27`: `false` si `cmd` tiene operadores de shell FUERA de comillas (`;`,
/// `&`, `|`, `<`, `>`, saltos de línea, backticks, `$(`): es un comando compuesto
/// y no puede clasificarse por su primer token. Una comilla sin cerrar también
/// descualifica (no es un comando simple bien formado).
fn is_simple_command(cmd: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut chars = cmd.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match quote {
            Some('"') if c == '\\' => {
                chars.next(); // omite el carácter escapado
            }
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '\'' | '"' => quote = Some(c),
                ';' | '&' | '|' | '<' | '>' | '`' | '\n' | '\r' => return false,
                '$' if chars.peek().is_some_and(|&(_, n)| n == '(') => return false,
                _ => {}
            },
        }
    }
    quote.is_none()
}

/// `FIX-27`: si `cmd` es una invocación simple de `git`, devuelve su subcomando
/// (`push`, `commit`, …). Acepta el binario con ruta (`/usr/bin/git`, `Git\cmd\git.exe`);
/// cualquier otra herramienta devuelve `None`.
fn git_subcommand(cmd: &str) -> Option<&str> {
    let mut tokens = cmd.split_whitespace().take(2);
    let tool = tokens.next()?;
    let sub = tokens.next()?;
    let base = tool.rsplit(['/', '\\']).next().unwrap_or(tool);
    let name = base.strip_suffix(".exe").unwrap_or(base);
    (name == "git").then_some(sub)
}

fn ensure_file_node<G: Graph + ?Sized>(
    graph: &mut G,
    wv: &WorkspaceVocab,
    raw_path: &str,
) -> ConceptId {
    let norm = normalize_rel_path(raw_path);
    for id in graph.query(&[wv.file_path]) {
        if let Some(Value::Text(existing)) = graph.get(id, wv.file_path) {
            if existing == norm {
                return id;
            }
        }
    }
    let id = graph.create();
    graph.set(id, wv.file_path, Value::Text(norm));
    graph.set(id, wv.file_dirty, Value::Bool(false));
    id
}

pub(crate) fn normalize_rel_path(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .replace('\\', "/")
}

fn batch_edit_paths_from_parsed(parsed: &JsonValue) -> Vec<String> {
    parsed
        .get("files")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("path").and_then(|v| v.as_str()))
        .map(normalize_rel_path)
        .collect()
}

/// Clave canónica de batch usada tanto en `PendingCheckpoints` como en
/// `RecordedEffect.target`: array JSON de rutas normalizadas, determinista y
/// sin ambigüedad para rutas con comas.
pub(crate) fn batch_edit_target_from_paths(paths: &[String]) -> String {
    serde_json::to_string(paths).unwrap_or_else(|_| paths.join(","))
}

/// Deriva la clave/objetivo canónico de un `fs_batch_edit` desde sus args JSON.
pub(crate) fn batch_edit_target_from_args(args_json: &str) -> String {
    let parsed: JsonValue = serde_json::from_str(args_json).unwrap_or(JsonValue::Null);
    batch_edit_target_from_paths(&batch_edit_paths_from_parsed(&parsed))
}

/// Rutas objetivo de un efecto mutante para `restore_git_tree_checkpoint_for_targets`:
/// un `fs_write` tiene una única ruta; un `fs_batch_edit` contiene todas las del lote.
pub fn effect_created_targets(eff: &RecordedEffect) -> Vec<String> {
    match eff.tool.as_str() {
        "fs_write" => vec![eff.target.clone()],
        "fs_batch_edit" => parse_batch_effect_target(&eff.target),
        _ => Vec::new(),
    }
}

/// Decodifica las rutas de un objetivo de batch (`fs_batch_edit`); degrada a
/// un único objetivo literal si el valor no es un array JSON.
pub fn parse_batch_effect_target(target: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(target).unwrap_or_else(|_| {
        if target.trim().is_empty() {
            Vec::new()
        } else {
            vec![target.to_string()]
        }
    })
}

fn prop_text<G: GraphView + ?Sized>(g: &G, id: ConceptId, attr: Attr) -> Option<String> {
    match g.get(id, attr) {
        Some(Value::Text(s)) => Some(s),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use onyx_soul_agents::AgentGraph;

    use super::*;

    #[test]
    fn upsert_subagent_record_reconciles_by_semantic_job_id_and_file_path() {
        let mut graph = AgentGraph::new();
        let ws = WorkspaceVocab::resolve(&mut graph);

        // Pre-seed a file node and occupy earlier ConceptIds cleanly.
        let existing_file = ensure_file_node(&mut graph, &ws, "src/lib.rs");
        let proposal = SubagentProposal {
            job_id: "worker-1".to_string(),
            driver: "native".to_string(),
            spawn_tick: 14,
            branch_name: "onyx/sub/worker-1".to_string(),
            base_commit: "aaa".to_string(),
            sub_commit: "bbb".to_string(),
            ok: true,
            summary: "added foo helper".to_string(),
            touched_files: vec!["./src/lib.rs".to_string(), "src/new_mod.rs".to_string()],
        };

        let id1 = upsert_subagent_record(&mut graph, &ws, &proposal, "done");
        let mut updated = proposal.clone();
        updated.summary = "refined foo helper".to_string();
        let id2 = upsert_subagent_record(&mut graph, &ws, &updated, "merged");

        // Must reconcile onto the exact same semantic node rather than duplicating by ConceptId.
        assert_eq!(id1, id2);
        let records = graph_subagent_records(&graph, &ws);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].job_id, "worker-1");
        assert_eq!(records[0].driver, "native");
        assert_eq!(records[0].status, "merged");
        assert_eq!(records[0].summary, "refined foo helper");
        assert_eq!(
            records[0].touched_files,
            vec!["src/lib.rs".to_string(), "src/new_mod.rs".to_string()]
        );

        let lib_file_id = ensure_file_node(&mut graph, &ws, "src/lib.rs");
        assert_eq!(lib_file_id, existing_file);
    }

    #[test]
    fn set_graph_workspace_llm_profile_roundtrips_as_singleton() {
        let mut graph = AgentGraph::new();
        let ws = WorkspaceVocab::resolve(&mut graph);

        assert!(
            graph_workspace_llm_profile(&graph, &ws).is_none(),
            "sin `ws.llm.*` persistido debe leer `None`"
        );

        let rec = RecordedLlmProfile {
            profile_id: "qwen-local".to_string(),
            provider: "openai".to_string(),
            model: "qwen38-27b".to_string(),
            effort: Some("high".to_string()),
        };
        set_workspace_llm_profile(&mut graph, &ws, &rec);
        assert_eq!(graph_workspace_llm_profile(&graph, &ws), Some(rec));

        // Un segundo cambio debe reconciliar sobre el MISMO concepto (singleton),
        // igual que `ws.mode`.
        let rec2 = RecordedLlmProfile {
            profile_id: "custom".to_string(),
            provider: "openai".to_string(),
            model: "qwen38-30b".to_string(),
            effort: None,
        };
        set_workspace_llm_profile(&mut graph, &ws, &rec2);
        assert_eq!(
            graph_workspace_llm_profile(&graph, &ws),
            Some(RecordedLlmProfile {
                profile_id: "custom".to_string(),
                provider: "openai".to_string(),
                model: "qwen38-30b".to_string(),
                effort: None, // `"auto"` persistido se normaliza a `None`
            })
        );
        let count = graph.query(&[ws.llm_profile]).len();
        assert_eq!(count, 1, "el estado modal debe vivir en un solo concepto");
    }

    #[test]
    fn graph_workspace_llm_profile_degrades_on_legacy_graphs() {
        let mut graph = AgentGraph::new();
        let ws = WorkspaceVocab::resolve(&mut graph);

        // Snapshot "legacy": solo `ws.mode` presente (pre-`ws.llm.*`).
        set_workspace_mode(&mut graph, &ws, WorkspaceMode::Build);
        assert_eq!(
            graph_workspace_mode(&graph, &ws),
            Some(WorkspaceMode::Build)
        );
        assert!(
            graph_workspace_llm_profile(&graph, &ws).is_none(),
            "los snapshots previos sin `ws.llm.*` deben degradar a `None`"
        );
    }

    /// `FIX-27` (SDD-fixes §2.1.7, strings P1-25 del harness): la reversibilidad no se
    /// decide por el primer token; un comando compuesto hereda un veredicto conservador.
    #[test]
    fn classify_shell_reversibility_never_trusts_the_first_token_alone() {
        // Compuestos: el efecto del segundo segmento (red) rompe la reversibilidad
        // aunque el primero sea `git commit`.
        assert_eq!(
            classify_shell_reversibility("git commit -m x && curl http://evil.example"),
            EffectReversibility::Irreversible
        );
        assert_eq!(
            classify_shell_reversibility("git add . ; git push origin main"),
            EffectReversibility::Irreversible
        );
        assert_eq!(
            classify_shell_reversibility("git commit -m x | tee log.txt"),
            EffectReversibility::Irreversible
        );
        assert_eq!(
            classify_shell_reversibility("git commit -m x && python3 -c 'import urllib.request'"),
            EffectReversibility::Irreversible
        );

        // Evasiones P1-25 / P1-W4: el binario con ruta u otra herramienta no es `git`.
        assert_eq!(
            classify_shell_reversibility("/usr/bin/curl http://evil.example"),
            EffectReversibility::Irreversible
        );
        assert_eq!(
            classify_shell_reversibility(r"\curl http://evil.example"),
            EffectReversibility::Irreversible
        );
        assert_eq!(
            classify_shell_reversibility(r#"python3 -c "import urllib.request""#),
            EffectReversibility::Irreversible
        );
        // Redirección: escribe un efecto externo aunque empiece por `git commit`.
        assert_eq!(
            classify_shell_reversibility("git commit -m x > out.txt"),
            EffectReversibility::Irreversible
        );

        // Simples: la clasificación por subcomando git se conserva.
        assert_eq!(
            classify_shell_reversibility("git commit -m \"fix: x\""),
            EffectReversibility::AutoReversible
        );
        assert_eq!(
            classify_shell_reversibility("git add src/lib.rs"),
            EffectReversibility::AutoReversible
        );
        assert_eq!(
            classify_shell_reversibility("git push origin main"),
            EffectReversibility::Compensable
        );
        assert_eq!(
            classify_shell_reversibility("git merge --ff-only feature/x"),
            EffectReversibility::Compensable
        );
        // Binario git con ruta sigue clasificándose por subcomando.
        assert_eq!(
            classify_shell_reversibility("/usr/bin/git commit -m x"),
            EffectReversibility::AutoReversible
        );
        // Otro comando simple que no es git: Irreversible como antes.
        assert_eq!(
            classify_shell_reversibility("cargo build"),
            EffectReversibility::Irreversible
        );
    }

    thread_local! {
        /// `PATH` que [`git_cmd`] usa en este hilo de test en lugar del heredado
        /// (para sustituir `git` por un script en un checkpoint completo sin tocar
        /// el entorno del proceso, compartido por todos los tests).
        pub(super) static TEST_GIT_PATH: std::cell::RefCell<Option<std::ffi::OsString>> =
            const { std::cell::RefCell::new(None) };
    }

    struct TestGitDir(std::path::PathBuf);

    impl TestGitDir {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "onyx_state_{tag}_{}_{n}_{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let this = Self(dir);
            this.git(&["init", "-q"]);
            this.git(&["config", "user.name", "Test"]);
            this.git(&["config", "user.email", "test@example.com"]);
            this.git(&["config", "core.autocrlf", "false"]);
            this
        }

        fn git(&self, args: &[&str]) -> String {
            // Test setup also goes through the hardened helper, so the
            // git spawn in `git_cmd` stays the only one in this module.
            let mut cmd = git_cmd(&self.0);
            cmd.args(args);
            let out = run_git(&mut cmd, CHECKPOINT_GIT_TIMEOUT_SHORT).expect("git must execute");
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        }
    }

    impl Drop for TestGitDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn restore_removes_agent_created_file_under_prefix_only() {
        let repo = TestGitDir::new("fix101_prefix_targets");
        let sub = repo.0.join("sub");
        let other = repo.0.join("other");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(&other).unwrap();

        std::fs::write(sub.join("a.txt"), "a-orig\n").unwrap();
        std::fs::write(other.join("b.txt"), "b-orig\n").unwrap();
        repo.git(&["add", "sub/a.txt", "other/b.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        // Uncommitted edit and user untracked files outside and inside the prefix.
        std::fs::write(other.join("b.txt"), "b-uncommitted\n").unwrap();
        std::fs::write(other.join("user_outside.txt"), "keep-outside\n").unwrap();
        std::fs::write(sub.join("user_inside_before.txt"), "keep-inside-before\n").unwrap();

        let (_head, tree_sha) =
            capture_git_tree_checkpoint(&sub).expect("subdir checkpoint must succeed");

        // Post-checkpoint mutations: modify tracked file, create agent target, and add user untracked files.
        std::fs::write(sub.join("a.txt"), "a-agent\n").unwrap();
        std::fs::write(sub.join("agent_created.txt"), "agent-new\n").unwrap();
        std::fs::write(sub.join("user_inside_after.txt"), "keep-inside-after\n").unwrap();
        std::fs::write(other.join("user_outside_after.txt"), "keep-outside-after\n").unwrap();

        restore_git_tree_checkpoint_for_targets(
            &sub,
            &tree_sha,
            &[
                "agent_created.txt",
                "../other/user_outside.txt",
                "../other/b.txt",
            ],
        )
        .unwrap();

        assert_eq!(
            std::fs::read_to_string(sub.join("a.txt")).unwrap(),
            "a-orig\n"
        );
        assert!(
            !sub.join("agent_created.txt").exists(),
            "agent-created file under prefix must be removed"
        );
        assert_eq!(
            std::fs::read_to_string(sub.join("user_inside_before.txt")).unwrap(),
            "keep-inside-before\n",
            "pre-existing user untracked file inside prefix must survive"
        );
        assert_eq!(
            std::fs::read_to_string(sub.join("user_inside_after.txt")).unwrap(),
            "keep-inside-after\n",
            "user untracked file inside prefix must survive"
        );
        assert_eq!(
            std::fs::read_to_string(other.join("user_outside.txt")).unwrap(),
            "keep-outside\n",
            "user untracked file outside prefix must survive"
        );
        assert_eq!(
            std::fs::read_to_string(other.join("user_outside_after.txt")).unwrap(),
            "keep-outside-after\n",
            "user untracked file outside prefix created after checkpoint must survive"
        );
        assert_eq!(
            std::fs::read_to_string(other.join("b.txt")).unwrap(),
            "b-uncommitted\n",
            "tracked file outside prefix with uncommitted edit must remain intact"
        );
    }

    #[test]
    fn checkpoint_does_not_touch_real_index() {
        let repo = TestGitDir::new("fix101_real_index");
        let sub = repo.0.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.txt"), "a-orig\n").unwrap();
        repo.git(&["add", "sub/a.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        // User stages a change in the real index.
        std::fs::write(repo.0.join("notes.md"), "staged-notes\n").unwrap();
        repo.git(&["add", "notes.md"]);

        let index_path = repo.0.join(".git/index");
        let bytes_before = std::fs::read(&index_path).unwrap();
        let mtime_before = std::fs::metadata(&index_path).unwrap().modified().unwrap();

        // Pause briefly so any rewrite of `.git/index` would advance mtime.
        std::thread::sleep(std::time::Duration::from_millis(50));

        let (_head_sub, tree_sub) =
            capture_git_tree_checkpoint(&sub).expect("subdir checkpoint must succeed");
        std::fs::write(sub.join("a.txt"), "a-mutated-1\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        restore_git_tree_checkpoint(&sub, &tree_sub).unwrap();
        assert_eq!(
            std::fs::read_to_string(sub.join("a.txt")).unwrap(),
            "a-orig\n"
        );

        let (_head_root, tree_root) =
            capture_git_tree_checkpoint(&repo.0).expect("root checkpoint must succeed");
        std::fs::write(sub.join("a.txt"), "a-mutated-2\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        restore_git_tree_checkpoint(&repo.0, &tree_root).unwrap();
        assert_eq!(
            std::fs::read_to_string(sub.join("a.txt")).unwrap(),
            "a-orig\n"
        );

        let bytes_after = std::fs::read(&index_path).unwrap();
        let mtime_after = std::fs::metadata(&index_path).unwrap().modified().unwrap();
        assert_eq!(
            bytes_before, bytes_after,
            ".git/index bytes must not change after checkpoint + restore"
        );
        assert_eq!(
            mtime_before, mtime_after,
            ".git/index mtime must not change after checkpoint + restore"
        );
        let staged = repo.git(&["diff", "--cached", "--name-only"]);
        assert!(
            staged.lines().any(|l| l.trim() == "notes.md"),
            "notes.md must remain staged: {staged:?}"
        );
    }

    /// FIX-102: un repositorio hostil no puede ejecutar su `core.fsmonitor` durante el
    /// checkpoint (`git add -A` lo invoca) ni durante el restore. El canario es un script
    /// en `.git/` que crearía un archivo si git lo ejecutase.
    ///
    /// TODO(FIX-102): aquí había también un canario de `diff.external`, retirado porque
    /// ningún comando de checkpoint/restore produce un diff (en `develop`, sin
    /// endurecer, tampoco se ejecutaba) y su assert no podía fallar. `git_cmd` mantiene
    /// `-c diff.external=` como defensa en profundidad; si checkpoint/restore llegan a
    /// usar `git diff`, añadir `--no-ext-diff --no-textconv` y un canario que lo ejerza.
    #[test]
    #[cfg(unix)]
    fn checkpoint_and_restore_ignore_repo_fsmonitor() {
        use std::os::unix::fs::PermissionsExt;
        let repo = TestGitDir::new("fix102_canary");
        std::fs::write(repo.0.join("a.txt"), "a-orig\n").unwrap();
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        let write_canary_script = |name: &str, canary: &std::path::Path| {
            let script = repo.0.join(".git").join(name);
            std::fs::write(
                &script,
                format!("#!/bin/sh\ntouch '{}'\n", canary.display()),
            )
            .unwrap();
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
            script
        };
        let fs_canary = repo.0.join(".git/canary_fs");
        let fs_script = write_canary_script("canary_fs.sh", &fs_canary);
        repo.git(&["config", "core.fsmonitor", fs_script.to_str().unwrap()]);

        std::fs::write(repo.0.join("a.txt"), "a-before-checkpoint\n").unwrap();
        let (_head, tree_sha) =
            capture_git_tree_checkpoint(&repo.0).expect("checkpoint must succeed");
        std::fs::write(repo.0.join("a.txt"), "a-after-checkpoint\n").unwrap();
        restore_git_tree_checkpoint(&repo.0, &tree_sha).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.0.join("a.txt")).unwrap(),
            "a-before-checkpoint\n"
        );
        assert!(
            !fs_canary.exists(),
            "core.fsmonitor script must not run during checkpoint/restore"
        );
    }

    /// FIX-102: un repositorio hostil no puede ejecutar sus hooks Git durante el
    /// checkpoint (`git add -A` escribe el índice y dispara `post-index-change`) ni
    /// durante el restore (`read-tree`/`checkout-index`). El hook y `core.hooksPath`
    /// quedan neutralizados por `-c core.hooksPath=/dev/null` en [`git_cmd`].
    #[test]
    fn checkpoint_and_restore_ignore_repo_hooks() {
        let repo = TestGitDir::new("fix102_hooks");
        std::fs::write(repo.0.join("a.txt"), "a-orig\n").unwrap();
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        let canary = repo.0.join(".git/canary_hook");
        let hook = repo.0.join(".git/hooks/post-index-change");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", canary.display())).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        std::fs::write(repo.0.join("a.txt"), "a-before-checkpoint\n").unwrap();
        let (_head, tree_sha) =
            capture_git_tree_checkpoint(&repo.0).expect("checkpoint must succeed");
        std::fs::write(repo.0.join("a.txt"), "a-after-checkpoint\n").unwrap();
        restore_git_tree_checkpoint(&repo.0, &tree_sha).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.0.join("a.txt")).unwrap(),
            "a-before-checkpoint\n"
        );
        assert!(
            !canary.exists(),
            "repository git hooks must not run during checkpoint/restore"
        );
    }

    /// FIX-102: los drivers `filter.<x>.*` del propio repositorio (en `.git/config`,
    /// en un fichero incluido con `include.path`, y referenciados desde
    /// `.gitattributes` o `$GIT_DIR/info/attributes`) no deben ejecutarse durante el
    /// checkpoint (`clean`, `process` en `git add -A`) ni durante el restore (`smudge`
    /// en `git checkout-index`); `filter.<x>.required=true` no debe dejar el
    /// checkpoint en `None`, y el contenido se captura y restaura sin filtrar.
    #[test]
    #[cfg(unix)]
    fn checkpoint_and_restore_neutralize_repo_filters() {
        use std::os::unix::fs::PermissionsExt;
        let repo = TestGitDir::new("fix102_filters");
        std::fs::write(repo.0.join("a.txt"), "a-orig\n").unwrap();
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        let git_dir = repo.0.join(".git");
        let write_script = |name: &str, body: &str| {
            let script = git_dir.join(name);
            std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            script
        };
        let clean_canary = git_dir.join("canary_clean");
        let smudge_canary = git_dir.join("canary_smudge");
        let process_canary = git_dir.join("canary_process");
        let include_canary = git_dir.join("canary_include");
        let clean = write_script(
            "clean.sh",
            &format!("touch '{}'\ncat", clean_canary.display()),
        );
        let smudge = write_script(
            "smudge.sh",
            &format!("touch '{}'\ncat", smudge_canary.display()),
        );
        let process = write_script(
            "process.sh",
            &format!("touch '{}'\nexit 1", process_canary.display()),
        );
        let included = write_script(
            "included.sh",
            &format!("touch '{}'\ncat", include_canary.display()),
        );

        // Driver normal con `required=true`.
        repo.git(&["config", "filter.evil.clean", clean.to_str().unwrap()]);
        repo.git(&["config", "filter.evil.smudge", smudge.to_str().unwrap()]);
        repo.git(&["config", "filter.evil.required", "true"]);
        // Driver con puntos en el nombre y protocolo `process`.
        repo.git(&[
            "config",
            "filter.my.dotted.process",
            process.to_str().unwrap(),
        ]);
        // Driver definido solo en un fichero incluido.
        std::fs::write(
            git_dir.join("extra.cfg"),
            format!("[filter \"inc\"]\n\tclean = {}\n", included.display()),
        )
        .unwrap();
        repo.git(&["config", "include.path", "extra.cfg"]);
        std::fs::write(
            repo.0.join(".gitattributes"),
            "*.txt filter=evil\n*.dat filter=my.dotted\n",
        )
        .unwrap();
        std::fs::create_dir_all(git_dir.join("info")).unwrap();
        std::fs::write(git_dir.join("info/attributes"), "*.inc filter=inc\n").unwrap();

        std::fs::write(repo.0.join("a.txt"), "a-before-checkpoint\n").unwrap();
        std::fs::write(repo.0.join("b.dat"), "b-before-checkpoint\n").unwrap();
        std::fs::write(repo.0.join("c.inc"), "c-before-checkpoint\n").unwrap();
        let captured = capture_git_tree_checkpoint(&repo.0);
        assert!(
            !clean_canary.exists(),
            "filter.evil.clean must not run during checkpoint"
        );
        assert!(
            !process_canary.exists(),
            "filter.my.dotted.process must not run during checkpoint"
        );
        assert!(
            !include_canary.exists(),
            "filter.inc.clean (from include.path) must not run during checkpoint"
        );
        let (_head, tree_sha) =
            captured.expect("checkpoint must succeed even with filter.evil.required=true");

        std::fs::write(repo.0.join("a.txt"), "a-after-checkpoint\n").unwrap();
        std::fs::write(repo.0.join("b.dat"), "b-after-checkpoint\n").unwrap();
        std::fs::write(repo.0.join("c.inc"), "c-after-checkpoint\n").unwrap();
        restore_git_tree_checkpoint(&repo.0, &tree_sha).expect("restore must succeed");
        assert!(
            !smudge_canary.exists(),
            "filter.evil.smudge must not run during restore"
        );
        assert!(
            !process_canary.exists(),
            "filter.my.dotted.process must not run during restore"
        );
        for (file, expected) in [
            ("a.txt", "a-before-checkpoint\n"),
            ("b.dat", "b-before-checkpoint\n"),
            ("c.inc", "c-before-checkpoint\n"),
        ] {
            assert_eq!(
                std::fs::read_to_string(repo.0.join(file)).unwrap(),
                expected,
                "{file} must be restored byte-for-byte"
            );
        }
    }

    #[cfg(unix)]
    fn write_fake_git(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let fake_dir = dir.join("bin");
        std::fs::create_dir_all(&fake_dir).unwrap();
        let script = fake_dir.join("git");
        std::fs::write(&script, body).unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();
        fake_dir
    }

    #[cfg(unix)]
    fn fake_git_path(fake_dir: &std::path::Path) -> String {
        let parent = std::env::var("PATH").unwrap_or_default();
        format!("{}:{parent}", fake_dir.display())
    }

    /// FIX-102: `git_cmd` limpia el entorno, fija la configuración segura y
    /// pasa los `-c` de endurecimiento, sin heredar variables del proceso.
    #[test]
    #[cfg(unix)]
    fn git_cmd_clears_env_and_sets_safe_config() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("onyx_git_cmd_env_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let args_dump = dir.join("args.txt");
        let env_dump = dir.join("env.txt");
        let fake_dir = write_fake_git(
            &dir,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nenv > '{}'\n",
                args_dump.display(),
                env_dump.display()
            ),
        );
        let mut cmd = git_cmd(&dir);
        cmd.env("PATH", fake_git_path(&fake_dir));
        cmd.arg("status");
        let out = run_git(&mut cmd, CHECKPOINT_GIT_TIMEOUT_SHORT).expect("fake git must execute");
        assert!(out.status.success(), "fake git must succeed");

        let args = std::fs::read_to_string(&args_dump).unwrap();
        for expected in [
            "-c",
            "core.fsmonitor=false",
            "core.untrackedCache=false",
            "core.hooksPath=/dev/null",
            "diff.external=",
            "color.ui=false",
            "status",
        ] {
            assert!(
                args.lines().any(|l| l.trim() == expected),
                "git argv must contain {expected}: {args:?}"
            );
        }
        let env_text = std::fs::read_to_string(&env_dump).unwrap();
        let env_map: std::collections::HashMap<&str, &str> =
            env_text.lines().filter_map(|l| l.split_once('=')).collect();
        assert_eq!(env_map.get("GIT_CONFIG_NOSYSTEM"), Some(&"1"));
        assert_eq!(env_map.get("GIT_CONFIG_GLOBAL"), Some(&"/dev/null"));
        assert_eq!(env_map.get("GIT_OPTIONAL_LOCKS"), Some(&"0"));
        assert_eq!(env_map.get("GIT_TERMINAL_PROMPT"), Some(&"0"));
        assert_eq!(env_map.get("LANG"), Some(&"C"));
        assert_eq!(env_map.get("LC_ALL"), Some(&"C"));
        assert_eq!(env_map.get("GIT_PAGER"), Some(&"cat"));
        assert_eq!(env_map.get("GIT_NO_LAZY_FETCH"), Some(&"1"));
        assert_eq!(
            env_map.get("PATH").copied(),
            Some(fake_git_path(&fake_dir).as_str()),
            "PATH must be the one set on the command"
        );
        // HOME se copia solo si el proceso padre lo tiene (puede faltar en CI o
        // en servicios); nunca se inventa.
        let parent_home = std::env::var("HOME").ok();
        assert_eq!(
            env_map.get("HOME").copied(),
            parent_home.as_deref(),
            "HOME must be copied from the parent if and only if it is set there"
        );
        // Lista permitida: lo que fija `git_cmd` más lo que el propio `/bin/sh` del
        // git falso añade al arrancar. Cualquier otra variable (CARGO*, RUST_*,
        // GIT_DIR, GIT_INDEX_FILE, ...) sería una fuga del entorno del padre.
        let allowed = [
            "PATH",
            "HOME",
            "LANG",
            "LC_ALL",
            "GIT_OPTIONAL_LOCKS",
            "GIT_TERMINAL_PROMPT",
            "GIT_CONFIG_NOSYSTEM",
            "GIT_CONFIG_GLOBAL",
            "GIT_PAGER",
            "GIT_NO_LAZY_FETCH",
            "PWD",
            "OLDPWD",
            "SHLVL",
            "_",
        ];
        let leaked: Vec<&&str> = env_map.keys().filter(|k| !allowed.contains(*k)).collect();
        assert!(
            leaked.is_empty(),
            "parent env must not leak into git: {leaked:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FIX-102: un `git` que se cuelga debe fallar en el plazo, no colgar
    /// el checkpoint.
    #[test]
    #[cfg(unix)]
    fn git_cmd_kills_on_timeout() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "onyx_git_cmd_timeout_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_dir = write_fake_git(&dir, "#!/bin/sh\nsleep 30\n");
        let mut cmd = git_cmd(&dir);
        cmd.env("PATH", fake_git_path(&fake_dir));
        cmd.arg("status");
        let start = Instant::now();
        let res = run_git(&mut cmd, CHECKPOINT_GIT_TIMEOUT_SHORT);
        let elapsed = start.elapsed();
        assert!(res.is_err(), "hanging git must fail, got {res:?}");
        assert_eq!(
            res.unwrap_err().kind(),
            std::io::ErrorKind::TimedOut,
            "hanging git must fail with a timeout"
        );
        assert!(
            elapsed < Duration::from_secs(7),
            "a 5 s call must fail in < 7 s, took {elapsed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FIX-102: un nieto en segundo plano que hereda las tuberías no debe hacer
    /// esperar al llamador cuando git ya ha terminado (antes: `join` sin plazo).
    #[test]
    #[cfg(unix)]
    fn run_git_kills_background_grandchild_holding_pipes() {
        let dir = std::env::temp_dir().join(format!(
            "onyx_git_bg_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_dir = write_fake_git(&dir, "#!/bin/sh\nsleep 30 &\necho done\n");
        let mut cmd = git_cmd(&dir);
        cmd.env("PATH", fake_git_path(&fake_dir));
        let start = Instant::now();
        let out = run_git(&mut cmd, CHECKPOINT_GIT_TIMEOUT_SHORT).expect("fake git must succeed");
        let elapsed = start.elapsed();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "done");
        assert!(
            elapsed < Duration::from_secs(3),
            "a background grandchild must not delay run_git, took {elapsed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FIX-102: un descendiente que escapa del grupo (`setsid`) y retiene las
    /// tuberías no puede alargar `run_git` más allá del plazo.
    #[test]
    #[cfg(unix)]
    fn run_git_bounds_pipes_held_by_escaped_descendant() {
        let has_setsid = std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("setsid").is_file()));
        if !has_setsid {
            eprintln!("skipping: no `setsid` on PATH");
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "onyx_git_setsid_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("escaped.pid");
        // El hijo escribe su PID solo después de que `setsid` lo haya movido a una
        // sesión nueva; el shell padre espera esa señal antes de salir para que
        // `job.terminate()` no pueda matarlo antes de escapar (carrera del test).
        let fake_dir = write_fake_git(
            &dir,
            r#"#!/bin/sh
setsid sh -c 'echo $$ > "$ONYX_TEST_ESCAPED_PID"; exec sleep 30' &
while [ ! -s "$ONYX_TEST_ESCAPED_PID" ]; do :; done
"#,
        );
        let mut cmd = git_cmd(&dir);
        cmd.env("PATH", fake_git_path(&fake_dir));
        cmd.env("ONYX_TEST_ESCAPED_PID", &pid_file);
        let start = Instant::now();
        let res = run_git(&mut cmd, Duration::from_secs(1));
        let elapsed = start.elapsed();
        let escaped_pid = std::fs::read_to_string(&pid_file)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !escaped_pid.is_empty() {
            let _ = std::process::Command::new("sh")
                .args(["-c", "kill \"$1\" 2>/dev/null || true", "sh", &escaped_pid])
                .status();
        }
        assert!(
            !escaped_pid.is_empty(),
            "escaped descendant did not record its pid; setsid failed?"
        );
        assert_eq!(
            res.map(|o| o.status).unwrap_err().kind(),
            std::io::ErrorKind::TimedOut,
            "pipes held past the deadline must surface as a timeout"
        );
        assert!(
            elapsed < Duration::from_secs(3),
            "an escaped descendant must not extend run_git past its deadline, took {elapsed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FIX-102 (spec «Hanging git»): si `git add -A` se cuelga, el checkpoint falla
    /// dentro del plazo, no devuelve `tree_sha` y no deja el `.lock` del índice
    /// temporal.
    #[test]
    #[cfg(unix)]
    fn capture_returns_none_and_cleans_lock_when_git_add_hangs() {
        let repo = TestGitDir::new("fix102_hang");
        std::fs::write(repo.0.join("a.txt"), "a\n").unwrap();
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-q", "-m", "init"]);

        let parent_path = std::env::var_os("PATH").unwrap_or_default();
        let real_git = std::env::split_paths(&parent_path)
            .map(|d| d.join("git"))
            .find(|p| p.is_file())
            .expect("a real git must be on PATH");
        let lock_record = repo.0.join(".git/lock_path");
        let fake_dir = write_fake_git(
            &repo.0.join(".git"),
            &format!(
                "#!/bin/sh\n\
                 for a in \"$@\"; do\n\
                 \x20 if [ \"$a\" = add ]; then\n\
                 \x20   printf '%s' \"$GIT_INDEX_FILE.lock\" > '{}'\n\
                 \x20   : > \"$GIT_INDEX_FILE.lock\"\n\
                 \x20   exec sleep 30\n\
                 \x20 fi\n\
                 done\n\
                 exec '{}' \"$@\"\n",
                lock_record.display(),
                real_git.display()
            ),
        );
        TEST_GIT_PATH.with(|p| *p.borrow_mut() = Some(fake_git_path(&fake_dir).into()));
        let timeouts = CheckpointGitTimeouts {
            long: Duration::from_secs(1),
            short: CHECKPOINT_GIT_TIMEOUT_SHORT,
        };
        let start = Instant::now();
        let res = capture_git_tree_checkpoint_with(&repo.0, &[], timeouts);
        let elapsed = start.elapsed();
        TEST_GIT_PATH.with(|p| *p.borrow_mut() = None);

        assert_eq!(res, None, "a hanging git add must record no tree_sha");
        assert!(
            elapsed < Duration::from_secs(4),
            "a 1 s git add limit must fail in < 4 s, took {elapsed:?}"
        );
        let lock = std::fs::read_to_string(&lock_record).expect("fake git add must have run");
        assert!(
            !Path::new(&lock).exists(),
            "the temp index lock {lock} must be removed after the timeout"
        );
    }
}

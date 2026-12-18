//! Auditoría VPS de Adolfo sobre `onyx-workspace` (API pública):
//! FIX-38 (escritura a través de hardlinks hacia fuera del workspace) y FIX-39 (límites
//! `max_pids` / `max_memory_mb` sin aplicar al hijo en Unix). Cada bug lleva su control.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "linux")]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "linux")]
use onyx_workspace::{
    ProcessLimitMechanism, SandboxConfig, SandboxDriverKind, SandboxMode, VerifyConfig, VerifyRule,
    current_rlimit_nproc_hard, current_uid_tasks, detect_process_limit_mechanism,
    detect_sandbox_capabilities, shared_task_limit,
};
use onyx_workspace::{WorkspacePolicy, WorkspaceTools};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Tempdir con `ws/` (workspace) y `outside/` en el MISMO sistema de ficheros (hardlinks).
struct Env(PathBuf);

impl Env {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "onyx_vps_{prefix}_{}_{n}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("ws")).unwrap();
        fs::create_dir_all(dir.join("outside")).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
    fn ws(&self) -> PathBuf {
        self.0.join("ws")
    }
    #[cfg(unix)]
    fn outside(&self) -> PathBuf {
        self.0.join("outside")
    }
    fn tools(&self) -> WorkspaceTools {
        WorkspaceTools::new(WorkspacePolicy::new(self.ws()).unwrap())
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        // Los comandos de `shell_exec` crean `<temp_dir>/onyx-sandbox-<hash(ws)>` en el
        // proceso de test. No se puede redirigir `TMPDIR` aquí (el entorno del proceso es
        // compartido por los hilos del test: `set_var` es inseguro), así que se borra SOLO el
        // directorio que corresponde a este `ws()` único (su nombre sale de la ruta del
        // workspace); los restos de ejecuciones anteriores no se tocan.
        if let Ok(tmp) = onyx_workspace::ensure_sandbox_tmp_dir(&self.ws()) {
            let _ = fs::remove_dir_all(tmp);
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ───────────── FIX-38: hardlinks ─────────────

/// Control FIX-38: un fichero normal del workspace se escribe y se edita.
#[test]
fn fs_write_and_edit_regular_file_inside_workspace() {
    let env = Env::new("regular");
    fs::write(env.ws().join("a.txt"), "hello\n").unwrap();
    let t = env.tools();
    t.execute(
        "fs_edit",
        r#"{"path":"a.txt","old_text":"hello","new_text":"bye"}"#,
    )
    .unwrap();
    assert_eq!(fs::read_to_string(env.ws().join("a.txt")).unwrap(), "bye\n");
    t.execute("fs_write", r#"{"path":"a.txt","content":"new"}"#)
        .unwrap();
    assert_eq!(fs::read_to_string(env.ws().join("a.txt")).unwrap(), "new");
}

/// FIX-38: `ws/link` es un hardlink a `outside/secret.txt`. La ruta canónica está dentro del
/// workspace, así que `resolve_*` la acepta; la escritura atómica (temporal + `rename`)
/// sustituye la entrada de directorio sin truncar el inodo compartido: el fichero de
/// fuera no cambia.
#[cfg(unix)]
#[test]
fn writes_through_hardlink_do_not_modify_file_outside_workspace() {
    let env = Env::new("hardlink");
    let outside = env.outside().join("secret.txt");
    fs::write(&outside, "original secret\n").unwrap();
    fs::hard_link(&outside, env.ws().join("link")).unwrap();
    let t = env.tools();
    let w = t.execute(
        "fs_write",
        r#"{"path":"link","content":"pwned by fs_write\n"}"#,
    );
    let after_write = fs::read_to_string(&outside).unwrap();
    fs::write(&outside, "original secret\n").unwrap();
    let e = t.execute(
        "fs_edit",
        r#"{"path":"link","old_text":"original","new_text":"pwned by fs_edit"}"#,
    );
    let after_edit = fs::read_to_string(&outside).unwrap();
    let mut breaches = Vec::new();
    if after_write != "original secret\n" {
        breaches.push(format!("fs_write: {w:?}"));
    }
    if after_edit != "original secret\n" {
        breaches.push(format!("fs_edit: {e:?}"));
    }
    assert!(
        breaches.is_empty(),
        "outside file changed through hardlink: {breaches:?}"
    );
}

// ───────────── FIX-39 / FIX-100: límites del hijo ─────────────

/// Tope de procesos por job (`FIX-100`: ya no necesita el workaround `30_011` para esquivar
/// el defecto de `RLIMIT_NPROC` compartido por usuario).
#[cfg(target_os = "linux")]
const PIDS: u32 = 200;
#[cfg(target_os = "linux")]
const MEM_MB: u64 = 300;

#[cfg(target_os = "linux")]
fn limited_sandbox(mode: SandboxMode) -> SandboxConfig {
    SandboxConfig {
        mode,
        max_pids: Some(PIDS),
        max_memory_mb: Some(MEM_MB),
        ..SandboxConfig::default()
    }
}

#[cfg(target_os = "linux")]
fn limited_tools(env: &Env, mode: SandboxMode) -> WorkspaceTools {
    let sandbox = limited_sandbox(mode);
    WorkspaceTools::new(
        WorkspacePolicy::new(env.ws())
            .unwrap()
            .with_sandbox(sandbox)
            .with_command_timeout(Duration::from_secs(20)),
    )
}

/// Lo que el hijo observa: `/proc/self/limits` y, si existe, `pids.max`/`memory.max` de su
/// cgroup v2. Cualquiera de los dos mecanismos cuenta como límite aplicado.
#[cfg(target_os = "linux")]
const PROBE: &str = r#"while IFS= read -r l; do echo "$l"; done </proc/self/limits
cg=
{ IFS= read -r l; } </proc/self/cgroup 2>/dev/null && cg=${l##*:}
v=; { IFS= read -r v; } </sys/fs/cgroup$cg/pids.max 2>/dev/null; echo "CG_PIDS=$v"
v=; { IFS= read -r v; } </sys/fs/cgroup$cg/memory.max 2>/dev/null; echo "CG_MEM=$v""#;

#[cfg(target_os = "linux")]
fn limit_soft(out: &str, label: &str) -> Option<String> {
    out.lines()
        .find(|l| l.starts_with(label))
        .and_then(|l| l[label.len()..].split_whitespace().next())
        .map(str::to_string)
}

#[cfg(target_os = "linux")]
fn probe(env: &Env, mode: SandboxMode) -> String {
    let t = limited_tools(env, mode);
    let args = format!(r#"{{"command":{}}}"#, json_escape(PROBE));
    t.execute("shell_exec", &args).unwrap()
}

#[cfg(target_os = "linux")]
fn json_escape(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

#[cfg(target_os = "linux")]
fn pids_applied_for_mode(out: &str, mode: SandboxMode, uid_before: u64, uid_after: u64) -> bool {
    let sandbox = limited_sandbox(mode);
    let caps = detect_sandbox_capabilities();
    match detect_process_limit_mechanism(&sandbox, caps.native_driver) {
        ProcessLimitMechanism::Cgroup => out.contains(&format!("CG_PIDS={PIDS}\n")),
        ProcessLimitMechanism::Userns => {
            limit_soft(out, "Max processes").as_deref() == Some(&PIDS.to_string())
        }
        ProcessLimitMechanism::UidMargin => {
            let hard = current_rlimit_nproc_hard();
            let nproc = std::thread::available_parallelism().ok();
            let low = shared_task_limit(uid_before.min(uid_after).saturating_sub(256), hard, nproc);
            // Tolerar ráfagas temporales de hilos de otros tests en paralelo (`cargo test`),
            // comprobando que `soft` está dentro del rango `uid_tasks + margin` y acotado a `hard`.
            let high =
                shared_task_limit(uid_before.max(uid_after).saturating_add(4096), hard, nproc);
            limit_soft(out, "Max processes")
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|soft| soft >= low && soft <= high && soft <= hard)
        }
        ProcessLimitMechanism::None => true,
    }
}

#[cfg(target_os = "linux")]
fn mem_applied(out: &str) -> bool {
    let bytes = (MEM_MB * 1024 * 1024).to_string();
    limit_soft(out, "Max address space").as_deref() == Some(&bytes)
        || limit_soft(out, "Max data size").as_deref() == Some(&bytes)
        || out.contains(&format!("CG_MEM={bytes}\n"))
}

/// Control FIX-39: la sonda funciona (el hijo ve sus límites) y lee `Max processes`, `Max
/// address space` y el cgroup sin hacer `fork`.
#[cfg(target_os = "linux")]
#[test]
fn child_limits_probe_reads_proc_self_limits() {
    let env = Env::new("probe");
    let out = probe(&env, SandboxMode::Off);
    assert!(out.contains("Max processes"), "{out}");
    assert!(out.contains("Max address space"), "{out}");
    // La sonda no hace `fork`: ni «Cannot fork» ni comandos externos que falten.
    assert!(
        !out.contains("Cannot fork") && !out.contains("not found"),
        "{out}"
    );
    assert!(out.contains("CG_PIDS=") && out.contains("CG_MEM="), "{out}");
}

/// FIX-39 + FIX-100: con `max_pids = 200` ([`PIDS`]) y `max_memory_mb = 300` ([`MEM_MB`]),
/// el hijo de `shell_exec` ve ambos límites aplicados según el mecanismo activo (`cgroup`/
/// `userns` por job en `workspace-write`; `uid+margin` en `off` o sin `bwrap`).
#[cfg(target_os = "linux")]
#[test]
fn sandbox_limits_are_applied_to_child_process() {
    let env = Env::new("limits");
    let mut missing = Vec::new();
    for mode in [SandboxMode::Off, SandboxMode::WorkspaceWrite] {
        let uid_before = current_uid_tasks();
        let out = probe(&env, mode);
        let uid_after = current_uid_tasks();
        if !pids_applied_for_mode(&out, mode, uid_before, uid_after) {
            missing.push(format!("max_pids in {mode:?} (out={out})"));
        }
        if !mem_applied(&out) {
            missing.push(format!("max_memory_mb in {mode:?} (out={out})"));
        }
    }
    assert!(missing.is_empty(), "limits not applied: {missing:?}");
}

// ───────────── FIX-100: max_pids por job (cgroup / userns / uid+margin) ─────────────
//
// Nota (task 1.2): `onyx-workspace/tests/hostile_tools.rs::shell_timeout_kills_child_and_returns_quickly`
// y `open-onyx/tests/vps_audit.rs::workspace_write_sandbox_does_not_leak_web_or_provider_keys` son
// reproducciones dependientes de la carga del host del mismo defecto (`FIX-100`: `max_pids = 128`
// aplicado como `RLIMIT_NPROC` del usuario real).

#[cfg(target_os = "linux")]
fn run_in_busy_userns(
    test_name: &str,
    thread_count: usize,
    body: impl FnOnce() + std::panic::UnwindSafe,
) {
    use std::process::Command;
    use std::sync::{Arc, Condvar, Mutex};

    const SENTINEL: &str = "ONYX_FIX100_IN_USERNS";
    if std::env::var_os(SENTINEL).is_none() {
        let exe = std::env::current_exe().expect("current_exe");
        let mut cmd = Command::new("unshare");
        cmd.args(["--user", "--map-current-user", "--"])
            .arg(&exe)
            .args(["--exact", test_name, "--nocapture"]);
        if std::env::args().any(|a| a == "--ignored" || a == "--include-ignored") {
            cmd.arg("--ignored");
        }
        cmd.env(SENTINEL, "1");
        let out = cmd.output().expect("failed to execute unshare");
        assert!(
            out.status.success(),
            "busy userns child test `{test_name}` failed (status={:?}):\nstdout:\n{}\nstderr:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }

    let state = Arc::new((Mutex::new((0usize, false)), Condvar::new()));
    let mut handles = Vec::with_capacity(thread_count);
    for i in 0..thread_count {
        let st = Arc::clone(&state);
        let h = std::thread::Builder::new()
            .name(format!("busy-task-{i}"))
            .stack_size(128 * 1024)
            .spawn(move || {
                let (lock, cv) = &*st;
                let mut guard = lock.lock().unwrap();
                guard.0 += 1;
                if guard.0 == thread_count {
                    cv.notify_all();
                }
                while !guard.1 {
                    guard = cv.wait(guard).unwrap();
                }
            })
            .unwrap_or_else(|e| panic!("failed to spawn sleeping thread #{i}: {e}"));
        handles.push(h);
    }

    {
        let (lock, cv) = &*state;
        let mut guard = lock.lock().unwrap();
        while guard.0 < thread_count {
            guard = cv.wait(guard).unwrap();
        }
    }

    let res = std::panic::catch_unwind(body);

    {
        let (lock, cv) = &*state;
        let mut guard = lock.lock().unwrap();
        guard.1 = true;
        cv.notify_all();
    }
    for h in handles {
        let _ = h.join();
    }
    if let Err(payload) = res {
        std::panic::resume_unwind(payload);
    }
}

/// FIX-100: con la configuración por defecto y un usuario con >= 1100 tareas activas en el
/// mismo user namespace, `shell_exec "true"` debe terminar con `exit_code: 0` tanto en
/// `off` como en `workspace-write`, sin `Cannot fork` ni `Creating new namespace failed`.
#[cfg(target_os = "linux")]
#[test]
fn shell_exec_default_config_works_with_many_user_tasks() {
    run_in_busy_userns(
        "shell_exec_default_config_works_with_many_user_tasks",
        1100,
        || {
            let env = Env::new("fix100_busy");
            for mode in [SandboxMode::Off, SandboxMode::WorkspaceWrite] {
                let sandbox = SandboxConfig {
                    mode,
                    ..SandboxConfig::default()
                };
                let tools = WorkspaceTools::new(
                    WorkspacePolicy::new(env.ws())
                        .unwrap()
                        .with_sandbox(sandbox)
                        .with_command_timeout(Duration::from_secs(20)),
                );
                for cmd_json in [
                    r#"{"command":"true"}"#,
                    r#"{"command":"/bin/true && true"}"#,
                ] {
                    let out = tools.execute("shell_exec", cmd_json).unwrap_or_else(|e| {
                        panic!("shell_exec {cmd_json} failed in {mode:?}: {e}")
                    });
                    assert!(
                        out.contains("exit_code: 0"),
                        "expected exit_code: 0 for {cmd_json} in {mode:?}, got:\n{out}"
                    );
                    assert!(
                        !out.contains("Cannot fork")
                            && !out.contains("Creating new namespace failed"),
                        "fork/userns failure for {cmd_json} in {mode:?}:\n{out}"
                    );
                }
            }
        },
    );
}

/// Helper interno invocado por `bwrap_job_hits_eagain_above_limit` y
/// `off_mode_fork_bomb_hits_eagain_at_fallback_limit` para intentar crear `N` hilos reales
/// y reportar el primer `EAGAIN` (errno 11) sin dependencias externas.
#[cfg(target_os = "linux")]
#[ignore = "helper subprocess invoked by FIX-100 EAGAIN tests"]
#[test]
fn fix100_spawn_threads_helper() {
    use std::sync::{Arc, Condvar, Mutex};

    let target: usize = std::env::var("ONYX_FIX100_SPAWN_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(250);
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let mut handles = Vec::with_capacity(target);
    let mut hit_eagain_at: Option<usize> = None;

    for i in 0..target {
        let g = Arc::clone(&gate);
        match std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || {
                let (lock, cv) = &*g;
                let mut done = lock.lock().unwrap();
                while !*done {
                    done = cv.wait(done).unwrap();
                }
            }) {
            Ok(h) => handles.push(h),
            Err(e) => {
                if e.raw_os_error() == Some(11) || e.kind() == std::io::ErrorKind::WouldBlock {
                    hit_eagain_at = Some(i);
                } else {
                    eprintln!("UNEXPECTED_ERR_AT={i}:{e}");
                }
                break;
            }
        }
    }

    {
        let (lock, cv) = &*gate;
        let mut done = lock.lock().unwrap();
        *done = true;
        cv.notify_all();
    }
    for h in handles {
        let _ = h.join();
    }

    if let Some(at) = hit_eagain_at {
        println!("HIT_EAGAIN_AT={at}");
    } else {
        println!("ALL_SPAWNED={target}");
    }
}

/// FIX-100 (task 3.1): en Linux con `bwrap` y mecanismo `userns`, el job ve exactamente
/// `max_pids` en `/proc/self/limits` (`Max processes`).
#[cfg(target_os = "linux")]
#[test]
fn bwrap_job_sees_max_pids_in_proc_self_limits() {
    let caps = detect_sandbox_capabilities();
    if caps.native_driver != SandboxDriverKind::Bwrap {
        eprintln!("skipping bwrap_job_sees_max_pids_in_proc_self_limits: bwrap not usable on host");
        return;
    }
    let sandbox = SandboxConfig {
        mode: SandboxMode::WorkspaceWrite,
        max_pids: Some(200),
        ..SandboxConfig::default()
    };
    let mech = detect_process_limit_mechanism(&sandbox, caps.native_driver);
    if mech != ProcessLimitMechanism::Userns {
        eprintln!(
            "skipping bwrap_job_sees_max_pids_in_proc_self_limits: active mechanism is {:?}",
            mech
        );
        return;
    }
    let env = Env::new("bwrap_limits");
    let tools = WorkspaceTools::new(
        WorkspacePolicy::new(env.ws())
            .unwrap()
            .with_sandbox(sandbox)
            .with_command_timeout(Duration::from_secs(20)),
    );
    let args = format!(r#"{{"command":{}}}"#, json_escape(PROBE));
    let out = tools.execute("shell_exec", &args).unwrap();
    assert_eq!(
        limit_soft(&out, "Max processes").as_deref(),
        Some("200"),
        "expected Max processes = 200 inside bwrap userns, got:\n{out}"
    );
}

/// FIX-100 (task 3.1): con `max_pids = 200` dentro de `bwrap`, intentar crear `N + 50` (250)
/// hilos falla con `EAGAIN` antes de llegar al 250.º.
#[cfg(target_os = "linux")]
#[test]
fn bwrap_job_hits_eagain_above_limit() {
    let caps = detect_sandbox_capabilities();
    if caps.native_driver != SandboxDriverKind::Bwrap {
        eprintln!("skipping bwrap_job_hits_eagain_above_limit: bwrap not usable on host");
        return;
    }
    let env = Env::new("bwrap_eagain");
    let exe = std::env::current_exe().expect("current_exe");
    let helper_bin = env.ws().join("fix100_helper_bin");
    fs::copy(&exe, &helper_bin).expect("copy test binary into workspace");

    let sandbox = SandboxConfig {
        mode: SandboxMode::WorkspaceWrite,
        max_pids: Some(200),
        env_passthrough: vec!["ONYX_FIX100_SPAWN_COUNT".to_string()],
        ..SandboxConfig::default()
    };
    let tools = WorkspaceTools::new(
        WorkspacePolicy::new(env.ws())
            .unwrap()
            .with_sandbox(sandbox)
            .with_command_timeout(Duration::from_secs(20)),
    );
    let cmd = format!(
        "ONYX_FIX100_SPAWN_COUNT=250 {} --ignored --exact fix100_spawn_threads_helper --nocapture",
        helper_bin.display()
    );
    let out = tools
        .execute(
            "shell_exec",
            &format!(r#"{{"command":{}}}"#, json_escape(&cmd)),
        )
        .unwrap();
    assert!(
        out.contains("HIT_EAGAIN_AT="),
        "expected thread creation to hit EAGAIN below 250 inside bwrap, got:\n{out}"
    );
    assert!(
        !out.contains("ALL_SPAWNED=250"),
        "should not have spawned all 250 threads under max_pids=200:\n{out}"
    );
}

/// FIX-100 (task 3.3): en modo `off`, `RLIMIT_NPROC` se fija a `min(hard, uid_tasks + margin)`
/// calculado en cada spawn.
#[cfg(target_os = "linux")]
#[test]
fn off_mode_limit_is_uid_tasks_plus_margin() {
    let env = Env::new("off_margin");
    let hard = current_rlimit_nproc_hard();
    let nproc = std::thread::available_parallelism().ok();
    let uid_before = current_uid_tasks();

    let tools = WorkspaceTools::new(
        WorkspacePolicy::new(env.ws())
            .unwrap()
            .with_sandbox(SandboxConfig {
                mode: SandboxMode::Off,
                ..SandboxConfig::default()
            })
            .with_command_timeout(Duration::from_secs(20)),
    );
    let out = tools
        .execute(
            "shell_exec",
            &format!(r#"{{"command":{}}}"#, json_escape(PROBE)),
        )
        .unwrap();
    let uid_after = current_uid_tasks();
    let soft: u64 = limit_soft(&out, "Max processes")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("expected numeric Max processes in off mode, got:\n{out}"));
    let low = shared_task_limit(uid_before.min(uid_after).saturating_sub(256), hard, nproc);
    let high = shared_task_limit(uid_before.max(uid_after).saturating_add(4096), hard, nproc);
    assert!(soft <= hard, "soft ({soft}) must not exceed hard ({hard})");
    assert!(
        soft >= low && soft <= high,
        "expected soft in uid_tasks+margin range [{low}, {high}] (uid_before={uid_before}, uid_after={uid_after}, hard={hard}), got {soft}"
    );
}

/// FIX-100 (spec scenario: "Fork bomb is still stopped"): en modo `off` con el límite de
/// fallback acotado al límite duro dentro de un user namespace, crear tareas sin cota falla
/// con `EAGAIN` al alcanzar el límite calculado.
#[cfg(target_os = "linux")]
#[test]
fn off_mode_fork_bomb_hits_eagain_at_fallback_limit() {
    use std::process::Command;

    const SENTINEL: &str = "ONYX_FIX100_FORKBOMB_USERNS";
    if std::env::var_os(SENTINEL).is_none() {
        let exe = std::env::current_exe().expect("current_exe");
        let mut cmd = Command::new("unshare");
        cmd.args([
            "--user",
            "--map-current-user",
            "--",
            "prlimit",
            "--nproc=220:220",
            "--",
        ])
        .arg(&exe)
        .args([
            "--exact",
            "off_mode_fork_bomb_hits_eagain_at_fallback_limit",
            "--nocapture",
        ])
        .env(SENTINEL, "1");
        let out = cmd.output().expect("failed to execute unshare + prlimit");
        assert!(
            out.status.success(),
            "fork-bomb userns test failed (status={:?}):\nstdout:\n{}\nstderr:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }

    // Como root (uid 0 con CAP_SYS_RESOURCE), el kernel ignora RLIMIT_NPROC; omitir solo ese caso.
    let is_root = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| onyx_workspace::parse_proc_status_uid_and_threads(&s))
        .is_some_and(|(uid, _)| uid == 0);
    if is_root {
        eprintln!("skipping off_mode_fork_bomb_hits_eagain_at_fallback_limit under uid 0");
        return;
    }

    let env = Env::new("off_forkbomb");
    let exe = std::env::current_exe().expect("current_exe");
    let tools = WorkspaceTools::new(
        WorkspacePolicy::new(env.ws())
            .unwrap()
            .with_sandbox(SandboxConfig {
                mode: SandboxMode::Off,
                ..SandboxConfig::default()
            })
            .with_command_timeout(Duration::from_secs(20)),
    );
    let cmd = format!(
        "ONYX_FIX100_SPAWN_COUNT=300 {} --ignored --exact fix100_spawn_threads_helper --nocapture",
        exe.display()
    );
    let out = tools
        .execute(
            "shell_exec",
            &format!(r#"{{"command":{}}}"#, json_escape(&cmd)),
        )
        .unwrap();
    assert!(
        out.contains("HIT_EAGAIN_AT="),
        "expected fork bomb in off mode to hit EAGAIN at computed fallback limit, got:\n{out}"
    );
}

/// FIX-100 (task 3.4): un comando de `[verify]` confiado ejecutado tras `fs_write` con límites
/// por defecto sobre un usuario con >= 1100 tareas reporta `PASS`, nunca `Cannot fork`.
#[cfg(target_os = "linux")]
#[test]
fn verify_command_runs_with_default_limits_on_busy_host() {
    run_in_busy_userns(
        "verify_command_runs_with_default_limits_on_busy_host",
        1100,
        || {
            let env = Env::new("fix100_verify");
            let verify_cfg = VerifyConfig {
                on_edit: true,
                max_secs: 20,
                rules: vec![VerifyRule {
                    glob: "**/*.txt".to_string(),
                    command: "/bin/true && true".to_string(),
                    max_secs: Some(20),
                }],
            };
            let policy = WorkspacePolicy::new(env.ws())
                .unwrap()
                .with_sandbox(SandboxConfig::default())
                .with_verify(verify_cfg)
                .with_command_timeout(Duration::from_secs(20));
            let tools = WorkspaceTools::new(policy);
            let out = tools
                .execute("fs_write", r#"{"path":"hello.txt","content":"hi\n"}"#)
                .unwrap();
            assert!(
                out.contains("[verify: PASS]"),
                "expected [verify: PASS] on busy host, got:\n{out}"
            );
            assert!(
                !out.contains("Cannot fork") && !out.contains("Creating new namespace failed"),
                "verify must not fail with fork/userns error:\n{out}"
            );
        },
    );
}

/// FIX-100 (task 3.4): los servicios Sprout con límites por defecto arrancan y funcionan en
/// un host con >= 1100 tareas del usuario sin fallar con `Cannot fork`.
#[cfg(target_os = "linux")]
#[test]
fn sprout_service_runs_with_default_limits_on_busy_host() {
    run_in_busy_userns(
        "sprout_service_runs_with_default_limits_on_busy_host",
        1100,
        || {
            let env = Env::new("fix100_sprout");
            fs::write(
                env.ws().join("sprout.toml"),
                r#"
[services.ping]
kind = "process"
cmd = "/bin/true && echo SPROUT_BUSY_OK && sleep 5"
ready_log = "SPROUT_BUSY_OK"
"#,
            )
            .unwrap();
            let trust_file = env.outside().join("trusted_workspaces.toml");
            onyx_workspace::trust_workspace(&env.ws(), Some(&trust_file)).unwrap();
            let policy = WorkspacePolicy::new(env.ws())
                .unwrap()
                .with_loaded_config_from_store(Some(&trust_file), false)
                .with_command_timeout(Duration::from_secs(20));
            let tools = WorkspaceTools::new(policy);
            let out = tools
                .execute("service_start", r#"{"id":"ping","wait_ready_secs":10}"#)
                .unwrap_or_else(|e| panic!("service_start failed on busy host: {e}"));
            assert!(
                out.contains("READY") || out.contains("SPROUT_BUSY_OK"),
                "expected Sprout service ready on busy host, got:\n{out}"
            );
            assert!(
                !out.contains("Cannot fork"),
                "Sprout service must not fail with Cannot fork:\n{out}"
            );
            let _ = tools.execute("service_stop", r#"{"id":"ping"}"#);
        },
    );
}

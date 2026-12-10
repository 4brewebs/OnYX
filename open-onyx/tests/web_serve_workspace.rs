//! Tests de caja negra para `GET /api/v1/workspace/status` y las guardas Fetch Metadata/Origin
//! (`add-workspace-status-endpoint`, D-6).

mod common;
mod common_web;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::{FINISH_STOP, FakeOpenAi, Step, delta, json_string};
use common_web::{ServeGuard, ServeOpts, build_request};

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

fn init_sample_repo(dir: &Path) {
    git_in(dir, &["init", "-q"]);
    git_in(dir, &["config", "user.name", "Test"]);
    git_in(dir, &["config", "user.email", "test@example.com"]);
    fs::write(dir.join("stats.py"), "a = 1\nb = 2\n").unwrap();
    fs::write(dir.join("old.py"), "old = True\n").unwrap();
    git_in(dir, &["add", "stats.py", "old.py"]);
    git_in(dir, &["commit", "-q", "-m", "init"]);

    fs::write(dir.join("notes.txt"), "hello\n").unwrap();
    fs::write(dir.join("stats.py"), "a = 1\nb = 9\n").unwrap();
    fs::remove_file(dir.join("old.py")).unwrap();
}

#[test]
fn workspace_status_live_matches_disk() {
    let srv = ServeGuard::start_with(
        "ws_live",
        ServeOpts {
            prepare: Some(&init_sample_repo),
            ..ServeOpts::default()
        },
    );

    let r = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["schema"], "onyx.web.workspace.v1");
    assert_eq!(j["view"]["kind"], "live");
    assert_eq!(j["available"], true);
    assert!(j["reason"].is_null());
    assert_eq!(j["base"], "HEAD");
    assert_eq!(j["total"], 3);
    assert_eq!(j["truncated"], false);
    assert_eq!(j["hidden"], 0);

    let boot = j["boot"].as_str().expect("boot string");
    assert_eq!(boot.len(), 16);
    assert!(boot.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    let rev = j["rev"].as_u64().expect("rev u64");
    assert!(rev >= 1);
    assert_eq!(j["view_id"], format!("live:{boot}:{rev}"));

    assert_eq!(
        j["limits"],
        serde_json::json!({
            "max_files": 2000,
            "max_diff_bytes": 65536,
            "max_diff_lines": 2000,
            "max_line_chars": 2000
        })
    );

    let files = j["files"].as_array().expect("files array");
    let paths: Vec<_> = files.iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, vec!["notes.txt", "old.py", "stats.py"]);
    assert_eq!(files[0]["status"], "added");
    assert_eq!(files[1]["status"], "deleted");
    assert_eq!(files[2]["status"], "modified");
    for f in files {
        assert_eq!(f["fp"].as_str().unwrap().len(), 16);
    }

    // Edición externa tras la caché: `fresh=1` la refleja y sube `rev`.
    fs::write(srv.ws.ws.join("extra.txt"), "brand new\n").unwrap();
    let r2 = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r2.status, 200);
    let j2 = r2.json();
    assert_eq!(j2["boot"], boot);
    assert!(j2["rev"].as_u64().unwrap() > rev);
    assert_eq!(j2["total"], 4);
}

#[test]
fn workspace_status_has_no_file_content() {
    let canary = "UNIQUE-CANARY-7731";
    let srv = ServeGuard::start_with(
        "ws_no_content",
        ServeOpts {
            prepare: Some(&|dir| {
                git_in(dir, &["init", "-q"]);
                git_in(dir, &["config", "user.name", "Test"]);
                git_in(dir, &["config", "user.email", "test@example.com"]);
                fs::write(dir.join("a.txt"), "before\n").unwrap();
                git_in(dir, &["add", "a.txt"]);
                git_in(dir, &["commit", "-q", "-m", "init"]);
                fs::write(dir.join("a.txt"), format!("{canary}\n")).unwrap();
                fs::write(dir.join(".env"), "SECRET_TOKEN=topsecret\n").unwrap();
            }),
            ..ServeOpts::default()
        },
    );

    let r = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let body = r.text();
    assert!(
        !body.contains(canary),
        "status response must never include file content: {body}"
    );
    assert!(
        !body.contains(".env"),
        "status response must never leak secret paths: {body}"
    );
    assert_eq!(r.json()["hidden"], 1);
}

#[test]
fn workspace_status_unavailable_when_not_a_git_repo() {
    let srv = ServeGuard::start("ws_not_git");
    let r = srv.get(
        "/api/v1/workspace/status",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["schema"], "onyx.web.workspace.v1");
    assert_eq!(j["available"], false);
    assert_eq!(j["reason"], "not_git");
    assert_eq!(j["files"], serde_json::json!([]));
    assert_eq!(j["total"], 0);
}

#[test]
fn workspace_status_same_rev_without_changes() {
    let srv = ServeGuard::start_with(
        "ws_same_rev",
        ServeOpts {
            prepare: Some(&init_sample_repo),
            ..ServeOpts::default()
        },
    );

    let r1 = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r1.status, 200);
    let j1 = r1.json();

    let r2 = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r2.status, 200);
    let j2 = r2.json();

    assert_eq!(j1["boot"], j2["boot"]);
    assert_eq!(j1["rev"], j2["rev"]);
}

#[test]
fn workspace_status_new_boot_after_restart() {
    let srv1 = ServeGuard::start("ws_boot_1");
    let r1 = srv1.get(
        "/api/v1/workspace/status",
        &[("Authorization", &srv1.bearer())],
    );
    assert_eq!(r1.status, 200);
    let boot1 = r1.json()["boot"].as_str().unwrap().to_string();
    drop(srv1);

    let srv2 = ServeGuard::start("ws_boot_2");
    let r2 = srv2.get(
        "/api/v1/workspace/status",
        &[("Authorization", &srv2.bearer())],
    );
    assert_eq!(r2.status, 200);
    let boot2 = r2.json()["boot"].as_str().unwrap().to_string();

    assert_ne!(boot1, boot2, "boot must be random per process");
}

#[test]
fn workspace_endpoints_require_authentication() {
    let srv = ServeGuard::start("ws_auth_req");
    let r = srv.get("/api/v1/workspace/status", &[]);
    assert_eq!(r.status, 401, "{}", r.text());

    // Método incorrecto autenticado → 404.
    let r_post = srv.post(
        "/api/v1/workspace/status",
        &[
            ("Authorization", &srv.bearer()),
            ("Sec-Fetch-Site", "same-origin"),
        ],
        "{}",
    );
    assert_eq!(r_post.status, 404, "{}", r_post.text());
}

#[test]
fn workspace_endpoints_reject_invalid_bearer_without_cookie_fallback() {
    let srv = ServeGuard::start("ws_invalid_bearer");
    let cookie = srv.login_cookie();

    let r = srv.get(
        "/api/v1/workspace/status",
        &[
            ("Authorization", "Bearer onyx_wrong_key"),
            ("Cookie", &cookie),
            ("Sec-Fetch-Site", "same-origin"),
        ],
    );
    assert_eq!(r.status, 401, "{}", r.text());
}

#[test]
fn workspace_endpoints_reject_cross_site_fetch_metadata() {
    let allowed_origin = "http://localhost:5173";
    let srv = ServeGuard::start_with(
        "ws_fetch_meta",
        ServeOpts {
            cors_origin: Some(allowed_origin),
            ..ServeOpts::default()
        },
    );
    let cookie = srv.login_cookie();
    let bearer = srv.bearer();

    // Cross-site con cookie → 403 con el mensaje exacto del contrato.
    let r_cross = srv.get(
        "/api/v1/workspace/status",
        &[("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")],
    );
    assert_eq!(r_cross.status, 403, "{}", r_cross.text());
    assert_eq!(
        r_cross.json()["error"],
        "cross-site GET blocked by Sec-Fetch-Site policy"
    );

    // Same-origin con cookie → 200.
    let r_same = srv.get(
        "/api/v1/workspace/status",
        &[("Cookie", &cookie), ("Sec-Fetch-Site", "same-origin")],
    );
    assert_eq!(r_same.status, 200, "{}", r_same.text());

    // Cross-site con Bearer válido + Origin igual a --cors-origin → 200.
    let r_cors_bearer = srv.get(
        "/api/v1/workspace/status",
        &[
            ("Authorization", &bearer),
            ("Sec-Fetch-Site", "cross-site"),
            ("Origin", allowed_origin),
        ],
    );
    assert_eq!(r_cors_bearer.status, 200, "{}", r_cors_bearer.text());
}

#[test]
fn workspace_endpoints_reject_foreign_origin_without_fetch_metadata() {
    let srv = ServeGuard::start("ws_foreign_origin");
    let cookie = srv.login_cookie();

    let r = srv.get(
        "/api/v1/workspace/status",
        &[("Cookie", &cookie), ("Origin", "https://evil.example")],
    );
    assert_eq!(r.status, 403, "{}", r.text());
}

#[test]
fn existing_get_routes_are_not_affected_by_the_new_guard() {
    let srv = ServeGuard::start("ws_existing_gets");
    let cookie = srv.login_cookie();

    let r = srv.request(&build_request(
        "GET",
        "/api/v1/state",
        &[("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")],
        None,
    ));
    assert_eq!(
        r.status,
        200,
        "existing GET /api/v1/state must stay 200: {}",
        r.text()
    );
}

#[test]
fn workspace_diff_requires_rev_and_returns_409_when_stale() {
    let srv = ServeGuard::start_with(
        "ws_diff_rev",
        ServeOpts {
            prepare: Some(&init_sample_repo),
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();

    let st1 = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    assert_eq!(st1.status, 200);
    let j1 = st1.json();
    let boot = j1["boot"].as_str().unwrap().to_string();
    let rev1 = j1["rev"].as_u64().unwrap();

    // Sin `rev` → 400.
    let no_rev = srv.get(
        "/api/v1/workspace/diff?path=stats.py",
        &[("Authorization", &bearer)],
    );
    assert_eq!(no_rev.status, 400, "{}", no_rev.text());

    // Con `rev` actual → 200 y diff sin cabeceras empezando en `@@`.
    let ok = srv.get(
        &format!("/api/v1/workspace/diff?path=stats.py&rev={rev1}"),
        &[("Authorization", &bearer)],
    );
    assert_eq!(ok.status, 200, "{}", ok.text());
    let ok_json = ok.json();
    assert_eq!(ok_json["schema"], "onyx.web.workspace.v1");
    assert_eq!(ok_json["boot"], boot);
    assert_eq!(ok_json["rev"], rev1);
    assert_eq!(ok_json["view_id"], format!("live:{boot}:{rev1}"));
    assert_eq!(ok_json["path"], "stats.py");
    assert_eq!(ok_json["status"], "modified");
    assert_eq!(ok_json["kind"], "text");
    assert_eq!(ok_json["truncated"], false);
    assert_eq!(ok_json["redacted"], false);
    let diff = ok_json["diff"].as_str().expect("diff string");
    assert!(diff.starts_with("@@ "), "got diff: {diff:?}");

    // Fichero no cambiado → 404 not_changed.
    let not_changed = srv.get(
        &format!("/api/v1/workspace/diff?path=missing.py&rev={rev1}"),
        &[("Authorization", &bearer)],
    );
    assert_eq!(not_changed.status, 404, "{}", not_changed.text());
    assert_eq!(not_changed.json()["error"], "not_changed");

    // Modificar disco y refrescar para subir `rev`.
    fs::write(srv.ws.ws.join("stats.py"), "a = 1\nb = 999\n").unwrap();
    let st2 = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    let rev2 = st2.json()["rev"].as_u64().unwrap();
    assert!(rev2 > rev1);

    // Pedir diff con `rev1` obsoleto → 409 stale con boot y rev2 actuales.
    let stale = srv.get(
        &format!("/api/v1/workspace/diff?path=stats.py&rev={rev1}"),
        &[("Authorization", &bearer)],
    );
    assert_eq!(stale.status, 409, "{}", stale.text());
    let sj = stale.json();
    assert_eq!(sj["schema"], "onyx.web.workspace.v1");
    assert_eq!(sj["error"], "stale");
    assert_eq!(sj["boot"], boot);
    assert_eq!(sj["rev"], rev2);
}

#[test]
fn workspace_diff_traversal_and_absolute_paths_never_leak_canary() {
    let canary = "OUTSIDE-DIFF-CANARY-9912";
    let srv = ServeGuard::start_with(
        "ws_diff_traversal",
        ServeOpts {
            prepare: Some(&|dir| {
                init_sample_repo(dir);
                fs::write(
                    dir.parent().unwrap().join("secret.txt"),
                    format!("{canary}\n"),
                )
                .unwrap();
            }),
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();
    let st = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    let rev = st.json()["rev"].as_u64().unwrap();

    for raw_path in [
        "../secret.txt",
        "a/../secret.txt",
        "./stats.py",
        "/etc/passwd",
        "%2e%2e%2fsecret.txt",
        "%252e%252e%252fsecret.txt",
    ] {
        let r = srv.get(
            &format!("/api/v1/workspace/diff?path={raw_path}&rev={rev}"),
            &[("Authorization", &bearer)],
        );
        assert_eq!(r.status, 400, "path={raw_path}: {}", r.text());
        assert_eq!(r.json()["error"], "bad_path", "path={raw_path}");
        assert!(
            !r.text().contains(canary),
            "canary leaked for path={raw_path}"
        );
    }
}

#[test]
fn workspace_diff_option_like_path_is_not_interpreted_by_git() {
    let srv = ServeGuard::start_with(
        "ws_diff_opt",
        ServeOpts {
            prepare: Some(&init_sample_repo),
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();
    let st = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    let rev = st.json()["rev"].as_u64().unwrap();

    let out_file = srv.ws.root.join("should_not_exist");
    let flag_path = format!("--output={}", out_file.to_string_lossy().replace('\\', "/"));

    for bad in ["-x", &flag_path] {
        let r = srv.get(
            &format!("/api/v1/workspace/diff?path={bad}&rev={rev}"),
            &[("Authorization", &bearer)],
        );
        assert_eq!(r.status, 400, "bad={bad}: {}", r.text());
        assert_eq!(r.json()["error"], "bad_path");
    }
    assert!(
        !out_file.exists(),
        "git must never interpret option-like path and create output file"
    );
}

#[test]
fn workspace_busy_returns_503_with_retry_after() {
    use std::time::{Duration, Instant};

    let tmp_bin = std::env::temp_dir().join(format!("onyx_ws_busy_bin_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_bin);
    fs::create_dir_all(&tmp_bin).unwrap();

    let sleep_flag = tmp_bin.join("slow.flag");
    let holding_ready = tmp_bin.join("holding.ready");

    let sys_path = std::env::var_os("PATH").expect("PATH must be set");
    let real_git = std::env::split_paths(&sys_path)
        .find_map(|d| {
            #[cfg(windows)]
            let cands = ["git.exe", "git.cmd", "git"];
            #[cfg(not(windows))]
            let cands = ["git"];
            for name in cands {
                let p = d.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
            None
        })
        .expect("real git binary on PATH");

    #[cfg(unix)]
    {
        let wrapper = tmp_bin.join("git");
        let script = format!(
            "#!/bin/sh\nif [ -f \"{}\" ]; then\n  touch \"{}\"\n  sleep 2\nfi\nexec \"{}\" \"$@\"\n",
            sleep_flag.display(),
            holding_ready.display(),
            real_git.display()
        );
        fs::write(&wrapper, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&wrapper).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&wrapper, perms).unwrap();
    }
    #[cfg(windows)]
    {
        let wrapper = tmp_bin.join("git.cmd");
        let script = format!(
            "@echo off\r\nif exist \"{}\" (\r\n  echo ready > \"{}\"\r\n  ping -n 3 127.0.0.1 >nul\r\n)\r\n\"{}\" %*\r\n",
            sleep_flag.display(),
            holding_ready.display(),
            real_git.display()
        );
        fs::write(&wrapper, script).unwrap();
    }

    let mut path_list = vec![tmp_bin.clone()];
    path_list.extend(std::env::split_paths(&sys_path));
    let joined_path = std::env::join_paths(path_list)
        .unwrap()
        .to_string_lossy()
        .into_owned();

    let srv = ServeGuard::start_with(
        "ws_diff_busy",
        ServeOpts {
            prepare: Some(&init_sample_repo),
            extra_env: &[("PATH", &joined_path)],
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();

    let st = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    assert_eq!(st.status, 200, "{}", st.text());
    let rev = st.json()["rev"].as_u64().unwrap();

    fs::write(&sleep_flag, "1").unwrap();
    let addr = srv.addr;
    let bearer_bg = bearer.clone();
    let bg = std::thread::spawn(move || {
        use std::io::{Read, Write};
        if let Ok(mut stream) = std::net::TcpStream::connect(addr) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let req = build_request(
                "GET",
                "/api/v1/workspace/status?fresh=1",
                &[("Authorization", &bearer_bg)],
                None,
            );
            let _ = stream.write_all(req.as_bytes());
            let mut sink = Vec::new();
            let _ = stream.read_to_end(&mut sink);
        }
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    while !holding_ready.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        holding_ready.exists(),
        "slow git wrapper never entered the panel git mutex"
    );

    let busy = srv.get(
        &format!("/api/v1/workspace/diff?path=stats.py&rev={rev}"),
        &[("Authorization", &bearer)],
    );
    assert_eq!(busy.status, 503, "{}", busy.text());
    assert_eq!(busy.header("retry-after"), Some("1"));
    assert_eq!(busy.json()["error"], "busy");

    let _ = fs::remove_file(&sleep_flag);
    let _ = bg.join();
    let _ = fs::remove_dir_all(&tmp_bin);
}

#[test]
fn workspace_diff_redacts_secret_end_to_end() {
    let secret = "sk-abcdefghijklmnopqrstuvwxyz";
    let srv = ServeGuard::start_with(
        "ws_diff_redact",
        ServeOpts {
            prepare: Some(&|dir| {
                git_in(dir, &["init", "-q"]);
                git_in(dir, &["config", "user.name", "Test"]);
                git_in(dir, &["config", "user.email", "test@example.com"]);
                fs::write(dir.join("config.py"), "key = empty\n").unwrap();
                git_in(dir, &["add", "config.py"]);
                git_in(dir, &["commit", "-q", "-m", "init"]);
                fs::write(dir.join("config.py"), format!("key = {secret}\n")).unwrap();
            }),
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();
    let st = srv.get(
        "/api/v1/workspace/status?fresh=1",
        &[("Authorization", &bearer)],
    );
    let rev = st.json()["rev"].as_u64().unwrap();

    let r = srv.get(
        &format!("/api/v1/workspace/diff?path=config.py&rev={rev}"),
        &[("Authorization", &bearer)],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let body = r.text();
    assert!(!body.contains(secret), "raw secret leaked in body: {body}");
    assert!(
        !body.contains("[REDACTED]"),
        "literal [REDACTED] must be replaced by presentation mark: {body}"
    );
    let j = r.json();
    assert_eq!(j["redacted"], true);
    let diff = j["diff"].as_str().expect("diff string");
    assert!(
        diff.contains("+key = ██ redacted"),
        "expected redacted line with leading '+': {diff:?}"
    );
}

fn init_clean_repo(dir: &Path) {
    git_in(dir, &["init", "-q"]);
    git_in(dir, &["config", "user.name", "Test"]);
    git_in(dir, &["config", "user.email", "test@example.com"]);
    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    git_in(dir, &["add", "a.txt"]);
    git_in(dir, &["commit", "-q", "-m", "init"]);
}

fn step_text(t: &str) -> Step {
    Step::Sse {
        events: vec![delta(t), FINISH_STOP.to_string()],
        done: true,
    }
}

fn step_tool(name: &str, args: serde_json::Value) -> Step {
    let chunk = serde_json::json!({
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "function": {
                        "name": name,
                        "arguments": args.to_string()
                    }
                }]
            },
            "finish_reason": null
        }]
    })
    .to_string();
    let finish = serde_json::json!({
        "choices": [{
            "index": 0,
            "delta": {},
            "finish_reason": "tool_calls"
        }]
    })
    .to_string();
    Step::Sse {
        events: vec![chunk, finish],
        done: true,
    }
}

fn post_cmd(srv: &ServeGuard, cmd: &str) {
    let body = format!("{{\"command\":{}}}", json_string(cmd));
    let r = srv.post(
        "/api/v1/command",
        &[
            ("Authorization", &srv.bearer()),
            ("Sec-Fetch-Site", "same-origin"),
        ],
        &body,
    );
    assert_eq!(r.status, 200, "command `{cmd}` failed: {}", r.text());
}

struct LiveSseHolder {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for LiveSseHolder {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Abre un cliente SSE `/api/v1/events` real y espera a recibir el primer frame `event: state`
/// para garantizar que `sse_clients >= 1` durante el test.
fn connect_chat_sse(srv: &ServeGuard) -> LiveSseHolder {
    use std::io::{BufRead, BufReader, Write};
    use std::time::{Duration, Instant};

    let mut stream = srv.connect();
    let req = build_request(
        "GET",
        "/api/v1/events",
        &[("Authorization", &srv.bearer())],
        None,
    );
    stream.write_all(req.as_bytes()).unwrap();
    stream.flush().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();

    let mut reader = BufReader::new(stream);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_state = false;
    while Instant::now() < deadline {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                if line.trim() == "event: state" {
                    saw_state = true;
                    break;
                }
            }
            Err(_) => {}
        }
    }
    assert!(saw_state, "SSE client did not receive initial state frame");

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_cl = std::sync::Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        while !stop_cl.load(std::sync::atomic::Ordering::Acquire) {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => {}
            }
        }
    });
    LiveSseHolder {
        stop,
        handle: Some(handle),
    }
}

fn wait_status(
    srv: &ServeGuard,
    within: std::time::Duration,
    mut pred: impl FnMut(&serde_json::Value) -> bool,
) -> serde_json::Value {
    use std::time::{Duration, Instant};
    let bearer = srv.bearer();
    let deadline = Instant::now() + within;
    let mut last = serde_json::Value::Null;
    while Instant::now() < deadline {
        let r = srv.get("/api/v1/workspace/status", &[("Authorization", &bearer)]);
        if r.status == 200 {
            last = r.json();
            if pred(&last) {
                return last;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    last
}

fn status_has_path(j: &serde_json::Value, path: &str) -> bool {
    j["files"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|f| f["path"] == path))
}

#[test]
fn status_updates_after_fs_write_without_fresh() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "notes.txt", "content": "hello from tool\n" }),
        ),
        step_text("done writing"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_trig_fswrite",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _sse = connect_chat_sse(&srv);

    let before = wait_status(&srv, Duration::from_secs(3), |j| j["available"] == true);
    let rev0 = before["rev"].as_u64().unwrap();
    assert_eq!(before["total"], 0);

    post_cmd(&srv, "write notes.txt");
    let after = wait_status(&srv, Duration::from_secs(5), |j| {
        j["rev"].as_u64().unwrap_or(0) > rev0 && status_has_path(j, "notes.txt")
    });
    assert!(
        status_has_path(&after, "notes.txt"),
        "expected notes.txt without fresh: {after}"
    );
}

#[test]
fn status_updates_after_shell_exec_that_writes_a_file() {
    use std::time::Duration;

    #[cfg(unix)]
    let cmd = "touch made.txt";
    #[cfg(windows)]
    let cmd = "echo hi > made.txt";

    let fake = FakeOpenAi::start(vec![
        step_tool("shell_exec", serde_json::json!({ "command": cmd })),
        step_text("created made.txt"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_trig_shell",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _sse = connect_chat_sse(&srv);

    let before = wait_status(&srv, Duration::from_secs(3), |j| j["available"] == true);
    let rev0 = before["rev"].as_u64().unwrap();

    post_cmd(&srv, "make file");
    let after = wait_status(&srv, Duration::from_secs(5), |j| {
        j["rev"].as_u64().unwrap_or(0) > rev0 && status_has_path(j, "made.txt")
    });
    assert!(
        status_has_path(&after, "made.txt"),
        "expected made.txt without fresh: {after}"
    );
}

#[test]
fn status_unchanged_for_read_only_tools_and_token_streaming() {
    use std::time::{Duration, Instant};

    let fake = FakeOpenAi::start(vec![
        step_tool("fs_read", serde_json::json!({ "path": "a.txt" })),
        Step::Sse {
            events: vec![
                delta("part1 "),
                delta("part2 "),
                delta("part3"),
                FINISH_STOP.to_string(),
            ],
            done: true,
        },
    ]);
    let srv = ServeGuard::start_with(
        "ws_trig_ro",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _sse = connect_chat_sse(&srv);

    let before = wait_status(&srv, Duration::from_secs(3), |j| j["available"] == true);
    let rev0 = before["rev"].as_u64().unwrap();

    post_cmd(&srv, "read a.txt");
    // Esperar a que el agente termine su respuesta.
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        let st = srv
            .get("/api/v1/state", &[("Authorization", &srv.bearer())])
            .json();
        let done = st["agents"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|a| a["memory"].as_array())
            .is_some_and(|m| {
                m.iter().any(|e| {
                    e["kind"] == "say" && e["text"].as_str().unwrap_or("").contains("part3")
                })
            });
        if done {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }

    let after = srv
        .get(
            "/api/v1/workspace/status",
            &[("Authorization", &srv.bearer())],
        )
        .json();
    assert_eq!(after["rev"].as_u64().unwrap(), rev0);
    assert_eq!(after["total"], 0);
}

#[test]
fn status_updates_after_external_edit_on_next_tick() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![step_text("acknowledged")]);
    let srv = ServeGuard::start_with(
        "ws_trig_ext",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _sse = connect_chat_sse(&srv);

    let before = wait_status(&srv, Duration::from_secs(3), |j| j["available"] == true);
    let rev0 = before["rev"].as_u64().unwrap();
    assert_eq!(before["total"], 0);

    // Edición externa fuera del agente.
    fs::write(srv.ws.ws.join("external.txt"), "edited outside\n").unwrap();

    // Un prompt hace avanzar ticks y el trigger `Tick` detecta el cambio sin `fresh`.
    post_cmd(&srv, "hello");
    let after = wait_status(&srv, Duration::from_secs(6), |j| {
        j["rev"].as_u64().unwrap_or(0) > rev0 && status_has_path(j, "external.txt")
    });
    assert!(
        status_has_path(&after, "external.txt"),
        "expected external.txt on next tick without fresh: {after}"
    );
}

#[test]
fn status_updates_after_rewind() {
    use std::time::{Duration, Instant};

    let pack_dir = std::env::temp_dir().join(format!("onyx_ws_rewind_pack_{}", std::process::id()));
    let _ = fs::remove_dir_all(&pack_dir);
    fs::create_dir_all(&pack_dir).unwrap();
    let pack_path = pack_dir.join("session.onyxpack");

    let fake = FakeOpenAi::start(vec![
        step_text("ready"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "notes.txt", "content": "to be rewound\n" }),
        ),
        step_text("wrote notes"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_trig_rewind",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &[
                "--snapshot-dir",
                pack_path.to_str().unwrap(),
                "--auto-approve",
                "--sandbox",
                "off",
            ],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _sse = connect_chat_sse(&srv);

    let _initial = wait_status(&srv, Duration::from_secs(3), |j| j["available"] == true);

    let wait_say = |needle: &str| {
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            let st = srv
                .get("/api/v1/state", &[("Authorization", &srv.bearer())])
                .json();
            let done = st["agents"]
                .as_array()
                .and_then(|a| a.first())
                .is_some_and(|a| {
                    a["state"] == "done"
                        && a["memory"].as_array().is_some_and(|m| {
                            m.iter().any(|e| {
                                e["kind"] == "say"
                                    && e["text"].as_str().unwrap_or("").contains(needle)
                            })
                        })
                });
            if done {
                return st;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        panic!("timed out waiting for say `{needle}`");
    };

    post_cmd(&srv, "turn 1");
    let state_before_write = wait_say("ready");
    let tick_before_write = state_before_write["tick"].as_u64().unwrap();

    post_cmd(&srv, "write notes");
    let _ = wait_say("wrote notes");

    let after_write = wait_status(&srv, Duration::from_secs(5), |j| {
        status_has_path(j, "notes.txt")
    });
    assert!(status_has_path(&after_write, "notes.txt"));

    let rev_before_rewind = after_write["rev"].as_u64().unwrap();
    post_cmd(&srv, &format!("/rewind {tick_before_write}"));

    let after_rewind = wait_status(&srv, Duration::from_secs(5), |j| {
        j["rev"].as_u64().unwrap_or(0) > rev_before_rewind && !status_has_path(j, "notes.txt")
    });
    assert!(
        !status_has_path(&after_rewind, "notes.txt"),
        "expected notes.txt removed after rewind without fresh: {after_rewind}"
    );
    let _ = fs::remove_dir_all(&pack_dir);
}

struct SseClient {
    rx: std::sync::mpsc::Receiver<(String, String)>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for SseClient {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl SseClient {
    fn open(srv: &ServeGuard, path: &str) -> Self {
        use std::io::{BufRead, BufReader, Write};
        use std::time::Duration;

        let mut stream = srv.connect();
        let req = build_request("GET", path, &[("Authorization", &srv.bearer())], None);
        stream.write_all(req.as_bytes()).unwrap();
        stream.flush().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();

        let mut reader = BufReader::new(stream);
        let mut status = String::new();
        loop {
            match reader.read_line(&mut status) {
                Ok(0) => panic!("EOF reading SSE status for {path}"),
                Ok(_) => break,
                Err(_) => {}
            }
        }
        assert!(status.contains("200"), "SSE {path} status: {status}");
        loop {
            let mut h = String::new();
            match reader.read_line(&mut h) {
                Ok(0) => break,
                Ok(_) if h == "\r\n" || h == "\n" => break,
                Ok(_) => {}
                Err(_) => {}
            }
        }

        let (tx, rx) = std::sync::mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_cl = std::sync::Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut event_name = String::new();
            let mut data_lines: Vec<String> = Vec::new();
            while !stop_cl.load(std::sync::atomic::Ordering::Acquire) {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                        if trimmed.is_empty() {
                            if !event_name.is_empty() || !data_lines.is_empty() {
                                let ev = std::mem::take(&mut event_name);
                                let data = std::mem::take(&mut data_lines).join("\n");
                                if tx.send((ev, data)).is_err() {
                                    break;
                                }
                            }
                        } else if let Some(rest) = trimmed.strip_prefix("event:") {
                            event_name = rest.trim().to_string();
                        } else if let Some(rest) = trimmed.strip_prefix("data:") {
                            data_lines.push(rest.trim_start().to_string());
                        }
                    }
                    Err(_) => {}
                }
            }
        });

        Self {
            rx,
            stop,
            handle: Some(handle),
        }
    }

    fn next_matching(
        &self,
        timeout: std::time::Duration,
        mut pred: impl FnMut(&str, &str) -> bool,
    ) -> Option<(String, String)> {
        use std::time::Instant;
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(rem) {
                Ok((ev, data)) => {
                    if pred(&ev, &data) {
                        return Some((ev, data));
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        None
    }

    fn next_workspace_matching(
        &self,
        timeout: std::time::Duration,
        mut pred: impl FnMut(&serde_json::Value) -> bool,
    ) -> Option<serde_json::Value> {
        self.next_matching(timeout, |ev, data| {
            if ev != "workspace" {
                return false;
            }
            serde_json::from_str::<serde_json::Value>(data)
                .ok()
                .is_some_and(|v| pred(&v))
        })
        .map(|(_, data)| serde_json::from_str(&data).unwrap())
    }

    fn collect_for(&self, dur: std::time::Duration) -> Vec<(String, String)> {
        use std::time::Instant;
        let deadline = Instant::now() + dur;
        let mut out = Vec::new();
        while Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(rem) {
                Ok(frame) => out.push(frame),
                Err(_) => break,
            }
        }
        out
    }
}

fn wait_agent_say(srv: &ServeGuard, needle: &str) -> serde_json::Value {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        let st = srv
            .get("/api/v1/state", &[("Authorization", &srv.bearer())])
            .json();
        let done = st["agents"]
            .as_array()
            .and_then(|a| a.first())
            .is_some_and(|a| {
                a["state"] == "done"
                    && a["memory"].as_array().is_some_and(|m| {
                        m.iter().any(|e| {
                            e["kind"] == "say" && e["text"].as_str().unwrap_or("").contains(needle)
                        })
                    })
            });
        if done {
            return st;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    panic!("timed out waiting for agent say `{needle}`");
}

#[test]
fn sse_emits_workspace_event_on_connect() {
    use std::time::Duration;

    let srv = ServeGuard::start_with(
        "ws_sse_connect",
        ServeOpts {
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");

    let first_state = sse.next_matching(Duration::from_secs(3), |ev, _| ev == "state");
    assert!(first_state.is_some(), "expected initial state event");

    let ws = sse
        .next_workspace_matching(Duration::from_secs(4), |v| {
            v["rev"].as_u64().unwrap_or(0) >= 1
        })
        .expect("expected initial workspace event after connect");
    assert_eq!(ws["schema"], "onyx.web.workspace.v1");
    assert_eq!(ws["available"], true);
    assert_eq!(ws["boot"].as_str().unwrap().len(), 16);
    assert_eq!(ws["summary"]["files"], 0);
}

#[test]
fn sse_emits_workspace_event_after_fs_write_within_2s() {
    use std::time::{Duration, Instant};

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "notes.txt", "content": "one\ntwo\n" }),
        ),
        step_text("wrote notes"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_fswrite",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    let t0 = Instant::now();
    post_cmd(&srv, "write notes.txt");
    let updated = sse
        .next_workspace_matching(Duration::from_secs(3), |v| {
            v["rev"].as_u64().unwrap_or(0) > rev0 && v["summary"]["files"].as_u64() == Some(1)
        })
        .expect("expected workspace SSE event after fs_write");
    assert!(
        t0.elapsed() < Duration::from_secs(3),
        "workspace event took too long: {:?}",
        t0.elapsed()
    );
    assert_eq!(updated["summary"]["added"], 2);
    assert_eq!(updated["summary"]["removed"], 0);
}

#[test]
fn sse_emits_workspace_event_after_shell_exec_that_writes_a_file() {
    use std::time::Duration;

    #[cfg(unix)]
    let cmd = "touch made.txt";
    #[cfg(windows)]
    let cmd = "echo hi > made.txt";

    let fake = FakeOpenAi::start(vec![
        step_tool("shell_exec", serde_json::json!({ "command": cmd })),
        step_text("made it"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_shell",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    post_cmd(&srv, "run shell");
    let updated = sse
        .next_workspace_matching(Duration::from_secs(4), |v| {
            v["rev"].as_u64().unwrap_or(0) > rev0 && v["summary"]["files"].as_u64() == Some(1)
        })
        .expect("expected workspace SSE event after shell_exec write");
    assert_eq!(updated["summary"]["files"], 1);
}

#[test]
fn sse_does_not_emit_workspace_event_for_read_only_tools_or_token_streaming() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool("fs_read", serde_json::json!({ "path": "a.txt" })),
        Step::Sse {
            events: vec![
                delta("tok1 "),
                delta("tok2 "),
                delta("tok3"),
                FINISH_STOP.to_string(),
            ],
            done: true,
        },
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_ro",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let _initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");

    post_cmd(&srv, "read a.txt");
    let _ = wait_agent_say(&srv, "tok3");

    let frames = sse.collect_for(Duration::from_millis(600));
    let ws_frames: Vec<_> = frames.iter().filter(|(ev, _)| ev == "workspace").collect();
    assert!(
        ws_frames.is_empty(),
        "read-only tool + streaming must not emit workspace events: {ws_frames:?}"
    );
}

#[test]
fn sse_emits_workspace_event_after_external_edit_on_next_tick() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![step_text("ack")]);
    let srv = ServeGuard::start_with(
        "ws_sse_ext",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    fs::write(srv.ws.ws.join("ext.txt"), "outside\n").unwrap();
    post_cmd(&srv, "ping");

    let updated = sse
        .next_workspace_matching(Duration::from_secs(5), |v| {
            v["rev"].as_u64().unwrap_or(0) > rev0 && v["summary"]["files"].as_u64() == Some(1)
        })
        .expect("expected workspace SSE event on next tick after external edit");
    assert_eq!(updated["summary"]["files"], 1);
}

#[test]
fn sse_emits_workspace_event_after_rewind_and_truncates_history() {
    use std::time::Duration;

    let pack_dir =
        std::env::temp_dir().join(format!("onyx_ws_sse_rewind_pack_{}", std::process::id()));
    let _ = fs::remove_dir_all(&pack_dir);
    fs::create_dir_all(&pack_dir).unwrap();
    let pack_path = pack_dir.join("session.onyxpack");

    let fake = FakeOpenAi::start(vec![
        step_text("ready"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "notes.txt", "content": "rewound\n" }),
        ),
        step_text("wrote notes"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_rewind",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &[
                "--snapshot-dir",
                pack_path.to_str().unwrap(),
                "--auto-approve",
                "--sandbox",
                "off",
            ],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let _initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");

    post_cmd(&srv, "turn 1");
    let st_before = wait_agent_say(&srv, "ready");
    let tick_before = st_before["tick"].as_u64().unwrap();

    post_cmd(&srv, "write notes");
    let _ = wait_agent_say(&srv, "wrote notes");
    let after_write = sse
        .next_workspace_matching(Duration::from_secs(4), |v| {
            v["summary"]["files"].as_u64() == Some(1)
        })
        .expect("workspace event after write");
    let write_rev = after_write["rev"].as_u64().unwrap();

    post_cmd(&srv, &format!("/rewind {tick_before}"));
    let after_rewind = sse
        .next_workspace_matching(Duration::from_secs(5), |v| {
            v["cause"] == "rewind"
                || (v["rev"].as_u64().unwrap_or(0) > write_rev && v["summary"]["files"] == 0)
        })
        .expect("workspace event after rewind");
    assert_eq!(after_rewind["summary"]["files"], 0);
    let hist = after_rewind["history"].as_array().unwrap();
    assert!(
        hist.iter()
            .all(|e| e["tick"].as_u64().unwrap() <= tick_before),
        "history must drop entries with tick > {tick_before}: {hist:?}"
    );
    let _ = fs::remove_dir_all(&pack_dir);
}

#[test]
fn sse_workspace_event_has_no_paths_or_content() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({
                "path": "zebra-canary-5512.txt",
                "content": "CONTENT-CANARY\n"
            }),
        ),
        step_text("done"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_nopath",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    post_cmd(&srv, "write canary");
    let (_, raw_data) = sse
        .next_matching(Duration::from_secs(4), |ev, data| {
            ev == "workspace"
                && serde_json::from_str::<serde_json::Value>(data)
                    .ok()
                    .is_some_and(|v| v["rev"].as_u64().unwrap_or(0) > rev0)
        })
        .expect("expected workspace event");
    assert!(!raw_data.contains("zebra-canary-5512"));
    assert!(!raw_data.contains("CONTENT-CANARY"));
}

#[test]
fn sse_workspace_rev_compares_with_boot_after_restart() {
    use std::time::Duration;

    let srv1 = ServeGuard::start_with(
        "ws_sse_boot1",
        ServeOpts {
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse1 = SseClient::open(&srv1, "/api/v1/events");
    let ev1 = sse1
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("first boot event");
    let boot1 = ev1["boot"].as_str().unwrap().to_string();
    drop(sse1);
    drop(srv1);

    let srv2 = ServeGuard::start_with(
        "ws_sse_boot2",
        ServeOpts {
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse2 = SseClient::open(&srv2, "/api/v1/events");
    let ev2 = sse2
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("second boot event");
    let boot2 = ev2["boot"].as_str().unwrap().to_string();

    assert_ne!(boot1, boot2);
    assert_eq!(ev2["rev"], 1);
}

#[test]
fn history_anchor_tick_places_block_after_tool_observation() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "anchored.txt", "content": "anchor\n" }),
        ),
        step_text("anchored"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_anchor",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    post_cmd(&srv, "write anchored.txt");
    let st = wait_agent_say(&srv, "anchored");
    let updated = sse
        .next_workspace_matching(Duration::from_secs(4), |v| {
            v["rev"].as_u64().unwrap_or(0) > rev0
        })
        .expect("workspace event after fs_write");

    let obs_tick = st["agents"][0]["memory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "observe")
        .and_then(|e| e["tick"].as_u64())
        .expect("observe memory entry with tick");

    let hist = updated["history"].as_array().unwrap();
    let tool_entry = hist
        .iter()
        .find(|e| e["cause"] == "tool")
        .expect("tool history entry");
    let entry_tick = tool_entry["tick"].as_u64().unwrap();
    let anchor_tick = tool_entry["anchor_tick"].as_u64().unwrap();
    assert_eq!(anchor_tick, entry_tick + 1);
    assert!(
        anchor_tick >= obs_tick,
        "anchor_tick ({anchor_tick}) must place block at/after tool observation tick ({obs_tick}); history={hist:?}"
    );
}

#[test]
fn sse_emits_workspace_event_after_det_shell_write() {
    use std::time::Duration;

    #[cfg(unix)]
    let det_cmd = "! touch det_created.txt";
    #[cfg(windows)]
    let det_cmd = "! echo hi > det_created.txt";

    let srv = ServeGuard::start_with(
        "ws_sse_detshell",
        ServeOpts {
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    let initial = sse
        .next_workspace_matching(Duration::from_secs(4), |_| true)
        .expect("initial workspace event");
    let rev0 = initial["rev"].as_u64().unwrap();

    post_cmd(&srv, det_cmd);
    let updated = sse
        .next_workspace_matching(Duration::from_secs(5), |v| {
            v["rev"].as_u64().unwrap_or(0) > rev0 && v["summary"]["files"].as_u64() == Some(1)
        })
        .expect("expected workspace SSE event after ! det-shell write");
    assert_eq!(updated["summary"]["files"], 1);
}

#[test]
fn chat_stream_event_names_allowlist() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "allowlist.txt", "content": "ok\n" }),
        ),
        step_text("done allowlist"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_sse_allowlist",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let sse = SseClient::open(&srv, "/api/v1/events");
    post_cmd(&srv, "write allowlist");
    let _ = wait_agent_say(&srv, "done allowlist");

    let frames = sse.collect_for(Duration::from_millis(800));
    assert!(!frames.is_empty());
    for (ev, _) in &frames {
        assert!(
            matches!(ev.as_str(), "state" | "stream" | "ping" | "workspace"),
            "unexpected chat SSE event name: `{ev}`"
        );
    }
}

#[test]
fn graph_sse_does_not_carry_workspace_events() {
    use std::time::Duration;

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "graph_iso.txt", "content": "x\n" }),
        ),
        step_text("done graph"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_graph_no_ws",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );
    let _chat_sse = SseClient::open(&srv, "/api/v1/events");
    let graph_sse = SseClient::open(&srv, "/api/v1/graph/events");

    post_cmd(&srv, "write graph_iso");
    let _ = wait_agent_say(&srv, "done graph");

    let frames = graph_sse.collect_for(Duration::from_millis(800));
    assert!(
        frames.iter().all(|(ev, _)| ev != "workspace"),
        "graph SSE must never carry `event: workspace`: {frames:?}"
    );
}

// ---------------------------------------------------------------------------
// Past-tick workspace views (`add-workspace-tick-view`)
// ---------------------------------------------------------------------------

#[test]
fn tick_view_matches_state_before_first_later_edit() {
    // Turn 1 writes a.txt = "v1\n"; Turn 2 overwrites a.txt = "v2\n" (recording checkpoint of v1!).
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "a.txt", "content": "v1\n" }),
        ),
        step_text("turn1 done"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "a.txt", "content": "v2\nsecond\n" }),
        ),
        step_text("turn2 done"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_before_edit",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "write v1");
    let _ = wait_agent_say(&srv, "turn1 done");
    let st1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let tick_after_turn1 = st1["tick"].as_u64().expect("tick after turn 1");

    post_cmd(&srv, "write v2");
    let _ = wait_agent_say(&srv, "turn2 done");

    // Querying ?tick=<tick_after_turn1> resolves to Turn 2's checkpoint (state BEFORE v2 write -> v1!).
    let r = srv.get(
        &format!("/api/v1/workspace/status?tick={tick_after_turn1}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["available"], true, "{j}");
    assert_eq!(j["view"]["kind"], "tick", "{j}");
    assert_eq!(j["view"]["tick"], tick_after_turn1, "{j}");
    assert_eq!(j["view"]["source"], "checkpoint", "{j}");
    assert_eq!(j["view"]["approx"], false, "{j}");
    let resolved_tick = j["view"]["resolved_tick"].as_u64().unwrap();
    assert!(resolved_tick > tick_after_turn1, "{j}");

    let files = j["files"].as_array().unwrap();
    let a = files
        .iter()
        .find(|f| f["path"] == "a.txt")
        .expect("a.txt must appear in tick view");
    assert!(a["size"].is_null(), "tick view row size must be null: {a}");
    assert_eq!(a["added"], 1, "before v2, a.txt had 1 line: {a}");

    // Diff at that past tick must show +v1, NOT +v2.
    let dr = srv.get(
        &format!("/api/v1/workspace/diff?path=a.txt&tick={tick_after_turn1}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(dr.status, 200, "{}", dr.text());
    let dj = dr.json();
    assert_eq!(dj["view"]["kind"], "tick", "{dj}");
    let diff = dj["diff"].as_str().unwrap_or("");
    assert!(diff.contains("+v1"), "expected +v1 in tick diff: {diff}");
    assert!(
        !diff.contains("+v2"),
        "tick diff must not contain later v2 edit: {diff}"
    );
}

#[test]
fn tick_view_without_checkpoint_is_unavailable_not_guessed() {
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "only.txt", "content": "one\n" }),
        ),
        step_text("written once"),
        step_text("just chatting no write"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_no_ckpt",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "first write");
    let _ = wait_agent_say(&srv, "written once");
    let st1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let tick_after_write = st1["tick"].as_u64().unwrap();

    // Advance present tick with a read-only turn (no checkpoint recorded after tick_after_write).
    post_cmd(&srv, "say hello");
    let _ = wait_agent_say(&srv, "just chatting no write");
    let st2 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let present = st2["tick"].as_u64().unwrap();
    assert!(present > tick_after_write);

    // Past tick with no later checkpoint -> available: false, reason: no_checkpoint.
    let r = srv.get(
        &format!("/api/v1/workspace/status?tick={tick_after_write}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["available"], false, "{j}");
    assert_eq!(j["reason"], "no_checkpoint", "{j}");

    // Present tick (>= present, no later checkpoint) -> serves live view!
    let r_live = srv.get(
        &format!("/api/v1/workspace/status?tick={present}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r_live.status, 200, "{}", r_live.text());
    let j_live = r_live.json();
    assert_eq!(j_live["view"]["kind"], "live", "{j_live}");
    assert_eq!(j_live["available"], true, "{j_live}");
}

#[test]
fn tick_view_rejects_non_numeric_tick() {
    let srv = ServeGuard::start_with(
        "ws_tick_bad",
        ServeOpts {
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    for bad in [
        "abc",
        "-1",
        "",
        "1.5",
        "0123456789abcdef0123456789abcdef01234567",
    ] {
        let r = srv.get(
            &format!("/api/v1/workspace/status?tick={bad}"),
            &[("Authorization", &srv.bearer())],
        );
        assert_eq!(r.status, 400, "tick={bad}: {}", r.text());
        assert_eq!(r.json()["error"], "bad_tick", "tick={bad}");

        let rd = srv.get(
            &format!("/api/v1/workspace/diff?path=a.txt&tick={bad}"),
            &[("Authorization", &srv.bearer())],
        );
        assert_eq!(rd.status, 400, "diff tick={bad}: {}", rd.text());
        assert_eq!(rd.json()["error"], "bad_tick", "diff tick={bad}");
    }
}

#[test]
fn tick_view_never_uses_client_supplied_sha() {
    let client_sha = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef";

    #[cfg(unix)]
    let (log_path, path_env_override) = {
        use std::os::unix::fs::PermissionsExt;
        let real_git_out = Command::new("which")
            .arg("git")
            .output()
            .expect("which git");
        assert!(real_git_out.status.success());
        let real_git = String::from_utf8_lossy(&real_git_out.stdout)
            .trim()
            .to_string();

        let dir = std::env::temp_dir().join(format!("onyx_fake_git_log_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let log_file = dir.join("git_args.log");
        let wrapper = dir.join("git");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{}\"\nexec \"{}\" \"$@\"\n",
            log_file.display(),
            real_git
        );
        fs::write(&wrapper, script).unwrap();
        let mut perms = fs::metadata(&wrapper).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&wrapper, perms).unwrap();

        let orig_path = std::env::var("PATH").unwrap_or_default();
        let combined = format!("{}:{orig_path}", dir.display());
        (Some((dir, log_file)), Some(combined))
    };

    #[cfg(not(unix))]
    let (log_path, path_env_override): (
        Option<(std::path::PathBuf, std::path::PathBuf)>,
        Option<String>,
    ) = (None, None);

    let extra_env_owned: Vec<(&str, &str)> = match path_env_override.as_deref() {
        Some(p) => vec![("PATH", p)],
        None => vec![],
    };

    let srv = ServeGuard::start_with(
        "ws_tick_no_client_sha",
        ServeOpts {
            extra_env: &extra_env_owned,
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    // 1. Passing 40-hex SHA as tick -> 400 bad_tick.
    let r1 = srv.get(
        &format!("/api/v1/workspace/status?tick={client_sha}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r1.status, 400, "{}", r1.text());
    assert_eq!(r1.json()["error"], "bad_tick");

    // 2. Passing numeric tick with extra &tree=<sha>&base=<sha> -> extra params ignored, never reach git.
    let r2 = srv.get(
        &format!("/api/v1/workspace/status?tick=0&tree={client_sha}&base={client_sha}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r2.status, 200, "{}", r2.text());

    if let Some((dir, log_file)) = log_path {
        let logged = fs::read_to_string(&log_file).unwrap_or_default();
        assert!(
            !logged.contains(client_sha),
            "client-supplied SHA reached git argv! log:\n{logged}"
        );
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn tick_view_in_repo_subdirectory_does_not_report_outside_files_as_deleted() {
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "inside.txt", "content": "v1\n" }),
        ),
        step_text("sub turn1"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "inside.txt", "content": "v2\n" }),
        ),
        step_text("sub turn2"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_subdir",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            workspace_subdir: Some("sub"),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&|root| {
                git_in(root, &["init", "-q"]);
                git_in(root, &["config", "user.name", "Test"]);
                git_in(root, &["config", "user.email", "test@example.com"]);
                fs::create_dir_all(root.join("sub")).unwrap();
                fs::create_dir_all(root.join("other")).unwrap();
                fs::write(root.join("other/outside.txt"), "keep me\n").unwrap();
                fs::write(root.join("sub/base.txt"), "base\n").unwrap();
                git_in(root, &["add", "other/outside.txt", "sub/base.txt"]);
                git_in(root, &["commit", "-q", "-m", "init"]);
            }),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "write inside v1");
    let _ = wait_agent_say(&srv, "sub turn1");
    let tick1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json()["tick"]
        .as_u64()
        .unwrap();

    post_cmd(&srv, "write inside v2");
    let _ = wait_agent_say(&srv, "sub turn2");

    let r = srv.get(
        &format!("/api/v1/workspace/status?tick={tick1}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["available"], true, "{j}");
    assert_eq!(j["view"]["kind"], "tick", "{j}");
    let paths: Vec<_> = j["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        vec!["inside.txt"],
        "files outside workspace subdir must not appear as deleted: {j}"
    );
}

#[test]
fn tick_view_uses_checkpoint_head_not_current_head() {
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "hist.txt", "content": "before_commit\n" }),
        ),
        step_text("hist turn1"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "hist.txt", "content": "after_second_write\n" }),
        ),
        step_text("hist turn2"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_ckpt_head",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "write hist 1");
    let _ = wait_agent_say(&srv, "hist turn1");
    let tick1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json()["tick"]
        .as_u64()
        .unwrap();

    post_cmd(&srv, "write hist 2");
    let _ = wait_agent_say(&srv, "hist turn2");

    // Now commit everything so live HEAD matches hist.txt (live view becomes clean!).
    git_in(&srv.ws.ws, &["add", "hist.txt"]);
    git_in(&srv.ws.ws, &["commit", "-q", "-m", "commit hist"]);

    let live = srv
        .get(
            "/api/v1/workspace/status?fresh=1",
            &[("Authorization", &srv.bearer())],
        )
        .json();
    assert_eq!(live["total"], 0, "live view should be clean after commit");

    // Past-tick view STILL compares against the checkpoint's recorded HEAD -> hist.txt still shown!
    let past = srv
        .get(
            &format!("/api/v1/workspace/status?tick={tick1}"),
            &[("Authorization", &srv.bearer())],
        )
        .json();
    assert_eq!(past["available"], true, "{past}");
    assert_eq!(past["view"]["kind"], "tick", "{past}");
    assert_eq!(past["base"], "HEAD", "{past}");
    let paths: Vec<_> = past["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert!(
        paths.contains(&"hist.txt"),
        "past tick view must use checkpoint HEAD, not current HEAD: {past}"
    );
}

#[test]
fn tick_diff_404_for_path_not_in_that_view() {
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "a.txt", "content": "a1\n" }),
        ),
        step_text("a written"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "b.txt", "content": "b1\n" }),
        ),
        step_text("b written"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_diff_404",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "write a");
    let _ = wait_agent_say(&srv, "a written");
    let tick_after_a = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json()["tick"]
        .as_u64()
        .unwrap();

    // Turn 2 checkpoints state BEFORE b.txt is written -> b.txt is NOT in tick_after_a view!
    post_cmd(&srv, "write b");
    let _ = wait_agent_say(&srv, "b written");

    let r_a = srv.get(
        &format!("/api/v1/workspace/diff?path=a.txt&tick={tick_after_a}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(
        r_a.status,
        200,
        "a.txt must be in tick view: {}",
        r_a.text()
    );

    let r_b = srv.get(
        &format!("/api/v1/workspace/diff?path=b.txt&tick={tick_after_a}"),
        &[("Authorization", &srv.bearer())],
    );
    assert_eq!(
        r_b.status,
        404,
        "b.txt was created only after checkpoint: {}",
        r_b.text()
    );
    assert_eq!(r_b.json()["error"], "not_changed");
}

#[test]
fn tick_view_ids_are_stable() {
    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "stable.txt", "content": "s1\n" }),
        ),
        step_text("s1 done"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "stable.txt", "content": "s2\n" }),
        ),
        step_text("s2 done"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_tick_stable_ids",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "write s1");
    let _ = wait_agent_say(&srv, "s1 done");
    let tick1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json()["tick"]
        .as_u64()
        .unwrap();

    post_cmd(&srv, "write s2");
    let _ = wait_agent_say(&srv, "s2 done");

    let r1 = srv
        .get(
            &format!("/api/v1/workspace/status?tick={tick1}"),
            &[("Authorization", &srv.bearer())],
        )
        .json();
    let r2 = srv
        .get(
            &format!("/api/v1/workspace/status?tick={tick1}"),
            &[("Authorization", &srv.bearer())],
        )
        .json();

    assert_eq!(r1["available"], true);
    assert_eq!(r1["view_id"], r2["view_id"]);
    let boot = r1["boot"].as_str().unwrap();
    let view_id = r1["view_id"].as_str().unwrap();
    assert!(
        view_id.starts_with(&format!("tick:{boot}:"))
            && view_id.len() == format!("tick:{boot}:").len() + 16,
        "unexpected view_id format: {view_id}"
    );
    assert_eq!(r1["files"], r2["files"]);
    for f in r1["files"].as_array().unwrap() {
        assert!(f["size"].is_null(), "size must be null in tick view: {f}");
        assert_eq!(f["fp"].as_str().unwrap().len(), 16);
    }
}

// ---------------------------------------------------------------------------
// `last_run` in `onyx.web.state.v1` (`add-last-run-state`)
// ---------------------------------------------------------------------------

fn post_scrub(srv: &ServeGuard, body: &serde_json::Value) -> serde_json::Value {
    let raw = body.to_string();
    let r = srv.post(
        "/api/v1/time/scrub",
        &[
            ("Authorization", &srv.bearer()),
            ("Sec-Fetch-Site", "same-origin"),
        ],
        &raw,
    );
    assert_eq!(r.status, 200, "scrub failed: {}", r.text());
    r.json()
}

#[test]
fn last_run_after_rewind_before_the_run_is_null() {
    use std::time::{Duration, Instant};

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "before_run.txt", "content": "init\n" }),
        ),
        step_text("turn1 ready"),
        step_tool(
            "shell_exec",
            serde_json::json!({ "command": "echo run_before_rewind" }),
        ),
        step_text("turn2 ran shell"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_lastrun_rewind_before",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &[
                "--auto-approve",
                "--sandbox",
                "off",
                "--snapshot-dir",
                ".snaps_lr_before",
                "--snapshot-every",
                "1",
            ],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "turn1 write");
    let _ = wait_agent_say(&srv, "turn1 ready");
    let st1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let tick_before_run = st1["tick"].as_u64().unwrap();
    assert!(st1["last_run"].is_null(), "no run yet: {st1}");

    post_cmd(&srv, "turn2 shell");
    let _ = wait_agent_say(&srv, "turn2 ran shell");
    let st2 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    assert_eq!(st2["last_run"]["source"], "shell", "{st2}");
    assert_eq!(st2["last_run"]["state"], "pass", "{st2}");
    assert_eq!(
        st2["last_run"]["command"], "echo run_before_rewind",
        "{st2}"
    );

    post_cmd(&srv, &format!("/rewind {tick_before_run}"));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let st = srv
            .get("/api/v1/state", &[("Authorization", &srv.bearer())])
            .json();
        let rewound = st["vault_label"]
            .as_str()
            .is_some_and(|l| l.contains(".fork-t"));
        if rewound {
            assert!(
                st["last_run"].is_null(),
                "expected last_run to become null after rewind before run; got: {st}"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for rewind; got: {st}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn last_run_after_rewind_after_the_run_is_kept() {
    use std::time::{Duration, Instant};

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "shell_exec",
            serde_json::json!({ "command": "echo keep_this_run" }),
        ),
        step_text("turn1 shell done"),
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "later.txt", "content": "later\n" }),
        ),
        step_text("turn2 later write"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_lastrun_rewind_after",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &[
                "--auto-approve",
                "--sandbox",
                "off",
                "--snapshot-dir",
                ".snaps_lr_after",
                "--snapshot-every",
                "1",
            ],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "turn1 shell");
    let _ = wait_agent_say(&srv, "turn1 shell done");
    let st1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let tick_after_run = st1["tick"].as_u64().unwrap();
    assert_eq!(st1["last_run"]["command"], "echo keep_this_run", "{st1}");

    post_cmd(&srv, "turn2 write");
    let _ = wait_agent_say(&srv, "turn2 later write");

    post_cmd(&srv, &format!("/rewind {tick_after_run}"));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let st = srv
            .get("/api/v1/state", &[("Authorization", &srv.bearer())])
            .json();
        let rewound = st["vault_label"]
            .as_str()
            .is_some_and(|l| l.contains(".fork-t"));
        if rewound {
            assert_eq!(
                st["last_run"]["command"], "echo keep_this_run",
                "last_run must be kept after rewind to after the run: {st}"
            );
            assert_eq!(st["last_run"]["state"], "pass", "{st}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for rewind; last state: {st}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn last_run_in_frozen_scrub_follows_cursor() {
    use std::time::{Duration, Instant};

    let fake = FakeOpenAi::start(vec![
        step_tool(
            "shell_exec",
            serde_json::json!({ "command": "echo first_run" }),
        ),
        step_text("run1 done"),
        step_tool(
            "shell_exec",
            serde_json::json!({ "command": "echo second_run" }),
        ),
        step_text("run2 done"),
    ]);
    let srv = ServeGuard::start_with(
        "ws_lastrun_scrub",
        ServeOpts {
            api_base: Some(&fake.base_url()),
            extra_args: &["--auto-approve", "--sandbox", "off"],
            prepare: Some(&init_clean_repo),
            ..ServeOpts::default()
        },
    );

    post_cmd(&srv, "first run");
    let _ = wait_agent_say(&srv, "run1 done");
    let st1 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    let tick_after_first = st1["tick"].as_u64().unwrap();
    let first_run_tick = st1["last_run"]["tick"].as_u64().unwrap();
    assert_eq!(st1["last_run"]["command"], "echo first_run", "{st1}");

    post_cmd(&srv, "second run");
    let _ = wait_agent_say(&srv, "run2 done");
    let st2 = srv
        .get("/api/v1/state", &[("Authorization", &srv.bearer())])
        .json();
    assert_eq!(st2["last_run"]["command"], "echo second_run", "{st2}");

    // Freeze & scrub cursor back to `tick_after_first` -> last_run must revert to `first_run`!
    let _ = post_scrub(
        &srv,
        &serde_json::json!({ "action": "scrub_to", "tick": tick_after_first }),
    );
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let st = srv
            .get("/api/v1/state", &[("Authorization", &srv.bearer())])
            .json();
        if st["time_debug"]["cursor_tick"].as_u64() == Some(tick_after_first)
            && st["last_run"]["command"] == "echo first_run"
        {
            assert_eq!(st["last_run"]["tick"].as_u64(), Some(first_run_tick));
            break;
        }
        assert!(
            Instant::now() < deadline,
            "expected last_run to follow frozen cursor to first_run; got: {st}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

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

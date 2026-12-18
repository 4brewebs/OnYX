//! Caja negra FIX-101 (`fix-checkpoint-restore-scope`):
//! - `/rewind` desde un workspace en subdirectorio no toca archivos fuera del prefijo (R-2).
//! - `/rewind` y `/undo` conservan intacto el staging area (`.git/index`) del usuario (R-11).

mod common;
mod common_web;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use common::{FINISH_STOP, FakeOpenAi, Step, delta, json_string};
use common_web::{ServeGuard, ServeOpts, TempWorkspace};

fn run_git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must execute");
    assert!(
        out.status.success(),
        "git {args:?} failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn init_git_repo(dir: &Path) {
    run_git(dir, &["init", "-q"]);
    run_git(dir, &["config", "user.name", "Test"]);
    run_git(dir, &["config", "user.email", "test@example.com"]);
    run_git(dir, &["config", "core.autocrlf", "false"]);
}

fn step_text(t: &str) -> Step {
    Step::Sse {
        events: vec![delta(t), FINISH_STOP.to_string()],
        done: true,
    }
}

fn step_fs_write(path: &str, content: &str) -> Step {
    let args = serde_json::json!({
        "path": path,
        "content": content,
    })
    .to_string();
    let chunk = serde_json::json!({
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "function": {
                        "name": "fs_write",
                        "arguments": args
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

fn post_command(srv: &ServeGuard, cmd: &str) {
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
    assert_eq!(r.json()["ok"], true, "command `{cmd}` not ok: {}", r.text());
}

fn get_state(srv: &ServeGuard) -> serde_json::Value {
    let r = srv.get("/api/v1/state", &[("Authorization", &srv.bearer())]);
    assert_eq!(r.status, 200, "GET /api/v1/state failed: {}", r.text());
    r.json()
}

fn root_state_and_says(srv: &ServeGuard) -> (String, Vec<String>) {
    let v = get_state(srv);
    let Some(agent) = v["agents"].as_array().and_then(|a| a.first()) else {
        return (String::new(), Vec::new());
    };
    let says = agent["memory"]
        .as_array()
        .map(|m| {
            m.iter()
                .filter(|e| e["kind"] == "say")
                .filter_map(|e| e["text"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (
        agent["state"].as_str().unwrap_or_default().to_string(),
        says,
    )
}

fn wait_for_done_say(srv: &ServeGuard, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (state, says) = root_state_and_says(srv);
        if state == "done" && says.last().map(String::as_str) == Some(expected) {
            return;
        }
        assert!(
            state != "failed",
            "agent failed waiting for `{expected}`: says={says:?}"
        );
        assert!(
            Instant::now() < deadline,
            "timed out waiting for done+`{expected}`; state={state} says={says:?}"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn rewind_from_subdir_keeps_files_outside_workspace() {
    let fake = FakeOpenAi::start(vec![
        step_text("ready"),
        step_fs_write("a.txt", "agent-edited-a\n"),
        step_text("wrote-a"),
    ]);
    let snaps = TempWorkspace::new("snaps_subdir");
    let pack = snaps.root.join("pack");
    let trust_file = snaps.home.join("trusted.toml");
    let api_base = fake.base_url();

    let srv = ServeGuard::start_with(
        "fix101_subdir",
        ServeOpts {
            api_base: Some(&api_base),
            workspace_subdir: Some("sub"),
            extra_args: &[
                "--snapshot-dir",
                pack.to_str().unwrap(),
                "--trust-workspace",
                "--sandbox",
                "off",
                "--auto-approve",
            ],
            extra_env: &[
                ("OPENAI_API_KEY", "test-key"),
                ("ONYX_TRUST_FILE", trust_file.to_str().unwrap()),
            ],
            prepare: Some(&|repo| {
                init_git_repo(repo);
                fs::create_dir_all(repo.join("sub")).unwrap();
                fs::create_dir_all(repo.join("other")).unwrap();
                fs::write(repo.join("sub/a.txt"), "original-a\n").unwrap();
                fs::write(repo.join("other/b.txt"), "original-b\n").unwrap();
                run_git(repo, &["add", "sub/a.txt", "other/b.txt"]);
                run_git(repo, &["commit", "-q", "-m", "init"]);
                // Uncommitted edit outside the workspace prefix.
                fs::write(repo.join("other/b.txt"), "uncommitted-edit-b\n").unwrap();
            }),
            ..ServeOpts::default()
        },
    );

    let repo = &srv.ws.ws;
    post_command(&srv, "turn 1");
    wait_for_done_say(&srv, "ready");
    let tick_before_write = get_state(&srv)["tick"].as_u64().unwrap();

    post_command(&srv, "write a.txt");
    wait_for_done_say(&srv, "wrote-a");
    assert_eq!(
        fs::read_to_string(repo.join("sub/a.txt")).unwrap(),
        "agent-edited-a\n"
    );

    post_command(&srv, &format!("/rewind {tick_before_write}"));
    let deadline = Instant::now() + Duration::from_secs(15);
    while root_state_and_says(&srv).1.iter().any(|s| s == "wrote-a") {
        assert!(Instant::now() < deadline, "rewind did not apply in time");
        thread::sleep(Duration::from_millis(50));
    }

    assert_eq!(
        fs::read_to_string(repo.join("sub/a.txt")).unwrap(),
        "original-a\n",
        "sub/a.txt must be restored to pre-write checkpoint"
    );
    assert!(
        repo.join("other/b.txt").exists(),
        "tracked file outside workspace prefix must NOT be deleted on /rewind"
    );
    assert_eq!(
        fs::read_to_string(repo.join("other/b.txt")).unwrap(),
        "uncommitted-edit-b\n",
        "uncommitted edit outside workspace prefix must remain intact after /rewind"
    );
}

#[test]
fn rewind_keeps_user_staged_changes() {
    let fake = FakeOpenAi::start(vec![
        step_text("ready"),
        step_fs_write("a.txt", "agent-edited-a\n"),
        step_text("wrote-a"),
    ]);
    let snaps = TempWorkspace::new("snaps_staged_rewind");
    let pack = snaps.root.join("pack");
    let trust_file = snaps.home.join("trusted.toml");
    let api_base = fake.base_url();

    let srv = ServeGuard::start_with(
        "fix101_staged_rewind",
        ServeOpts {
            api_base: Some(&api_base),
            extra_args: &[
                "--snapshot-dir",
                pack.to_str().unwrap(),
                "--trust-workspace",
                "--sandbox",
                "off",
                "--auto-approve",
            ],
            extra_env: &[
                ("OPENAI_API_KEY", "test-key"),
                ("ONYX_TRUST_FILE", trust_file.to_str().unwrap()),
            ],
            prepare: Some(&|repo| {
                init_git_repo(repo);
                fs::write(repo.join("a.txt"), "original-a\n").unwrap();
                run_git(repo, &["add", "a.txt"]);
                run_git(repo, &["commit", "-q", "-m", "init"]);
                // User stages notes.md before the agent writes.
                fs::write(repo.join("notes.md"), "user-staged-notes\n").unwrap();
                run_git(repo, &["add", "notes.md"]);
            }),
            ..ServeOpts::default()
        },
    );

    let repo = &srv.ws.ws;
    post_command(&srv, "turn 1");
    wait_for_done_say(&srv, "ready");
    let tick_before_write = get_state(&srv)["tick"].as_u64().unwrap();

    post_command(&srv, "write a.txt");
    wait_for_done_say(&srv, "wrote-a");
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "agent-edited-a\n"
    );

    post_command(&srv, &format!("/rewind {tick_before_write}"));
    let deadline = Instant::now() + Duration::from_secs(15);
    while root_state_and_says(&srv).1.iter().any(|s| s == "wrote-a") {
        assert!(Instant::now() < deadline, "rewind did not apply in time");
        thread::sleep(Duration::from_millis(50));
    }

    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "original-a\n",
        "a.txt must be restored on /rewind"
    );
    let staged = run_git(repo, &["diff", "--cached", "--name-only"]);
    assert!(
        staged.lines().any(|l| l.trim() == "notes.md"),
        "user staged notes.md must survive /rewind; git diff --cached --name-only = {staged:?}"
    );
}

#[test]
fn undo_keeps_user_staged_changes() {
    let fake = FakeOpenAi::start(vec![
        step_fs_write("a.txt", "agent-edited-a\n"),
        step_text("wrote-a"),
    ]);
    let snaps = TempWorkspace::new("snaps_staged_undo");
    let trust_file = snaps.home.join("trusted.toml");
    let api_base = fake.base_url();

    let srv = ServeGuard::start_with(
        "fix101_staged_undo",
        ServeOpts {
            api_base: Some(&api_base),
            extra_args: &["--trust-workspace", "--sandbox", "off", "--auto-approve"],
            extra_env: &[
                ("OPENAI_API_KEY", "test-key"),
                ("ONYX_TRUST_FILE", trust_file.to_str().unwrap()),
            ],
            prepare: Some(&|repo| {
                init_git_repo(repo);
                fs::write(repo.join("a.txt"), "original-a\n").unwrap();
                run_git(repo, &["add", "a.txt"]);
                run_git(repo, &["commit", "-q", "-m", "init"]);
                // User stages notes.md before the agent writes.
                fs::write(repo.join("notes.md"), "user-staged-notes\n").unwrap();
                run_git(repo, &["add", "notes.md"]);
            }),
            ..ServeOpts::default()
        },
    );

    let repo = &srv.ws.ws;
    post_command(&srv, "write a.txt");
    wait_for_done_say(&srv, "wrote-a");
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "agent-edited-a\n"
    );

    post_command(&srv, "/undo");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let st = get_state(&srv);
        let saw_undo = st["agents"][0]["memory"].as_array().is_some_and(|m| {
            m.iter().any(|e| {
                e["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("[/undo] Restored git checkpoint "))
            })
        });
        if saw_undo {
            break;
        }
        assert!(Instant::now() < deadline, "/undo was not applied in time");
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "original-a\n",
        "a.txt must be restored on /undo"
    );

    let staged = run_git(repo, &["diff", "--cached", "--name-only"]);
    assert!(
        staged.lines().any(|l| l.trim() == "notes.md"),
        "user staged notes.md must survive /undo; git diff --cached --name-only = {staged:?}"
    );
}

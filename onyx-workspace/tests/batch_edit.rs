//! `atomic-batch-edit` integration tests: transactional `fs_batch_edit`,
//! policy/read gates, checkpoints/undo and best-effort AST impact.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use onyx_soul_agents::{
    AgentConfig, AgentGraph, AgentHost, AgentSpec, AgentView, Graph, GraphView, HeadlessDriver,
    PlatformDriver, RecordingBridge, Reply, Value, Vocab,
};
use onyx_workspace::{
    EffectReversibility, PendingCheckpoints, PermissionDecision, PermissionRules,
    WorkspaceLedgerSystem, WorkspaceMode, WorkspacePolicy, WorkspaceToolBridge, WorkspaceTools,
    WorkspaceVocab, all_recorded_effects, mark_latest_effect_undone, parse_batch_effect_target,
    preview_tool_diff,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "onyx_batch_{prefix}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git available");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_git_repo(dir: &Path) {
    run_git(dir, &["init", "-q"]);
    run_git(dir, &["config", "user.email", "test@onyx.local"]);
    run_git(dir, &["config", "user.name", "Onyx Test"]);
    run_git(dir, &["config", "core.autocrlf", "false"]);
}

fn batch_call(agent: onyx_soul_agents::ConceptId, request: u64, args: &str) -> Reply {
    Reply::call_structured(agent, request, "fs_batch_edit", args)
}

// ───────────────────────── 5.1 transactional engine / gates ─────────────────────────

#[test]
fn batch_failing_hunk_touches_zero_files_and_reports_structured_shape() {
    let dir = TempDir::new("atomic_fail");
    fs::write(dir.0.join("a.txt"), "alpha\n").unwrap();
    fs::write(dir.0.join("b.txt"), "beta\n").unwrap();
    fs::write(dir.0.join("c.txt"), "gamma\n").unwrap();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());

    let args = r#"{
      "files": [
        { "path": "a.txt", "edits": [{ "old_text": "alpha", "new_text": "ALPHA" }] },
        { "path": "b.txt", "edits": [{ "old_text": "missing", "new_text": "BETA" }] },
        { "path": "c.txt", "edits": [{ "old_text": "gamma", "new_text": "GAMMA" }] }
      ]
    }"#;
    let err = tools.execute("fs_batch_edit", args).unwrap_err();
    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "alpha\n");
    assert_eq!(fs::read_to_string(dir.0.join("b.txt")).unwrap(), "beta\n");
    assert_eq!(fs::read_to_string(dir.0.join("c.txt")).unwrap(), "gamma\n");
    assert!(err.contains("batch aborted"), "missing abort marker: {err}");
    assert!(
        err.contains("\"path\":\"b.txt\""),
        "missing failing path: {err}"
    );
    assert!(
        err.contains("\"hunk_index\":1"),
        "missing 1-based hunk index: {err}"
    );
    assert!(err.contains("old_text not found"), "missing reason: {err}");

    // Malformed entries are rejected with a clear error and no mutation.
    let both = r#"{"files":[{"path":"a.txt","edits":[{"old_text":"alpha","new_text":"x"}],"content":"y"}]}"#;
    let err_both = tools.execute("fs_batch_edit", both).unwrap_err();
    assert!(
        err_both.contains("never both"),
        "expected both-variant error: {err_both}"
    );
    let neither = r#"{"files":[{"path":"a.txt"}]}"#;
    let err_neither = tools.execute("fs_batch_edit", neither).unwrap_err();
    assert!(
        err_neither.contains("either `edits` or `content`"),
        "expected missing-variant error: {err_neither}"
    );
    let empty = r#"{"files":[]}"#;
    assert!(tools.execute("fs_batch_edit", empty).is_err());
}

#[test]
fn batch_rejects_empty_edits_and_duplicate_targets() {
    let dir = TempDir::new("batch_validation");
    fs::write(dir.0.join("a.txt"), "foo\nbar\n").unwrap();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());

    let empty_edits = r#"{"files":[{"path":"a.txt","edits":[]}]}"#;
    let err = tools.execute("fs_batch_edit", empty_edits).unwrap_err();
    assert!(err.contains("at least one hunk"), "{err}");
    assert_eq!(
        fs::read_to_string(dir.0.join("a.txt")).unwrap(),
        "foo\nbar\n"
    );

    let duplicate = r#"{"files":[
      {"path":"a.txt","edits":[{"old_text":"foo","new_text":"FOO"}]},
      {"path":"./a.txt","edits":[{"old_text":"bar","new_text":"BAR"}]}
    ]}"#;
    let err = tools.execute("fs_batch_edit", duplicate).unwrap_err();
    assert!(err.contains("duplicate target path"), "{err}");
    assert_eq!(
        fs::read_to_string(dir.0.join("a.txt")).unwrap(),
        "foo\nbar\n"
    );
}

fn try_symlink_dir(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        return std::os::unix::fs::symlink(target, link).is_ok();
    }
    #[cfg(windows)]
    {
        return std::os::windows::fs::symlink_dir(target, link).is_ok();
    }
    #[allow(unreachable_code)]
    false
}

fn try_symlink_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        return std::os::unix::fs::symlink(target, link).is_ok();
    }
    #[cfg(windows)]
    {
        return std::os::windows::fs::symlink_file(target, link).is_ok();
    }
    #[allow(unreachable_code)]
    false
}

#[test]
fn batch_blocks_symlink_into_git_and_leaf_symlink() {
    let dir = TempDir::new("batch_symlink");
    fs::create_dir_all(dir.0.join(".git")).unwrap();
    fs::write(dir.0.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(dir.0.join("target.txt"), "victim\n").unwrap();
    if !try_symlink_dir(&dir.0.join(".git"), &dir.0.join("link_git")) {
        eprintln!("skipping: symlink creation not permitted in this environment");
        return;
    }
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());
    let err = tools
        .execute(
            "fs_batch_edit",
            r#"{"files":[{"path":"link_git/HEAD","content":"pwned\n"}]}"#,
        )
        .unwrap_err();
    assert!(
        err.contains("repository protection") || err.contains("control-plane"),
        "symlink into .git must be blocked: {err}"
    );
    assert_eq!(
        fs::read_to_string(dir.0.join(".git/HEAD")).unwrap(),
        "ref: refs/heads/main\n"
    );

    if !try_symlink_file(&dir.0.join("target.txt"), &dir.0.join("sym.txt")) {
        eprintln!("skipping: file symlink creation not permitted in this environment");
        return;
    }
    let err = tools
        .execute(
            "fs_batch_edit",
            r#"{"files":[{"path":"sym.txt","content":"overwritten\n"}]}"#,
        )
        .unwrap_err();
    assert!(err.contains("symlink"), "{err}");
    assert_eq!(
        fs::read_to_string(dir.0.join("target.txt")).unwrap(),
        "victim\n"
    );
}

#[test]
fn batch_content_creates_parent_dirs_and_rollback_removes_new_files_and_dirs() {
    let dir = TempDir::new("batch_parents");
    fs::write(dir.0.join("a.txt"), "a0\n").unwrap();
    fs::create_dir_all(dir.0.join("blocked_dir")).unwrap();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());

    // Crear padres nuevos en un lote exitoso (paridad con fs_write).
    let ok_args = r#"{"files":[
      {"path":"a.txt","edits":[{"old_text":"a0","new_text":"a1"}]},
      {"path":"nested/dir/new.txt","content":"nested\n"}
    ]}"#;
    let out = tools.execute("fs_batch_edit", ok_args).unwrap();
    assert!(out.contains("wrote nested/dir/new.txt"), "{out}");
    assert_eq!(
        fs::read_to_string(dir.0.join("nested/dir/new.txt")).unwrap(),
        "nested\n"
    );

    // Rollback de un lote que crea archivo+directorio nuevo y luego falla en Fase 2.
    let bad_args = r#"{"files":[
      {"path":"fresh/sub/new.txt","content":"new\n"},
      {"path":"blocked_dir","content":"cannot replace a directory"}
    ]}"#;
    let err = tools.execute("fs_batch_edit", bad_args).unwrap_err();
    assert!(err.contains("rolled back"), "{err}");
    assert!(
        !dir.0.join("fresh/sub/new.txt").exists(),
        "new file must be removed on rollback"
    );
    assert!(
        !dir.0.join("fresh").exists(),
        "created dirs must be removed on rollback"
    );
}

#[test]
fn batch_non_unique_old_text_reuses_fs_edit_error_semantics() {
    let dir = TempDir::new("duplicate_hunk");
    fs::write(dir.0.join("dup.txt"), "x x\n").unwrap();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());
    let err = tools
        .execute(
            "fs_batch_edit",
            r#"{"files":[{"path":"dup.txt","edits":[{"old_text":"x","new_text":"y"}]}]}"#,
        )
        .unwrap_err();
    assert!(
        err.contains("matched 2 times"),
        "uniqueness error must match fs_edit: {err}"
    );
    assert_eq!(fs::read_to_string(dir.0.join("dup.txt")).unwrap(), "x x\n");
}

#[test]
fn batch_policy_gates_apply_per_path_and_abort_before_any_write() {
    let dir = TempDir::new("policy_abort");
    fs::create_dir_all(dir.0.join("src")).unwrap();
    fs::write(dir.0.join("src/ok.txt"), "ok\n").unwrap();

    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            deny: vec!["fs_batch_edit(secrets/**)".to_string()],
            ..PermissionRules::default()
        });
    let ok_only =
        r#"{"files":[{"path":"src/ok.txt","edits":[{"old_text":"ok","new_text":"OK"}]}]}"#;
    assert_eq!(
        policy.evaluate_permission("fs_batch_edit", ok_only),
        PermissionDecision::Allow
    );
    let denied_path = r#"{"files":[
      {"path":"src/ok.txt","edits":[{"old_text":"ok","new_text":"OK"}]},
      {"path":"secrets/key.txt","content":"k"}
    ]}"#;
    assert_eq!(
        policy.evaluate_permission("fs_batch_edit", denied_path),
        PermissionDecision::Deny
    );

    // Mixed allow + implicit mutating fallback => whole batch stays Ask (never Allow).
    let partial = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(src/**)".to_string()],
            ..PermissionRules::default()
        });
    assert_eq!(
        partial.evaluate_permission(
            "fs_batch_edit",
            r#"{"files":[{"path":"src/ok.txt","content":"a"},{"path":"docs/x.md","content":"b"}]}"#
        ),
        PermissionDecision::Ask
    );

    // Control Plane / `.git/` invariants apply to every entry path.
    assert_eq!(
        policy.evaluate_permission_in_mode(
            WorkspaceMode::Build,
            "fs_batch_edit",
            r#"{"files":[{"path":"src/ok.txt","content":"a"},{"path":".env","content":"SECRET=1"}]}"#
        ),
        PermissionDecision::Deny
    );
    assert_eq!(
        policy.evaluate_permission_in_mode(
            WorkspaceMode::Build,
            "fs_batch_edit",
            r#"{"files":[{"path":"src/ok.txt","content":"a"},{"path":".git/HEAD","content":"x"}]}"#
        ),
        PermissionDecision::Deny
    );

    let tools = WorkspaceTools::new(policy);
    let blocked = r#"{"files":[
      {"path":"src/ok.txt","edits":[{"old_text":"ok","new_text":"OK"}]},
      {"path":".env","content":"SECRET=1"}
    ]}"#;
    let err = tools.execute("fs_batch_edit", blocked).unwrap_err();
    assert!(err.contains(".env"), "denial must name blocked path: {err}");
    assert!(
        err.contains("control-plane protection"),
        "expected control-plane denial: {err}"
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("src/ok.txt")).unwrap(),
        "ok\n"
    );
    assert!(!dir.0.join(".env").exists());

    let blocked_git = r#"{"files":[
      {"path":"src/ok.txt","edits":[{"old_text":"ok","new_text":"OK"}]},
      {"path":".git/HEAD","content":"x"}
    ]}"#;
    let err_git = tools.execute("fs_batch_edit", blocked_git).unwrap_err();
    assert!(err_git.contains(".git/HEAD"), "{err_git}");
    assert_eq!(
        fs::read_to_string(dir.0.join("src/ok.txt")).unwrap(),
        "ok\n"
    );
}

#[test]
fn batch_worktree_policy_auto_approves_batch_edit() {
    let dir = TempDir::new("worktree_batch");
    let wt = TempDir::new("worktree_batch_wt");
    let policy = WorkspacePolicy::new(&dir.0).unwrap();
    let derived = policy
        .for_worktree(&wt.0, &onyx_workspace::SubagentNetworkPolicy::NativeOffline)
        .unwrap();
    assert_eq!(
        derived.evaluate_permission(
            "fs_batch_edit",
            r#"{"files":[{"path":"src/a.rs","content":"fn a() {}"}]}"#
        ),
        PermissionDecision::Allow
    );

    // `atomic-batch-edit`: un `deny` para `fs_edit`/`fs_write` también bloquea el lote,
    // incluso dentro de un worktree donde `fs_batch_edit(*)` se auto-aprueba.
    let denied = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            deny: vec![
                "fs_edit(Cargo.lock)".to_string(),
                "fs_write(secret/**)".to_string(),
            ],
            ..PermissionRules::default()
        });
    let derived_denied = denied
        .for_worktree(&wt.0, &onyx_workspace::SubagentNetworkPolicy::NativeOffline)
        .unwrap();
    assert_eq!(
        derived_denied.evaluate_permission(
            "fs_batch_edit",
            r#"{"files":[{"path":"Cargo.lock","edits":[{"old_text":"a","new_text":"b"}]}]}"#
        ),
        PermissionDecision::Deny
    );
    assert_eq!(
        derived_denied.evaluate_permission(
            "fs_batch_edit",
            r#"{"files":[{"path":"secret/key.txt","content":"k"}]}"#
        ),
        PermissionDecision::Deny
    );
}

#[test]
fn batch_read_before_edit_denies_unread_path_naming_it() {
    let dir = TempDir::new("read_gate");
    fs::write(dir.0.join("a.txt"), "a0\n").unwrap();
    fs::write(dir.0.join("b.txt"), "b0\n").unwrap();

    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            ..PermissionRules::default()
        });
    let tools = WorkspaceTools::new(policy);
    let mut host = AgentHost::builder(11)
        .system(Box::new(WorkspaceLedgerSystem::new()))
        .build()
        .unwrap();
    let ws_vocab = WorkspaceVocab::resolve_with(|name| host.attr(name));
    let vocab = host.vocab();
    host.spawn(
        &AgentSpec::new("editor", "read a then batch a+b")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied()),
    );

    let responder = |req: &AgentView| {
        if let Some((_, err)) = req.memory.iter().find(|(k, _)| k == "tool_error") {
            return Some(Reply::done(req.agent, req.request, err.clone()));
        }
        let obs = req.memory.iter().filter(|(k, _)| k == "observe").count();
        let calls = req.memory.iter().filter(|(k, _)| k == "call").count();
        if obs >= 2 {
            Some(Reply::done(req.agent, req.request, "unexpected success"))
        } else if calls == 0 {
            Some(Reply::call_structured(
                req.agent,
                req.request,
                "fs_read",
                r#"{"path":"a.txt"}"#,
            ))
        } else if obs == 1 && calls == 1 {
            Some(batch_call(
                req.agent,
                req.request,
                r#"{"files":[
                  {"path":"a.txt","edits":[{"old_text":"a0","new_text":"a1"}]},
                  {"path":"b.txt","edits":[{"old_text":"b0","new_text":"b1"}]}
                ]}"#,
            ))
        } else {
            None
        }
    };
    let ws_bridge = WorkspaceToolBridge::new(vocab, tools)
        .with_workspace_vocab(ws_vocab)
        .require_read_before_edit(true)
        .wrapping(HeadlessDriver::new());
    let mut driver = RecordingBridge::new(vocab, responder).wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 32));

    let result = host.result(host.agents()[0]).unwrap_or_default();
    assert!(result.contains("policy violation"), "{result}");
    assert!(
        result.contains("b.txt"),
        "denial must name unread path: {result}"
    );
    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "a0\n");
    assert_eq!(fs::read_to_string(dir.0.join("b.txt")).unwrap(), "b0\n");
}

#[test]
fn batch_phase2_io_error_rolls_back_already_written_files() {
    let dir = TempDir::new("phase2_rollback");
    fs::write(dir.0.join("a.txt"), "alpha\n").unwrap();
    fs::write(dir.0.join("b.txt"), "beta\n").unwrap();
    fs::create_dir_all(dir.0.join("blocked_dir")).unwrap();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());

    let args = r#"{"files":[
      {"path":"a.txt","edits":[{"old_text":"alpha","new_text":"ALPHA"}]},
      {"path":"b.txt","content":"OVERWRITTEN\n"},
      {"path":"blocked_dir","content":"cannot replace a directory"}
    ]}"#;
    let err = tools.execute("fs_batch_edit", args).unwrap_err();
    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "alpha\n");
    assert_eq!(fs::read_to_string(dir.0.join("b.txt")).unwrap(), "beta\n");
    assert!(
        err.contains("rolled back"),
        "error must confirm rollback: {err}"
    );
    assert!(err.contains("blocked_dir"), "failing path missing: {err}");
    assert!(err.contains("directory"), "failing reason missing: {err}");
}

#[test]
fn batch_preview_lists_every_affected_path_for_single_approval() {
    let dir = TempDir::new("preview");
    fs::write(dir.0.join("a.txt"), "a0\n").unwrap();
    fs::write(dir.0.join("b.txt"), "b0\n").unwrap();
    let args = r#"{"files":[
      {"path":"a.txt","edits":[{"old_text":"a0","new_text":"a1"}]},
      {"path":"b.txt","content":"b1\n"},
      {"path":"new_file.txt","content":"brand new\n"}
    ]}"#;
    let diff = preview_tool_diff(&dir.0, "fs_batch_edit", args, 14)
        .expect("batch preview must be available");
    assert!(
        diff.contains("fs_batch_edit files (3): a.txt, b.txt, new_file.txt"),
        "summary header must list every path even when the diff is truncated:\n{diff}"
    );
    for path in ["a.txt", "b.txt", "new_file.txt"] {
        assert!(diff.contains(path), "preview missing `{path}`:\n{diff}");
    }
}

#[test]
fn batch_content_entry_with_null_edits_is_not_read_before_edit_gated() {
    let dir = TempDir::new("read_gate_content");
    fs::write(dir.0.join("new.txt"), "n0\n").unwrap();
    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            ..PermissionRules::default()
        });
    let tools = WorkspaceTools::new(policy);
    let mut host = AgentHost::builder(12)
        .config(AgentConfig::default())
        .build()
        .unwrap();
    let ws_vocab = WorkspaceVocab::resolve_with(|name| host.attr(name));
    let vocab = host.vocab();
    host.spawn(
        &AgentSpec::new("writer", "write file with explicit null edits")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied()),
    );
    let responder = |req: &AgentView| {
        if let Some((_, err)) = req.memory.iter().find(|(k, _)| k == "tool_error") {
            return Some(Reply::done(req.agent, req.request, err.clone()));
        }
        if let Some((_, obs)) = req.memory.iter().find(|(k, _)| k == "observe") {
            return Some(Reply::done(req.agent, req.request, obs.clone()));
        }
        if req.memory.iter().any(|(k, _)| k == "call") {
            return None;
        }
        Some(batch_call(
            req.agent,
            req.request,
            r#"{"files":[{"path":"new.txt","edits":null,"content":"n1\n"}]}"#,
        ))
    };
    let ws_bridge = WorkspaceToolBridge::new(vocab, tools)
        .with_workspace_vocab(ws_vocab)
        .require_read_before_edit(true)
        .wrapping(HeadlessDriver::new());
    let mut driver = RecordingBridge::new(vocab, responder).wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 32));
    let result = host.result(host.agents()[0]).unwrap_or_default();
    assert!(!result.contains("policy violation"), "{result}");
    assert_eq!(fs::read_to_string(dir.0.join("new.txt")).unwrap(), "n1\n");
}

// ───────────────────────── 5.2 checkpoints, effect and undo ─────────────────────────

#[test]
fn batch_captures_one_shared_checkpoint_entry() {
    let dir = TempDir::new("batch_ckpt_map");
    init_git_repo(&dir.0);
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        fs::write(dir.0.join(name), format!("{name}-orig\n")).unwrap();
        run_git(&dir.0, &["add", name]);
    }
    run_git(&dir.0, &["commit", "-q", "-m", "initial"]);

    let checkpoints = PendingCheckpoints::default();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());
    let mut host = AgentHost::builder(21)
        .config(AgentConfig::default())
        .build()
        .unwrap();
    let vocab = host.vocab();
    host.spawn(
        &AgentSpec::new("batcher", "edit 4 files")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied()),
    );

    let responder = |req: &AgentView| {
        if let Some((_, obs)) = req.memory.iter().find(|(k, _)| k == "observe") {
            Some(Reply::done(req.agent, req.request, obs.clone()))
        } else if req.memory.iter().any(|(k, _)| k == "call") {
            None
        } else {
            Some(batch_call(
                req.agent,
                req.request,
                r#"{"files":[
                  {"path":"a.txt","content":"a-new\n"},
                  {"path":"b.txt","content":"b-new\n"},
                  {"path":"c.txt","content":"c-new\n"},
                  {"path":"d.txt","content":"d-new\n"}
                ]}"#,
            ))
        }
    };
    let ws_bridge = WorkspaceToolBridge::new(vocab, tools)
        .with_mode(WorkspaceMode::Build)
        .with_checkpoints(checkpoints.clone())
        .wrapping(HeadlessDriver::new());
    let mut driver = RecordingBridge::new(vocab, responder).wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 32));
    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "a-new\n");

    let guard = checkpoints.lock().unwrap();
    assert_eq!(
        guard.len(),
        1,
        "a batch must store exactly one shared PendingCheckpoints entry, got {:?}",
        guard.keys().collect::<Vec<_>>()
    );
    let ((_, tool, target), (head_sha, tree_sha)) = guard.iter().next().unwrap();
    assert_eq!(tool, "fs_batch_edit");
    assert!(!head_sha.is_empty());
    assert!(!tree_sha.is_empty());
    let paths = parse_batch_effect_target(target);
    assert_eq!(paths.len(), 4);
    assert!(paths.contains(&"a.txt".to_string()));
    assert!(paths.contains(&"d.txt".to_string()));
}

#[test]
fn batch_records_single_effect_and_full_batch_undo_restores_everything() {
    let dir = TempDir::new("batch_undo");
    init_git_repo(&dir.0);
    fs::write(dir.0.join("a.txt"), "a0\n").unwrap();
    fs::write(dir.0.join("b.txt"), "b0\n").unwrap();
    fs::write(dir.0.join("c.txt"), "c0\n").unwrap();
    run_git(&dir.0, &["add", "."]);
    run_git(&dir.0, &["commit", "-q", "-m", "initial"]);

    let checkpoints = PendingCheckpoints::default();
    let policy = WorkspacePolicy::new(&dir.0).unwrap();
    let tools = WorkspaceTools::new(policy);
    let mut host = AgentHost::builder(22)
        .config(AgentConfig::default())
        .system(Box::new(
            WorkspaceLedgerSystem::new().with_checkpoints(checkpoints.clone()),
        ))
        .build()
        .unwrap();
    let ws_vocab = WorkspaceVocab::resolve_with(|n| host.attr(n));
    let vocab = host.vocab();
    host.spawn(
        &AgentSpec::new("batcher", "edit and create files")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied()),
    );

    let responder = |req: &AgentView| {
        if let Some((_, obs)) = req.memory.iter().find(|(k, _)| k == "observe") {
            Some(Reply::done(req.agent, req.request, obs.clone()))
        } else if req.memory.iter().any(|(k, _)| k == "call") {
            None
        } else {
            Some(batch_call(
                req.agent,
                req.request,
                r#"{"files":[
                  {"path":"a.txt","edits":[{"old_text":"a0","new_text":"a1"}]},
                  {"path":"b.txt","content":"b1\n"},
                  {"path":"c.txt","content":"c1\n"},
                  {"path":"new.txt","content":"new\n"}
                ]}"#,
            ))
        }
    };
    let ws_bridge = WorkspaceToolBridge::new(vocab, tools)
        .with_mode(WorkspaceMode::Build)
        .with_workspace_vocab(ws_vocab)
        .with_checkpoints(checkpoints.clone())
        .wrapping(HeadlessDriver::new());
    let mut driver = RecordingBridge::new(vocab, responder).wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 32));

    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "a1\n");
    assert_eq!(fs::read_to_string(dir.0.join("b.txt")).unwrap(), "b1\n");
    assert_eq!(fs::read_to_string(dir.0.join("c.txt")).unwrap(), "c1\n");
    assert_eq!(fs::read_to_string(dir.0.join("new.txt")).unwrap(), "new\n");
    assert!(
        checkpoints.lock().unwrap().is_empty(),
        "the single batch checkpoint key must be consumed by the ledger"
    );

    let effects = all_recorded_effects(host.graph(), &ws_vocab);
    assert_eq!(
        effects.len(),
        1,
        "batch must be one RecordedEffect: {effects:?}"
    );
    let eff = &effects[0];
    assert_eq!(eff.tool, "fs_batch_edit");
    assert_eq!(
        eff.reversibility,
        EffectReversibility::AutoReversible.as_str()
    );
    let tree_sha = eff.tree_sha.clone().expect("checkpoint tree_sha recorded");
    assert!(eff.head_sha.is_some());
    let targets = parse_batch_effect_target(&eff.target);
    assert_eq!(targets.len(), 4, "effect target must carry all batch paths");
    for p in ["a.txt", "b.txt", "c.txt", "new.txt"] {
        assert!(targets.contains(&p.to_string()), "missing target {p}");
    }

    // Materialize `/undo` for that entry through the live bridge present path.
    let mut graph = AgentGraph::new();
    let ws = WorkspaceVocab::resolve(&mut graph);
    let undo_vocab = Vocab::resolve(&mut graph);
    let eff_id = graph.create();
    graph.set(eff_id, ws.effect_tick, Value::Int(1));
    graph.set(eff_id, ws.effect_agent, Value::Int(1));
    graph.set(
        eff_id,
        ws.effect_tool,
        Value::Text("fs_batch_edit".to_string()),
    );
    graph.set(eff_id, ws.effect_target, Value::Text(eff.target.clone()));
    graph.set(
        eff_id,
        ws.effect_reversibility,
        Value::Text(eff.reversibility.clone()),
    );
    graph.set(eff_id, ws.effect_summary, Value::Text(eff.summary.clone()));
    graph.set(
        eff_id,
        ws.effect_head_sha,
        Value::Text(eff.head_sha.clone().unwrap_or_default()),
    );
    graph.set(eff_id, ws.effect_tree_sha, Value::Text(tree_sha));
    let undone = mark_latest_effect_undone(&mut graph, &ws).expect("undoable batch effect");
    assert_eq!(undone.tool, "fs_batch_edit");

    let mut dirty_paths: Vec<String> = graph
        .query(&[ws.file_dirty])
        .into_iter()
        .filter(|id| matches!(graph.get(*id, ws.file_dirty), Some(Value::Bool(true))))
        .filter_map(|id| match graph.get(id, ws.file_path) {
            Some(Value::Text(p)) => Some(p),
            _ => None,
        })
        .collect();
    dirty_paths.sort();
    assert_eq!(
        dirty_paths,
        vec![
            "a.txt".to_string(),
            "b.txt".to_string(),
            "c.txt".to_string(),
            "new.txt".to_string()
        ],
        "undo must mark every batch file node dirty"
    );

    let undo_tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());
    let mut undo_bridge = WorkspaceToolBridge::new(undo_vocab, undo_tools)
        .with_workspace_vocab(ws)
        .with_mode(WorkspaceMode::Build);
    undo_bridge.present(&graph, &[]);

    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "a0\n");
    assert_eq!(fs::read_to_string(dir.0.join("b.txt")).unwrap(), "b0\n");
    assert_eq!(fs::read_to_string(dir.0.join("c.txt")).unwrap(), "c0\n");
    assert!(
        !dir.0.join("new.txt").exists(),
        "agent-created batch target must be removed on undo"
    );
}

#[test]
fn failed_batch_does_not_leave_pending_checkpoint_entry() {
    let dir = TempDir::new("batch_fail_ckpt");
    init_git_repo(&dir.0);
    fs::write(dir.0.join("a.txt"), "a0\n").unwrap();
    run_git(&dir.0, &["add", "."]);
    run_git(&dir.0, &["commit", "-q", "-m", "initial"]);

    let checkpoints = PendingCheckpoints::default();
    let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir.0).unwrap());
    let mut host = AgentHost::builder(23)
        .config(AgentConfig::default())
        .build()
        .unwrap();
    let vocab = host.vocab();
    host.spawn(
        &AgentSpec::new("batcher", "fail batch")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied()),
    );
    let responder = |req: &AgentView| {
        if let Some((_, err)) = req.memory.iter().find(|(k, _)| k == "tool_error") {
            return Some(Reply::done(req.agent, req.request, err.clone()));
        }
        if req.memory.iter().any(|(k, _)| k == "call") {
            return None;
        }
        Some(batch_call(
            req.agent,
            req.request,
            r#"{"files":[{"path":"a.txt","edits":[{"old_text":"missing","new_text":"x"}]}]}"#,
        ))
    };
    let ws_bridge = WorkspaceToolBridge::new(vocab, tools)
        .with_mode(WorkspaceMode::Build)
        .with_checkpoints(checkpoints.clone())
        .wrapping(HeadlessDriver::new());
    let mut driver = RecordingBridge::new(vocab, responder).wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 32));
    assert!(
        checkpoints.lock().unwrap().is_empty(),
        "a failed batch must not leave an orphan entry in PendingCheckpoints"
    );
    assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "a0\n");
}

// ───────────────────────── 4.1 best-effort AST impact ─────────────────────────

#[cfg(feature = "scent")]
#[test]
fn batch_impact_unions_epicenters_and_degrades_on_analysis_errors() {
    let dir = TempDir::new("batch_impact");
    fs::create_dir_all(dir.0.join("src")).unwrap();
    fs::write(
        dir.0.join("src/a.rs"),
        "pub fn alpha(x: i32) -> i32 {\n    x + 1\n}\n\npub fn call_alpha() -> i32 {\n    alpha(1)\n}\n",
    )
    .unwrap();
    fs::write(
        dir.0.join("src/b.rs"),
        "pub fn beta(y: i32) -> i32 {\n    y + 1\n}\n\npub fn call_beta() -> i32 {\n    beta(1)\n}\n",
    )
    .unwrap();
    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            ..PermissionRules::default()
        })
        .with_impact(onyx_workspace::ImpactConfig {
            enabled: true,
            max_hops: 2,
            ask_heat_bp: 10,
            hard_ask_bp: 8_000,
        });
    let tools = WorkspaceTools::new(policy);

    let args = r#"{"files":[
      {"path":"src/a.rs","edits":[{"old_text":"    x + 1","new_text":"    x + 2"}]},
      {"path":"src/b.rs","edits":[{"old_text":"    y + 1","new_text":"    y + 2"}]}
    ]}"#;
    let (decision, impact) =
        tools.evaluate_permission_with_impact(WorkspaceMode::Build, "fs_batch_edit", args);
    assert_eq!(decision, PermissionDecision::Ask);
    let impact = impact.expect("batch impact must be computed");
    assert!(
        impact.epicenters.iter().any(|e| e.ends_with("::alpha")),
        "missing alpha epicenter: {:?}",
        impact.epicenters
    );
    assert!(
        impact.epicenters.iter().any(|e| e.ends_with("::beta")),
        "missing beta epicenter: {:?}",
        impact.epicenters
    );
    assert!(impact.touches_public_src, "{impact:?}");
    assert!(impact.escalates_allow_to_ask, "{impact:?}");

    // A hunk that fails the in-memory dry-run degrades to no escalation.
    let bad_args = r#"{"files":[
      {"path":"src/a.rs","edits":[{"old_text":"missing","new_text":"    x + 2"}]}
    ]}"#;
    let (bad_decision, bad_impact) =
        tools.evaluate_permission_with_impact(WorkspaceMode::Build, "fs_batch_edit", bad_args);
    assert_eq!(bad_decision, PermissionDecision::Allow);
    assert!(bad_impact.is_none());

    // Entrada malformada (content + edits): se ignora en best-effort.
    let malformed = r#"{"files":[
      {"path":"src/a.rs","content":"x","edits":[{"old_text":"    x + 1","new_text":"    x + 2"}]}
    ]}"#;
    let (malformed_decision, malformed_impact) =
        tools.evaluate_permission_with_impact(WorkspaceMode::Build, "fs_batch_edit", malformed);
    assert_eq!(malformed_decision, PermissionDecision::Allow);
    assert!(malformed_impact.is_none());
}

#[cfg(feature = "scent")]
#[test]
fn batch_impact_uses_pre_edit_coordinates_when_hunks_shift_lines() {
    let dir = TempDir::new("batch_impact_shift");
    fs::create_dir_all(dir.0.join("src")).unwrap();
    fs::write(
        dir.0.join("src/a.rs"),
        "pub fn alpha(x: i32) -> i32 {\n    x + 1\n}\n\npub fn call_alpha() -> i32 {\n    alpha(1)\n}\n",
    )
    .unwrap();
    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            ..PermissionRules::default()
        })
        .with_impact(onyx_workspace::ImpactConfig {
            enabled: true,
            max_hops: 2,
            ask_heat_bp: 0,
            hard_ask_bp: 8_000,
        });
    let tools = WorkspaceTools::new(policy);
    // El hunk 0 añade líneas dentro de `alpha` (desplaza `call_alpha` hacia abajo en el
    // contenido post-edición); el hunk 1 toca la llamada dentro de `call_alpha`.
    let args = r#"{"files":[
      {"path":"src/a.rs","edits":[
        {"old_text":"    x + 1","new_text":"    let a = 1;\n    let b = 2;\n    let c = 3;\n    let d = 4;\n    let e = 5;\n    let f = 6;\n    let g = 7;\n    let h = 8;\n    x + a + b + c + d + e + f + g + h"},
        {"old_text":"    alpha(1)","new_text":"    alpha(2)"}
      ]}
    ]}"#;
    let (decision, impact) =
        tools.evaluate_permission_with_impact(WorkspaceMode::Build, "fs_batch_edit", args);
    assert_eq!(decision, PermissionDecision::Ask);
    let impact = impact.expect("batch impact must be computed");
    assert!(
        impact
            .epicenters
            .iter()
            .any(|e| e.ends_with("::call_alpha")),
        "shifted hunk must map to pre-edit call_alpha: {:?}",
        impact.epicenters
    );
}

#[cfg(feature = "scent")]
#[test]
fn batch_impact_content_uses_disk_line_count_before_replacement() {
    let dir = TempDir::new("batch_impact_content");
    fs::create_dir_all(dir.0.join("src")).unwrap();
    let mut body = String::from("fn helper() {}\n");
    for _ in 0..40 {
        body.push_str("// filler\n");
    }
    body.push_str("pub fn api() -> i32 { 1 }\n");
    fs::write(dir.0.join("src/api.rs"), body).unwrap();
    let policy = WorkspacePolicy::new(&dir.0)
        .unwrap()
        .with_permissions(PermissionRules {
            allow: vec!["fs_batch_edit(*)".to_string()],
            ..PermissionRules::default()
        })
        .with_impact(onyx_workspace::ImpactConfig {
            enabled: true,
            max_hops: 2,
            ask_heat_bp: 10,
            hard_ask_bp: 8_000,
        });
    let tools = WorkspaceTools::new(policy);
    // Reemplazar un archivo de 42 líneas con un stub de 1 línea: el rango evaluado debe
    // ser el archivo en disco (1..42), no la longitud del texto nuevo (1..1).
    let args = r#"{"files":[{"path":"src/api.rs","content":"// removed\n"}]}"#;
    let (_decision, impact) =
        tools.evaluate_permission_with_impact(WorkspaceMode::Build, "fs_batch_edit", args);
    let impact = impact.expect("batch content impact must be computed");
    assert!(
        impact.epicenters.iter().any(|e| e.ends_with("::api")),
        "content replacement must see pre-edit public api symbol: {:?}",
        impact.epicenters
    );
    assert!(impact.touches_public_src, "{impact:?}");
}

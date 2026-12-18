//! proposal1 D-6 tests: policy validation, free harness sandbox rule and shell timeout_s.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use onyx_workspace::{
    LlmProfileConfig, PolicyError, SandboxConfig, SandboxMode, WorkspacePolicy, WorkspaceTools,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "onyx_proposal1_{tag}_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn free_profile() -> LlmProfileConfig {
    LlmProfileConfig {
        id: "free".to_string(),
        provider: "openai".to_string(),
        model: "gpt-4o".to_string(),
        effort: None,
        api_base: None,
        api_key_env: None,
        harness: "free".to_string(),
        context_tokens: None,
        price_in: None,
        price_cached_in: None,
        price_out: None,
    }
}

fn sleep_command() -> &'static str {
    if cfg!(windows) {
        "ping -n 4 127.0.0.1 >NUL"
    } else {
        "sleep 3"
    }
}

#[test]
fn validate_rejects_command_timeout_above_max_and_accepts_bound() {
    let dir = temp_dir("timeouts");
    let policy = WorkspacePolicy::new(&dir).unwrap();
    assert_eq!(policy.max_command_timeout, Duration::from_secs(600));
    assert_eq!(policy.command_timeout, Duration::from_secs(30));
    assert!(policy.validate().is_ok());

    let too_long = policy
        .clone()
        .with_command_timeout(Duration::from_secs(601));
    assert!(matches!(
        too_long.validate(),
        Err(PolicyError::CommandTimeoutExceedsMax { .. })
    ));

    let raised = too_long.with_max_command_timeout(Duration::from_secs(601));
    assert!(raised.validate().is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn free_harness_is_refused_when_sandbox_is_off() {
    let dir = temp_dir("free_sandbox");
    let sandbox = SandboxConfig {
        mode: SandboxMode::Off,
        ..SandboxConfig::default()
    };
    let policy = WorkspacePolicy::new(&dir)
        .unwrap()
        .with_sandbox(sandbox)
        .with_llm_profiles(vec![free_profile()]);
    let err = policy
        .validate()
        .expect_err("free profile with sandbox off");
    let msg = err.to_string();
    assert!(
        msg.contains("harness = \"free\"") && msg.contains("off"),
        "{msg}"
    );

    let ok = policy.with_sandbox(SandboxConfig::default());
    assert!(ok.validate().is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn free_harness_schema_exposes_only_shell_exec_with_timeout() {
    let schema = WorkspaceTools::shell_exec_free_schema();
    assert_eq!(schema.name, "shell_exec");
    assert!(schema.parameters["properties"].get("timeout_s").is_some());
    // Classic schema remains unchanged (no timeout_s).
    let classic = WorkspaceTools::schemas();
    let shell = classic.iter().find(|s| s.name == "shell_exec").unwrap();
    assert!(shell.parameters["properties"].get("timeout_s").is_none());
}

#[test]
fn shell_exec_timeout_s_clamps_and_missing_uses_command_timeout() {
    let dir = temp_dir("shell_timeout");
    let policy = WorkspacePolicy::new(&dir).unwrap();
    let tools = WorkspaceTools::new(policy.clone());

    // Clamped result note with the default max (7200 -> 600).
    let out = tools
        .execute_with_tick(
            "shell_exec",
            r#"{"command":"echo hi","timeout_s":7200}"#,
            None,
        )
        .expect("quick shell command");
    assert!(out.contains("clamped"), "{out}");
    assert!(out.contains("600"), "{out}");

    // The clamp is applied to the effective timeout (max 1 s, sleep 3 s).
    let clamped_policy = policy
        .clone()
        .with_max_command_timeout(Duration::from_secs(1));
    let clamped_tools = WorkspaceTools::new(clamped_policy);
    let err = clamped_tools
        .execute_with_tick(
            "shell_exec",
            &format!(r#"{{"command":"{}","timeout_s":7200}}"#, sleep_command()),
            None,
        )
        .expect_err("must time out at clamped 1s");
    assert!(err.contains("timed out after 1s"), "{err}");

    // Missing timeout_s uses command_timeout (1 s configured, max 600 s).
    let short_policy = policy.with_command_timeout(Duration::from_secs(1));
    let short_tools = WorkspaceTools::new(short_policy);
    let err = short_tools
        .execute_with_tick(
            "shell_exec",
            &format!(r#"{{"command":"{}"}}"#, sleep_command()),
            None,
        )
        .expect_err("must time out at command_timeout 1s");
    assert!(err.contains("timed out after 1s"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

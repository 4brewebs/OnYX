//! Capacidades de código, estado en grafo EAV y sandbox de workspace para harnesses sobre `onyx-soul-agents`.

pub mod bridge;
pub mod external_driver;
pub mod impact;
pub mod llm_profile;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod policy;
pub mod sandbox;
pub mod sprout;
pub mod state;
pub mod tools;
pub mod trust;
pub mod verify;
pub mod worktree;

pub use bridge::{
    IsolatedWorktreeResult, IsolatedWorktreeState, ToolCompletionHook, WorkspaceToolBridge,
    parse_context_edit_ops,
};
pub use external_driver::{
    builtin_external_driver_presets, load_external_drivers, merge_external_drivers,
    parse_external_drivers_toml,
};
pub use impact::{
    ImpactAssessment, ImpactConfig, ImpactPatch, apply_impact_escalation,
    extract_unified_diff_line_ranges,
};
pub use llm_profile::{
    LlmProfileConfig, load_llm_profiles, merge_llm_profiles, parse_llm_profiles_toml,
};
#[cfg(feature = "mcp")]
pub use mcp::{
    HttpMcpClient, McpClient, McpDraft, McpError, McpRegistry, McpServerConfig, McpServerStatus,
    McpTransport, StdioMcpClient, load_mcp_config, merge_mcp_configs,
};
pub use policy::{
    MergeDeltaVerdict, PermissionDecision, PermissionRules, PolicyError, WorkspacePolicy,
    classify_merge_delta, compile_glob_regex, is_control_plane_rel_path, is_governance_rel_path,
    is_mutating_tool, is_secret_like_rel_path,
};
pub use sandbox::{
    ContainerCli, ExternalHarnessFsJail, JobCgroup, NetworkPolicy, ProcessJob,
    ProcessLimitMechanism, ProcessLimits, ResolvedProcessBinary, SandboxCapabilities,
    SandboxConfig, SandboxDriverKind, SandboxMode, SandboxPatch, apply_external_harness_fs_jail,
    apply_sanitized_env, apply_sanitized_env_for_external_harness, build_cgroup_wrapped_command,
    clean_process_path, configure_process_isolation, count_uid_tasks_in_proc,
    current_rlimit_nproc_hard, current_uid_tasks, detect_container_cli,
    detect_process_limit_mechanism, detect_sandbox_capabilities, detect_writable_cgroup_v2_dir_in,
    effective_process_limit_value, ensure_sandbox_tmp_dir, is_sensitive_env_key, job_task_limit,
    parse_cgroup_v2_rel_path, parse_proc_limits_nproc_hard, parse_proc_status_uid_and_threads,
    prepare_sandboxed_shell_command, prepare_sandboxed_shell_command_with_cgroup,
    resolve_process_binary, resolve_process_binary_in, sandbox_tmp_dir_for,
    select_process_limit_mechanism, shared_task_limit, validate_oci_image_ref,
};
pub use sprout::{
    ServiceKind, ServiceStatus, SproutAudit, SproutConfig, SproutServiceSpec, SproutSupervisor,
    audit_sprout_workspace, format_services_panel_from_toon, validate_container_name,
    validate_exec_user,
};
pub use state::{
    EffectReversibility, PendingCheckpoints, RecordedEffect, RecordedLlmProfile, RecordedSubagent,
    WorkspaceLedgerSystem, WorkspaceMode, WorkspaceModeHandle, WorkspaceVocab,
    all_recorded_effects, capture_git_tree_checkpoint, effect_created_targets, effects_after_tick,
    graph_subagent_records, graph_workspace_llm_profile, graph_workspace_mode,
    graph_workspace_plan, graph_workspace_services, is_effect_undone, is_file_read,
    latest_undoable_effect, mark_latest_effect_undone, parse_batch_effect_target,
    restore_git_tree_checkpoint, restore_git_tree_checkpoint_for_targets,
    set_workspace_llm_profile, set_workspace_mode, set_workspace_plan, set_workspace_services,
    undone_effects, update_subagent_status, upsert_subagent_record,
};
pub use tools::{
    DetShellExecResult, FsEditHunk, PlanStepItem, ToolSchema, WorkspaceTools,
    discover_skills_summary, format_plan_steps, is_async_subagent_tool, is_host_timeline_tool,
    preview_tool_diff, scrub_secrets, spawn_agent_is_isolated, spawn_subagent_driver_from_args,
};
pub use trust::{
    ONYX_TRUST_FILE_ENV, WorkspaceTrustRecord, WorkspaceTrustReport, WorkspaceTrustStatus,
    default_trust_store_path, evaluate_workspace_trust, hash_file_blake3, list_trusted_workspaces,
    normalize_workspace_key, revoke_workspace_trust, trust_workspace,
};
pub use verify::{
    IMPACTED_TEST_MAX_HOPS, VERIFY_DIAGNOSTIC_CAP_BYTES, VERIFY_MAX_SECS_DEFAULT, VerifyConfig,
    VerifyPatch, VerifyRule, run_verify_all_rules, run_verify_on_edit,
};
pub use worktree::{
    ExternalDriverConfig, GitVersion, MIN_GIT_VERSION, ONYX_WT_DIR_ENV, PromptTransport,
    SubagentNetworkPolicy, SubagentProposal, WorktreeHandle, WorktreeInfo, WorktreeManager,
    WorktreeMergeOutcome, check_git_version, parse_git_version, resolve_worktree_base_dir,
    validate_job_id,
};

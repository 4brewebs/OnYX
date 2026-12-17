mod anthropic;
mod bench;
mod command;
mod context;
mod external_driver;
mod gemini;
// SDD-12 Fase 1: proyector puro del grafo EAV; lo consume `web.rs` en Fase 2.
#[allow(dead_code)]
mod graph_proj;
mod llm_catalog;
mod llm_driver;
mod llm_profile;
mod openai;
mod ops;
mod pack;
mod session;
mod subagent;
mod time_debug;
mod tui;
mod tui_input;
mod tui_palette;
mod tui_views;
mod vault;
mod web;
mod workspace_view;

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::{Duration, SystemTime};

use anthropic::{AnthropicResponder, DEFAULT_ANTHROPIC_MODEL, parse_thinking_budget};
use command::{CommandSpawnerSystem, PendingSessionAction, PendingSystemNotes};
use context::{ReasoningEffort, SessionTelemetryHandle, TieredContextConfig};
use gemini::{
    DEFAULT_GEMINI_MODEL, GeminiResponder, StreamPreviewHandle, load_project_instructions,
};
use llm_driver::DynamicLlmDriver;
use llm_profile::{
    LlmConfig, LlmHarness, LlmProfileHandle, LlmProvider, LlmTimeouts, ResolvedLlmTarget,
    validate_api_base,
};
use onyx_soul_agents::{
    AgentConfig, AgentView, HeadlessDriver, RecordingBridge, ReplayBridge, Reply, Responder,
    Transcript, Verb,
};
use onyx_workspace::{
    McpRegistry, McpServerStatus, NetworkPolicy, PendingCheckpoints, SandboxDriverKind,
    SandboxMode, ToolSchema, WorkspaceMode, WorkspaceModeHandle, WorkspacePolicy,
    WorkspaceToolBridge, WorkspaceTools, detect_sandbox_capabilities, evaluate_workspace_trust,
    graph_workspace_mode, is_mutating_tool, list_trusted_workspaces, load_mcp_config,
    revoke_workspace_trust, trust_workspace,
};
use openai::{DEFAULT_OPENAI_MODEL, OpenAiResponder};
use ops::{reconcile_rewind_effects, run_doctor, run_inspect};
use pack::{
    PackSnapshotStore, SharedPackStore, default_fork_dir, fork_pack_until_tick,
    truncate_pack_until_tick,
};
use session::{
    CliApprovalDriver, SessionActionContext, SessionOptions, StopPolicy,
    build_host_with_checkpoints, build_host_with_options, build_host_with_shared_store, make_spec,
    run_session,
};
use subagent::{
    DEFAULT_MAX_CONCURRENT_SUBAGENTS, ONYX_MAX_SUBAGENTS_ENV, PinnedResponderFactory,
    ResponderFactory, SUBAGENT_PROPOSAL_CMD_PREFIX, SubagentHandle, SubagentManager,
    SubagentManagerDriver,
};
use time_debug::{TimeDebugSnapshotStore, TimeDebugState, TimelineInfoContext};
use tui::TuiDriver;
use vault::{
    auto_save_from_env, ensure_vault_gitignore, resolve_fork_dir, resolve_read_snapshot_dir,
    resolve_read_transcript, resolve_write_storage, session_display_label,
};
use web::{DEFAULT_WEB_BIND, WebDriver, WebServerConfig};

#[derive(Clone)]
struct CliArgs {
    mode: Mode,
    workspace: PathBuf,
    provider: Option<LlmProvider>,
    model: Option<String>,
    effort: Option<ReasoningEffort>,
    /// `--thinking-budget <tokens>` (Anthropic extended thinking, `REQ-04.2`):
    /// `Some(0)` = off explícito, `Some(n)` = 1024..=60000, `None` = se deriva de `--effort`.
    thinking_budget: Option<u64>,
    api_base: Option<String>,
    allow_custom_auth_host: bool,
    trust_workspace: bool,
    auto_approve: bool,
    /// `issue-43`: opt-out explícito del gate de `--auto-approve` en hosts donde
    /// `workspace-write` no aísla el filesystem (Windows `Win32Job`).
    allow_unconfined_auto_approve: bool,
    ignore_deny: bool,
    sandbox_mode: Option<SandboxMode>,
    sandbox_network: Option<NetworkPolicy>,
    dry_run: bool,
    max_steps: Option<i64>,
    max_subagents: Option<usize>,
    shell_timeout_secs: Option<u64>,
    /// `FIX-02`: `--llm-timeout-connect <secs>` — TCP/TLS a los proveedores LLM.
    llm_timeout_connect_secs: Option<u64>,
    /// `FIX-02`: `--llm-timeout-read <secs>` — entre bytes/chunks de la respuesta.
    llm_timeout_read_secs: Option<u64>,
    save_transcript: Option<PathBuf>,
    snapshot_dir: Option<PathBuf>,
    auto_save: bool,
    resume_dir: Option<PathBuf>,
    resume_tick: Option<u64>,
    fork_dir: Option<PathBuf>,
    truncate_future: bool,
    interactive: bool,
    snapshot_every: Option<u64>,
    max_snapshots: Option<usize>,
    /// `--models <list>` (bench, `SDD-05` REQ-05.6).
    bench_models: Option<String>,
    /// `--verify <cmd>` (bench, `SDD-05` REQ-05.6).
    bench_verify: Option<String>,
    /// `--out <file.json>` (bench, `SDD-05` REQ-05.6).
    bench_out: Option<PathBuf>,
    /// `--goal <text>` (bench: agente raíz si no hay agente activo en el tick).
    bench_goal: Option<String>,
    /// `--runs <n>` (bench: repeticiones por candidato live; proposal2 D-4).
    bench_runs: Option<usize>,
}

impl CliArgs {
    fn simple(mode: Mode) -> Self {
        Self {
            mode,
            workspace: PathBuf::new(),
            provider: None,
            model: None,
            effort: None,
            thinking_budget: None,
            api_base: None,
            allow_custom_auth_host: false,
            trust_workspace: false,
            auto_approve: false,
            allow_unconfined_auto_approve: false,
            ignore_deny: false,
            sandbox_mode: None,
            sandbox_network: None,
            dry_run: false,
            max_steps: None,
            max_subagents: None,
            shell_timeout_secs: None,
            llm_timeout_connect_secs: None,
            llm_timeout_read_secs: None,
            save_transcript: None,
            snapshot_dir: None,
            auto_save: false,
            resume_dir: None,
            resume_tick: None,
            fork_dir: None,
            truncate_future: false,
            interactive: false,
            snapshot_every: None,
            max_snapshots: None,
            bench_models: None,
            bench_verify: None,
            bench_out: None,
            bench_goal: None,
            bench_runs: None,
        }
    }
}

#[derive(Clone)]
enum Mode {
    Help,
    Version,
    Run(String),
    Chat,
    Replay(PathBuf),
    Inspect {
        dir: PathBuf,
        tick: Option<u64>,
        list: bool,
        json: bool,
    },
    Rewind {
        dir: PathBuf,
        tick: u64,
        transcript: Option<PathBuf>,
    },
    Doctor {
        snapshot_dir: Option<PathBuf>,
        transcript: Option<PathBuf>,
    },
    Trust {
        list: bool,
        revoke: bool,
        check: bool,
    },
    Serve {
        bind: String,
        api_key: Option<String>,
        cors_origin: Option<String>,
        /// FIX-16/36: `--behind-tls` — proxy que termina TLS delante (cookie
        /// `__Host-…; Secure` + HSTS, sin fiarse de `X-Forwarded-Proto`).
        behind_tls: bool,
        /// FIX-17: `--allowed-hosts a,b` — lista estricta de `Host` permitidos.
        allowed_hosts: Vec<String>,
    },
    /// Benchmarking reproducible multi-modelo (`SDD-05` REQ-05.6).
    Bench {
        /// `--tick <n>` (snapshot a rebobinar; `None` → error accionable en dispatch).
        tick: Option<u64>,
    },
}

fn parse_args() -> Result<CliArgs, String> {
    parse_args_from(env::args().skip(1))
}

fn parse_args_from<I: Iterator<Item = String>>(mut args: I) -> Result<CliArgs, String> {
    let Some(cmd) = args.next() else {
        return Err(usage());
    };
    match cmd.as_str() {
        "--help" | "-h" | "help" => return Ok(CliArgs::simple(Mode::Help)),
        "--version" | "-V" | "version" => return Ok(CliArgs::simple(Mode::Version)),
        _ => {}
    }
    let mut workspace = env::current_dir().map_err(|e| e.to_string())?;
    let mut provider: Option<LlmProvider> = None;
    let mut model: Option<String> = None;
    let mut effort: Option<ReasoningEffort> = None;
    let mut thinking_budget: Option<u64> = None;
    let mut api_base: Option<String> = None;
    let mut allow_custom_auth_host = false;
    let mut trust_workspace_flag = false;
    let mut auto_approve = false;
    let mut allow_unconfined_auto_approve = false;
    let mut ignore_deny = false;
    let mut sandbox_mode: Option<SandboxMode> = None;
    let mut sandbox_network: Option<NetworkPolicy> = None;
    let mut dry_run = false;
    let mut max_steps: Option<i64> = None;
    let mut max_subagents: Option<usize> = None;
    let mut shell_timeout_secs: Option<u64> = None;
    let mut llm_timeout_connect_secs: Option<u64> = None;
    let mut llm_timeout_read_secs: Option<u64> = None;
    let mut save_transcript = None;
    let mut snapshot_dir = None;
    let mut auto_save = false;
    let mut resume_dir = None;
    let mut fork_dir = None;
    let mut truncate_future = false;
    let mut interactive = false;
    let mut snapshot_every: Option<u64> = None;
    let mut max_snapshots: Option<usize> = None;
    let mut bench_models: Option<String> = None;
    let mut bench_verify: Option<String> = None;
    let mut bench_out: Option<PathBuf> = None;
    let mut bench_goal: Option<String> = None;
    let mut bench_runs: Option<usize> = None;
    let mut tick_opt: Option<u64> = None;
    let mut transcript_opt: Option<PathBuf> = None;
    let mut list = false;
    let mut json = false;
    let mut revoke = false;
    let mut check_only = false;
    let mut web_bind: Option<String> = None;
    let mut web_api_key: Option<String> = None;
    let mut web_cors_origin: Option<String> = None;
    let mut web_behind_tls = false;
    let mut web_allowed_hosts: Vec<String> = Vec::new();
    let mut positional = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--workspace" | "-w" => {
                let p = args.next().ok_or("--workspace requires a path")?;
                workspace = PathBuf::from(p);
            }
            "--provider" => {
                let p = args
                    .next()
                    .ok_or("--provider requires `gemini`, `openai` or `anthropic`")?;
                provider = Some(LlmProvider::parse(&p)?);
            }
            "--model" => {
                let m = args.next().ok_or("--model requires a model name")?;
                if m.trim().is_empty() {
                    return Err("--model must not be empty".to_string());
                }
                model = Some(m);
            }
            "--effort" => {
                let e = args
                    .next()
                    .ok_or("--effort requires `low`, `medium`, or `high`")?;
                effort = Some(ReasoningEffort::parse(&e)?);
            }
            "--thinking-budget" => {
                let s = args
                    .next()
                    .ok_or("--thinking-budget requires a token count (0 or >= 1024)")?;
                thinking_budget = Some(parse_thinking_budget(&s)?);
            }
            "--api-base" => {
                let u = args.next().ok_or("--api-base requires a URL")?;
                if u.trim().is_empty() {
                    return Err("--api-base must not be empty".to_string());
                }
                api_base = Some(u);
            }
            "--allow-custom-auth-host" => allow_custom_auth_host = true,
            "--trust-workspace" => trust_workspace_flag = true,
            "--revoke" => revoke = true,
            "--check" => check_only = true,
            "--bind" => {
                let b = args.next().ok_or("--bind requires an `ip:port` address")?;
                if b.trim().is_empty() {
                    return Err("--bind must not be empty".to_string());
                }
                web_bind = Some(b);
            }
            "--api-key" => {
                let k = args.next().ok_or("--api-key requires a key string")?;
                if k.trim().is_empty() {
                    return Err("--api-key must not be empty".to_string());
                }
                web_api_key = Some(k);
            }
            "--cors-origin" => {
                let o = args.next().ok_or("--cors-origin requires an origin URL")?;
                if o.trim().is_empty() {
                    return Err("--cors-origin must not be empty".to_string());
                }
                web_cors_origin = Some(o);
            }
            "--behind-tls" => {
                // FIX-16/36: modo seguro explícito (el proxy termina TLS).
                web_behind_tls = true;
            }
            "--allowed-hosts" => {
                // FIX-17: lista estricta de `Host` permitidos (comas).
                let h = args
                    .next()
                    .ok_or("--allowed-hosts requires a comma-separated host list")?;
                let items: Vec<String> = h
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if items.is_empty() {
                    return Err("--allowed-hosts must not be empty".to_string());
                }
                web_allowed_hosts = items;
            }
            "--auto-approve" => auto_approve = true,
            "--allow-unconfined-auto-approve" => allow_unconfined_auto_approve = true,
            "--ignore-deny" => ignore_deny = true,
            "--sandbox" => {
                let s = args
                    .next()
                    .ok_or("--sandbox requires `off`, `workspace-write`, or `strict-container`")?;
                let parsed = SandboxMode::parse(&s).ok_or_else(|| {
                    format!(
                        "unsupported --sandbox mode `{s}` (expected `off`, `workspace-write`, or `strict-container`)"
                    )
                })?;
                sandbox_mode = Some(parsed);
            }
            "--sandbox-net" => {
                let s = args
                    .next()
                    .ok_or("--sandbox-net requires `offline`, `localhost`, or `unrestricted`")?;
                let parsed = NetworkPolicy::parse(&s).ok_or_else(|| {
                    format!(
                        "unsupported --sandbox-net policy `{s}` (expected `offline`, `localhost`, or `unrestricted`)"
                    )
                })?;
                sandbox_network = Some(parsed);
            }
            "--dry-run" => dry_run = true,
            "--max-steps" => {
                let s = args
                    .next()
                    .ok_or("--max-steps requires a positive integer")?;
                let parsed = s
                    .parse::<i64>()
                    .map_err(|_| "--max-steps must be a positive integer")?;
                if parsed <= 0 {
                    return Err("--max-steps must be > 0".to_string());
                }
                max_steps = Some(parsed);
            }
            "--max-subagents" => {
                let s = args
                    .next()
                    .ok_or("--max-subagents requires a positive integer")?;
                let parsed = s
                    .parse::<usize>()
                    .map_err(|_| "--max-subagents must be a positive integer")?;
                if parsed == 0 {
                    return Err("--max-subagents must be > 0".to_string());
                }
                max_subagents = Some(parsed);
            }
            "--shell-timeout" => {
                let s = args
                    .next()
                    .ok_or("--shell-timeout requires seconds as a positive integer")?;
                let parsed = s
                    .parse::<u64>()
                    .map_err(|_| "--shell-timeout must be a positive integer")?;
                if parsed == 0 {
                    return Err("--shell-timeout must be > 0".to_string());
                }
                shell_timeout_secs = Some(parsed);
            }
            // `FIX-02`: timeouts HTTP de las llamadas a los proveedores LLM
            // (acotados en los tres `post_*`: un proveedor colgado no puede
            // dejar el bucle de sesión bloqueado para siempre en VPS).
            "--llm-timeout-connect" | "--llm-timeout-read" => {
                let is_connect = arg == "--llm-timeout-connect";
                let flag = if is_connect {
                    "--llm-timeout-connect"
                } else {
                    "--llm-timeout-read"
                };
                let s = args
                    .next()
                    .ok_or_else(|| format!("{flag} requires seconds as a positive integer"))?;
                let parsed = s
                    .parse::<u64>()
                    .map_err(|_| format!("{flag} must be a positive integer"))?;
                if parsed == 0 {
                    return Err(format!("{flag} must be > 0"));
                }
                if is_connect {
                    llm_timeout_connect_secs = Some(parsed);
                } else {
                    llm_timeout_read_secs = Some(parsed);
                }
            }
            "--save-transcript" | "--record" => {
                let p = args.next().ok_or("--save-transcript requires a path")?;
                save_transcript = Some(PathBuf::from(p));
            }
            "--snapshot-dir" => {
                let p = args.next().ok_or("--snapshot-dir requires a path")?;
                snapshot_dir = Some(PathBuf::from(p));
            }
            "--auto-save" => auto_save = true,
            "--snapshot-every" => {
                let s = args
                    .next()
                    .ok_or("--snapshot-every requires a positive integer")?;
                let parsed = s
                    .parse::<u64>()
                    .map_err(|_| "--snapshot-every must be a positive integer")?;
                if parsed == 0 {
                    return Err("--snapshot-every must be > 0".to_string());
                }
                snapshot_every = Some(parsed);
            }
            "--max-snapshots" => {
                let s = args
                    .next()
                    .ok_or("--max-snapshots requires a positive integer")?;
                let parsed = s
                    .parse::<usize>()
                    .map_err(|_| "--max-snapshots must be a positive integer")?;
                if parsed == 0 {
                    return Err("--max-snapshots must be > 0".to_string());
                }
                max_snapshots = Some(parsed);
            }
            "--resume" | "-r" => {
                let p = args
                    .next()
                    .ok_or("--resume requires a snapshot directory path")?;
                resume_dir = Some(PathBuf::from(p));
            }
            "--fork-dir" => {
                let p = args.next().ok_or("--fork-dir requires a directory path")?;
                fork_dir = Some(PathBuf::from(p));
            }
            "--truncate-future" => truncate_future = true,
            "--interactive" | "--tui" => interactive = true,
            "--tick" => {
                let t = args.next().ok_or("--tick requires a number")?;
                tick_opt = Some(t.parse::<u64>().map_err(|_| "--tick must be a u64")?);
            }
            "--models" => {
                let m = args
                    .next()
                    .ok_or("--models requires a comma-separated candidate list")?;
                bench_models = Some(m);
            }
            "--verify" => {
                let v = args.next().ok_or("--verify requires a command")?;
                bench_verify = Some(v);
            }
            "--out" => {
                let p = args.next().ok_or("--out requires a path")?;
                bench_out = Some(PathBuf::from(p));
            }
            "--goal" => {
                let g = args.next().ok_or("--goal requires text")?;
                bench_goal = Some(g);
            }
            "--runs" => {
                let s = args.next().ok_or("--runs requires a positive integer")?;
                let parsed = s
                    .parse::<usize>()
                    .map_err(|_| "--runs must be a positive integer")?;
                if parsed == 0 {
                    return Err("--runs must be > 0".to_string());
                }
                bench_runs = Some(parsed);
            }
            "--transcript" => {
                let p = args.next().ok_or("--transcript requires a path")?;
                transcript_opt = Some(PathBuf::from(p));
            }
            "--list" | "-l" => list = true,
            "--json" => json = true,
            "--help" | "-h" => return Ok(CliArgs::simple(Mode::Help)),
            "--version" | "-V" => return Ok(CliArgs::simple(Mode::Version)),
            _ if arg.starts_with('-') => {
                return Err(format!("unknown flag `{arg}`\n\n{}", usage()));
            }
            _ => positional.push(arg),
        }
    }

    let mode = match cmd.as_str() {
        "run" => {
            if positional.is_empty() {
                return Err("run requires a <goal>".to_string());
            }
            Mode::Run(positional.join(" "))
        }
        "chat" => Mode::Chat,
        "replay" => {
            let p = positional
                .into_iter()
                .next()
                .ok_or("replay requires <transcript>")?;
            Mode::Replay(PathBuf::from(p))
        }
        "inspect" => {
            let dir = positional
                .into_iter()
                .next()
                .ok_or("inspect requires <snapshot_dir>")?;
            Mode::Inspect {
                dir: PathBuf::from(dir),
                tick: tick_opt,
                list,
                json,
            }
        }
        "rewind" => {
            let mut it = positional.into_iter();
            let dir = it.next().ok_or("rewind requires <snapshot_dir> <tick>")?;
            let tick_str = it.next().ok_or("rewind requires <tick>")?;
            let tick = tick_str
                .parse::<u64>()
                .map_err(|_| "rewind <tick> must be a u64")?;
            Mode::Rewind {
                dir: PathBuf::from(dir),
                tick,
                transcript: transcript_opt,
            }
        }
        "doctor" => Mode::Doctor {
            snapshot_dir: snapshot_dir
                .clone()
                .or_else(|| positional.into_iter().next().map(PathBuf::from)),
            transcript: transcript_opt,
        },
        "trust" => {
            if let Some(sub) = positional.first().map(|s| s.trim().to_ascii_lowercase()) {
                match sub.as_str() {
                    "list" => list = true,
                    "revoke" => revoke = true,
                    "check" | "status" => check_only = true,
                    "add" | "approve" => {}
                    other => {
                        return Err(format!(
                            "unknown `trust` action `{other}` (expected `add`, `list`, `check`, or `revoke`)"
                        ));
                    }
                }
            }
            Mode::Trust {
                list,
                revoke,
                check: check_only,
            }
        }
        "serve" => Mode::Serve {
            bind: web_bind
                .or_else(|| {
                    env::var("ONYX_WEB_BIND")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_else(|| DEFAULT_WEB_BIND.to_string()),
            api_key: web_api_key.or_else(|| {
                env::var("ONYX_WEB_API_KEY")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            }),
            cors_origin: web_cors_origin.or_else(|| {
                env::var("ONYX_WEB_CORS_ORIGIN")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            }),
            behind_tls: web_behind_tls,
            allowed_hosts: web_allowed_hosts,
        },
        "bench" => Mode::Bench { tick: tick_opt },
        _ => return Err(usage()),
    };

    if resume_dir.is_some() && snapshot_dir.is_none() {
        snapshot_dir = resume_dir.clone();
    }
    let resume_tick = if matches!(mode, Mode::Chat | Mode::Serve { .. }) {
        tick_opt
    } else {
        None
    };

    Ok(CliArgs {
        mode,
        workspace,
        provider,
        model,
        effort,
        thinking_budget,
        api_base,
        allow_custom_auth_host,
        trust_workspace: trust_workspace_flag,
        auto_approve,
        allow_unconfined_auto_approve,
        ignore_deny,
        sandbox_mode,
        sandbox_network,
        dry_run,
        max_steps,
        max_subagents,
        shell_timeout_secs,
        llm_timeout_connect_secs,
        llm_timeout_read_secs,
        save_transcript,
        snapshot_dir,
        auto_save,
        resume_dir,
        resume_tick,
        fork_dir,
        truncate_future,
        interactive,
        snapshot_every,
        max_snapshots,
        bench_models,
        bench_verify,
        bench_out,
        bench_goal,
        bench_runs,
    })
}

fn usage() -> String {
    "Usage:\n  openonyx chat [--workspace <dir>] [--provider <gemini|openai|anthropic>] [--model <name>] [--effort <low|medium|high>] [--thinking-budget <tokens>] [--api-base <url>] [--allow-custom-auth-host] [--trust-workspace] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--auto-approve] [--allow-unconfined-auto-approve] [--ignore-deny] [--max-steps <n>] [--max-subagents <n>] [--shell-timeout <secs>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--auto-save] [--save-transcript <file> | --record <file>] [--snapshot-dir <dir>] [--snapshot-every <n>] [--max-snapshots <n>] [--resume <dir> [--tick <n>] [--fork-dir <dir>] [--truncate-future]]\n  openonyx run <goal> [--workspace <dir>] [--provider <gemini|openai|anthropic>] [--model <name>] [--effort <low|medium|high>] [--thinking-budget <tokens>] [--api-base <url>] [--allow-custom-auth-host] [--trust-workspace] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--auto-approve] [--allow-unconfined-auto-approve] [--ignore-deny] [--max-steps <n>] [--max-subagents <n>] [--shell-timeout <secs>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--auto-save] [--save-transcript <file> | --record <file>] [--snapshot-dir <dir>] [--snapshot-every <n>] [--max-snapshots <n>]\n  openonyx replay <transcript> [--workspace <dir>] [--snapshot-dir <dir>] [--snapshot-every <n>] [--max-snapshots <n>]\n  openonyx inspect <snapshot_dir> [--tick <n>] [--list] [--json]\n  openonyx rewind <snapshot_dir> <tick> [--transcript <file>] [--interactive | --tui] [--fork-dir <dir>] [--truncate-future] [--workspace <dir>] [--provider <gemini|openai|anthropic>] [--model <name>] [--effort <low|medium|high>] [--thinking-budget <tokens>] [--api-base <url>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--allow-custom-auth-host] [--trust-workspace] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--auto-approve] [--allow-unconfined-auto-approve] [--ignore-deny] [--dry-run]\n  openonyx bench --snapshot-dir <dir> --tick <n> --models <list> [--runs <n>] [--goal <text>] [--verify <cmd>] [--out <file.json>] [--max-steps <n>] [--workspace <dir>] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--shell-timeout <secs>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--auto-approve] [--allow-unconfined-auto-approve] [--trust-workspace] [--api-base <url>] [--allow-custom-auth-host] [--effort <low|medium|high>] [--thinking-budget <tokens>]\n  openonyx doctor [--workspace <dir>] [--snapshot-dir <dir>] [--transcript <file>]\n  openonyx trust [--workspace <dir>] [add | list | check | revoke] [--list | --check | --revoke]\n  openonyx serve [--workspace <dir>] [--bind <ip:port>] [--api-key <key>] [--cors-origin <origin>] [--behind-tls] [--allowed-hosts <a,b>] [--provider <gemini|openai|anthropic>] [--model <name>] [--effort <low|medium|high>] [--thinking-budget <tokens>] [--api-base <url>] [--allow-custom-auth-host] [--trust-workspace] [--sandbox <off|workspace-write|strict-container>] [--sandbox-net <offline|localhost|unrestricted>] [--auto-approve] [--allow-unconfined-auto-approve] [--ignore-deny] [--max-steps <n>] [--max-subagents <n>] [--shell-timeout <secs>] [--llm-timeout-connect <secs>] [--llm-timeout-read <secs>] [--auto-save] [--save-transcript <file> | --record <file>] [--snapshot-dir <dir>] [--resume <dir> [--tick <n>] [--fork-dir <dir>] [--truncate-future]]\n  openonyx [--help | -h | --version | -V]".to_string()
}

fn help_text() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let usage_str = usage();
    let body = r#"SUBCOMMANDS:
  chat                     Launch interactive TUI with SSE streaming, diff approvals, F1..F5 views + Ctrl+K palette, Plan/Build toggle, Live Plan, and the TimeFreeze time debugger (Alt+←/→, Ctrl+T, /time, /go, /step, /step-llm, /read, /inject, /graph, !cmd)
  run <goal>               Run a single headless turn toward <goal> and print the final result
  replay <transcript>      Replay a recorded ONYXTR2 transcript offline (0 network calls, 0 disk mutations)
  inspect <snapshot_dir>   Inspect milestone snapshots (snapshots.onyxpack or legacy tick-*.bin) and graph state
  rewind <dir> <tick>      Restore git checkpoints to <tick> (or prior milestone) and replay/continue
  bench                    Multi-model benchmark from an identical snapshot (disposable worktrees + rewind + `--verify`; live `provider:model` or offline `replay:<label>=<file.tr>` candidates; unattended runs use `--auto-approve` — every candidate runs in a throwaway worktree, the root is never touched)
  doctor                   Verify workspace git repository, sandbox, Workspace Trust, MCP servers (`[mcp.servers.*]`), snapshot packs, and transcripts
  trust                    Approve, check, list, or revoke Workspace Trust hashes (`~/.onyx/trusted_workspaces.toml`)
  serve                    Serve embedded mobile-first PWA + JSON/SSE API (`/api/v1/...`) over HTTP/1.1 (0 tokio). TimeFreeze parity: `#tick-pill` opens the amber Time Debugger bar (ephemeral `POST /api/v1/time/scrub`, `409 Conflict` for plain prompts under freeze); non-goal: Sprout/MCP effects are not rewound

OPTIONS:
  -w, --workspace <dir>    Target workspace directory (default: current working directory)
      --provider <name>    LLM backend: `gemini` (headless default), `openai` (OpenAI-compatible / Ollama / vLLM / LM Studio) or `anthropic` (native Messages API). Interactive `chat`/`serve` with no provider flag, no available `[[llm_profiles]]` profile and no credentials start `unconfigured` (0 network calls) and configure via `/llm` or `POST /api/v1/llm/config`
      --model <name>       Model name (defaults: Gemini `__GEMINI_MODEL__`, OpenAI `__OPENAI_MODEL__`, Anthropic `__ANTHROPIC_MODEL__`)
      --effort <level>     Reasoning/thinking effort: `low`, `medium`, or `high` (or `ONYX_EFFORT`); for `anthropic` it maps to a thinking budget (low 2048 / medium 8192 / high 16384) when no explicit budget is set
      --thinking-budget <n>
                            Anthropic extended thinking budget in tokens (`0` = off, or 1024..=60000; or `ANTHROPIC_THINKING_BUDGET`). Raises `max_tokens` above the budget; without it, `--effort` maps to a budget for `anthropic`
      --api-base <url>     Custom API base URL (`http://` allowed on loopback only; remote hosts require `https://`)
      --allow-custom-auth-host
                           Explicit opt-in to send API keys to non-official remote HTTPS `--api-base` hosts (or `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`)
      --trust-workspace    Trust the current workspace's `.onyx/config.toml` and `sprout.toml` in memory for this run
      --bind <ip:port>     HTTP/SSE bind address for `serve` (default: `127.0.0.1:8787`; a non-loopback bind requires an explicit `--api-key` `>= 16` chars and enables exposed/secure mode, as does `--behind-tls`)
      --api-key <key>      API key for `serve` (Bearer token / login modal; generated randomly on loopback if omitted; required, `>= 16` chars, for non-loopback binds)
      --cors-origin <url>  Allow one explicit browser origin for external SPAs (e.g. Svelte dev server; never `*`; exposed mode accepts `https://` only)
      --behind-tls         A TLS-terminating reverse proxy sits in front: enables exposed/secure mode (HSTS, `__Host-`/`Secure` cookies, `https` links) without trusting `X-Forwarded-Proto`
      --allowed-hosts <a,b>
                           Strict allowlist (opt-in) of accepted `Host` header values; a missing or foreign `Host` is rejected with `421 Misdirected Request`
      --auto-approve       Skip interactive approval prompts for mutating tools (`fs_write`, `fs_edit`, `fs_batch_edit`, `fs_delete`, `shell_exec`, `service_*`; `deny` rules in `.onyx/config.toml` still apply and sandbox elevates to `workspace-write` + `offline` unless `--sandbox off`). Refused at startup when the active sandbox does not isolate FS/network (Windows `win32-job` driver), unless `--allow-unconfined-auto-approve`
      --allow-unconfined-auto-approve
                           Explicit opt-out (issue-43): allow `--auto-approve` even when the effective sandbox does not provide kernel FS/network isolation (e.g. Windows `workspace-write` with `win32-job`, badge `env+job (no-FS)`). Without it, startup is refused on that combination
      --ignore-deny        Explicitly bypass `[permissions].deny` rules loaded from `.onyx/config.toml`
      --sandbox <mode>     OS sandbox profile for `shell_exec`: `workspace-write` (default), `strict-container`, or `off`
      --sandbox-net <pol>  Network policy inside sandbox: `offline` (default), `localhost`, or `unrestricted`
      --max-steps <n>      Max agent steps per turn (default: 128 in `chat`, 64 in `run`)
      --max-subagents <n>  Max parallel async subagent worktrees (default: 3, or `ONYX_MAX_SUBAGENTS`)
      --shell-timeout <s>  Timeout in seconds per `shell_exec` command
      --llm-timeout-connect <s>
                           Max seconds to establish the TCP/TLS connection to an LLM provider (default: 30, or `ONYX_LLM_TIMEOUT_CONNECT_SECS`)
      --llm-timeout-read <s>
                           Max seconds between bytes/SSE chunks of the LLM response (default: 120, or `ONYX_LLM_TIMEOUT_READ_SECS`); a silent provider fails with a classified transport error instead of hanging the session (read timeouts are not retried)
      --auto-save          Auto-save snapshots + ONYXTR2 transcript together in `.onyx/vault/<timestamp>_<model>[_<branch|goal>]/` (or `ONYX_AUTO_SAVE=1`)
      --save-transcript <f>, --record <f>
                           Record deterministic `ONYXTR2` transcript (short names go inside `--snapshot-dir`, or `.onyx/vault/unassigned/` if no snapshot dir)
      --snapshot-dir <dir> Save compressed milestone snapshots to `<dir>/snapshots.onyxpack` (short names resolve inside `.onyx/vault/<dir>/`)
      --snapshot-every <n> Also capture periodic snapshots every <n> ticks
      --max-snapshots <n>  Opt-in sliding window retention (keeps `init` + latest `n - 1` milestones)
  -r, --resume <dir>       Resume `chat` from the latest snapshot (or `--tick <n>`) stored in `<dir>`
      --tick <n>           Specific tick to inspect (`inspect`) or resume/fork from (`chat --resume`)
      --fork-dir <dir>     Destination snapshot directory when forking via `chat --resume --tick` or `rewind --interactive`
      --truncate-future    Opt-in: overwrite the source pack in place instead of creating a sibling fork directory
      --interactive, --tui Open interactive TUI after `rewind <dir> <tick>` instead of running headless
  -l, --list               List snapshot milestones (`inspect`) or trusted workspaces (`trust`)
      --check              Check Workspace Trust status without modifying `~/.onyx/trusted_workspaces.toml` (`trust`)
      --revoke             Revoke Workspace Trust for `--workspace` (`trust`)
      --json               Emit machine-readable JSON output (use with `inspect`)
      --transcript <file>  Replay transcript from rewind point (`rewind`) or validate transcript (`doctor`)
      --dry-run            Preview orphaned effects and git rollback plan in `rewind` without modifying files
  -h, --help               Print this help guide and exit 0
  -V, --version            Print openOnyx version and exit 0

TUI CONTROLS & SLASH COMMANDS (chat):
  Enter                    Submit goal, follow-up prompt (queues while busy), or slash command
  /  /  @                  Open live autocomplete popup for slash commands (`/`) or workspace files (`@`)
  Left / Right / Home / End / Delete
                           Edit prompt text with a visible cursor
  Alt+Up / Alt+Down (Ctrl+P / Ctrl+N)
                           Browse prompt input history (preserving unsent draft)
  Ctrl+X                   Clear queued follow-up prompts
  Tab                      Toggle [PLAN] (read-only) and [BUILD] (edits enabled)
  F1..F5                   Switch ephemeral views: F1 Chat · F2 Agents · F3 Sprout · F4 Plan & Diff · F5 Timeline
  Ctrl+K                   Command palette: filter views, LLM slash commands, and agents (Up/Down + Enter)
  Alt+Left / Alt+Right     TimeFreeze: scrub the cursor −1/+1 over available ticks (auto-freezes when looking at the past; amber banner appears)
  Ctrl+T                   TimeFreeze: toggle freeze at the cursor / return to present (ephemeral: RAM only, 0 disk)
  /view <chat|agents|sprout|plan|timeline>
                           Switch views from the prompt (ephemeral: no bus event, no tick, no graph write)
  Ctrl+Tab                 Quick-cycle focused agent (terminal-dependent alias; `F2`/`/agent` work everywhere)
  y / n                    Approve or deny a pending mutating tool diff (only in `F1 Chat`; other views hint to press `F1`)
  Up / Down / PgUp / PgDn / Home / End / Ctrl+U / Ctrl+D
                           Scroll the `Memory & Trace` history panel
  /agent [id|name]         Open agent selector or focus a specific agent by ID or name
  /subagents               List background async subagent worktree jobs and touched files
  /merge <job_id>          Reconcile 3-way and merge a finished async subagent into root
  /discard <job_id>        Cancel and remove an async subagent worktree and temporary branch
  /spawn [--driver <id>] <task>
                          Launch a background subagent worktree job without spending a root turn
  /undo                    Revert the latest reversible git checkpoint (also removes newly created untracked `fs_write` files)
  /rewind [tick]           List milestones or rewind in-place to `<tick>` (forks snapshots safely + restores git tree)
  /fork [name]             Branch snapshots up to the current tick into a sibling directory without mutating the original
  /time                    TimeFreeze: toggle freeze at the current cursor (pause here; ephemeral, 0 disk)
  /go                      TimeFreeze: branch from the cursor if needed and resume at present (`/unfreeze` alias)
  /step [n]                TimeFreeze: advance `n` deterministic ticks with 0 LLM calls (default 1; works frozen)
  /step-llm                TimeFreeze: exactly one LLM turn (gate + branch + re-freeze when it answers)
  /read <path> [a..b]      Read a workspace file (or line range) into memory, 0 tokens, frozen-safe
  /inject <text>           Stage a sealed `user` memory into the timeline, 0 tokens, frozen-safe
  /graph <inspect|drop-mem|edit-mem|set-goal>
                           Inspect or surgically edit the frozen graph (memories by seq, goal) without advancing time; read-only `inspect [agent|mem|ws]`
  ! <cmd>                  Run a deterministic shell command in the sandbox and seal its result (frozen-safe)
                           TimeFreeze non-goal: Sprout/MCP side effects are not rewound
  /compact [focus]         Compact older turns into a verified session summary (creating a `cmd:/compact` milestone)
  /services                Show @TOON v1 status of local processes & containers from `sprout.toml`
  /service <start|stop|logs> <id|all> [tail]
                           Control Sprout services interactively from the TUI
  /trust [status|revoke]   Approve, inspect, or revoke Workspace Trust for the current workspace
  /mode [plan|build|explore]
                           Switch or toggle workspace mode
  /llm (alias /setup)      Open the local LLM setup overlay (provider, model, api_base, effort, RAM-only API key); opens automatically while `unconfigured`
  /profile [id]             List LLM profiles or switch to a registered one (`[[llm_profiles]]`)
  /provider <gemini|openai|anthropic>
                          Hot-swap the LLM provider without restarting the session
  /model <name>             Change the LLM model of the active target (custom model)
  /effort [auto|low|medium|high]
                          Change the reasoning/thinking effort of the active target
  /harness [guided|classic|free]
                          Show or switch the agent harness mode at the next turn boundary
  /new [goal]              Start a fresh agent conversation (optionally passing an immediate <goal>)
  Esc                      Close popup/palette; while TIME FROZEN return to present (without quitting); from F2..F5 back to F1 Chat; in F1 Chat quit cleanly
  Ctrl+C                   Quit cleanly (flushing exit snapshot & transcript if configured)

PROJECT INSTRUCTIONS, SKILLS & SIDE PANELS:
  ONYX.md / AGENTS.md      Loaded from ~/.onyx/ and the workspace root into system instructions
  .onyx/skills/<name>/SKILL.md (also skills/, ~/.onyx/skills/)
                           Discovered as a compact catalog and loaded on demand via `load_skill` (includes `scent` & `rust`)
  [mcp.servers.<name>]     MCP servers from `config.toml` (global `~/.onyx/config.toml` and, if trusted, workspace): `transport = "stdio"` (`command`/`args`/`env`) or `"http"` (`url`/`headers`), `timeout_secs`, `enabled`. Their tools appear as `mcp__<server>__<tool>`, always approval-gated, `Deny` in PLAN/EXPLORE, audited by `openonyx doctor`
  [verify] / [[verify.rules]]
                           Verify-on-Edit: after each successful `fs_edit`/`fs_write`, run the rules whose `glob` matches the edited file (plus Scent-impacted `scope:test` files) in the `shell_exec` sandbox; `[verify]` keys: `on_edit = true` (opt-in), `max_secs` (1..=120, default 20), each `[[verify.rules]]` takes `glob`, `command`, optional `max_secs`. Output is appended as `[verify: PASS|FAIL|BLOCKED]`; workspace rules are subject to Workspace Trust and to `[permissions].deny`
  Live Plan & Services     Right-hand panels (`plan_update` + `sprout.toml`) shown automatically when width >= 100 columns
  User Manual              Full guide available in `docs/manual/index.md`
  Session Vault            `.onyx/vault/<session>/` stores snapshots + `.tr` together (`.onyx/vault/unassigned/` for standalone `.tr`; auto-ignored by Git)

ENVIRONMENT VARIABLES:
  GEMINI_API_KEY, OPENAI_API_KEY, ANTHROPIC_API_KEY, ONYX_API_KEY
  ONYX_PROVIDER            Default provider (`gemini` | `openai` | `anthropic`)
  ONYX_MODEL               Default model override (`ONYX_GEMINI_MODEL`, `OPENAI_MODEL`, `ANTHROPIC_MODEL` as fallbacks)
  ONYX_EFFORT              Default reasoning/thinking effort (`low` | `medium` | `high`; fallbacks: `GEMINI_THINKING_LEVEL`, `OPENAI_REASONING_EFFORT`)
  ONYX_AUTO_SAVE           Enable `--auto-save` by default (`1` | `true` | `yes` | `on`)
  ONYX_ALLOW_CUSTOM_AUTH_HOST
                           Allow sending API keys to custom remote HTTPS `--api-base` hosts (`1` | `true`)
  ONYX_TRUST_FILE          Optional override path for `trusted_workspaces.toml`
  ONYX_MAX_SUBAGENTS       Max parallel async subagent worktrees (default: 3)
  ONYX_WEB_BIND            Default bind address for `openonyx serve` (default: `127.0.0.1:8787`)
  ONYX_WEB_API_KEY         Explicit API key for `openonyx serve` (required when binding non-loopback addresses)
  ONYX_WEB_CORS_ORIGIN     Optional allowed browser origin for external SPAs (e.g. `http://localhost:5173`)
  GEMINI_API_BASE          Custom Gemini API endpoint
  OPENAI_API_BASE / OPENAI_BASE_URL
                           Custom OpenAI-compatible API endpoint
  ANTHROPIC_API_BASE       Custom Anthropic API endpoint (default `https://api.anthropic.com`)
  ANTHROPIC_THINKING_BUDGET
                           Anthropic extended thinking budget in tokens (`0` = off, or 1024..=60000); overrides the `--effort`-derived budget
  ONYX_LLM_TIMEOUT_CONNECT_SECS
                           Max seconds to establish the TCP/TLS connection to an LLM provider (default: 30; `--llm-timeout-connect` takes precedence)
  ONYX_LLM_TIMEOUT_READ_SECS
                           Max seconds between bytes/SSE chunks of the LLM response (default: 120; `--llm-timeout-read` takes precedence); a silent provider fails with a classified transport error instead of hanging the session (read timeouts are not retried)"#
        .replace("__GEMINI_MODEL__", DEFAULT_GEMINI_MODEL)
        .replace("__OPENAI_MODEL__", DEFAULT_OPENAI_MODEL)
        .replace("__ANTHROPIC_MODEL__", DEFAULT_ANTHROPIC_MODEL);

    format!("openOnyx {version} — Deterministic Coding Agent Harness\n\n{usage_str}\n\n{body}")
}

fn allow_custom_auth_host_from_env() -> bool {
    env::var("ONYX_ALLOW_CUSTOM_AUTH_HOST")
        .ok()
        .is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
}

/// `FIX-02`: segundos de timeout desde env, si hay (`ONYX_LLM_TIMEOUT_*_SECS`).
/// `0` o no numérico cuentan como **no fijado** (mismo contrato `> 0` que la
/// CLI, que lo rechaza con error explícito al parsear): nunca se genera
/// `Duration::ZERO` para ureq.
fn llm_timeout_secs_from_env(name: &str) -> Option<u64> {
    env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
}

/// `FIX-02`: timeouts HTTP de los proveedores LLM. Precedencia: CLI
/// (`--llm-timeout-connect` / `--llm-timeout-read`) > env
/// (`ONYX_LLM_TIMEOUT_CONNECT_SECS` / `ONYX_LLM_TIMEOUT_READ_SECS`) >
/// [`LlmTimeouts::DEFAULT`] (connect 30 s / read 120 s). Todo configurable
/// para que CI y tests lo bajen a 1–2 s.
fn resolve_llm_timeouts(cli: &CliArgs) -> LlmTimeouts {
    let connect = cli
        .llm_timeout_connect_secs
        .or_else(|| llm_timeout_secs_from_env("ONYX_LLM_TIMEOUT_CONNECT_SECS"))
        .unwrap_or(LlmTimeouts::DEFAULT.connect.as_secs());
    let read = cli
        .llm_timeout_read_secs
        .or_else(|| llm_timeout_secs_from_env("ONYX_LLM_TIMEOUT_READ_SECS"))
        .unwrap_or(LlmTimeouts::DEFAULT.read.as_secs());
    LlmTimeouts {
        connect: Duration::from_secs(connect),
        read: Duration::from_secs(read),
    }
}

fn resolve_llm_config(
    cli: &CliArgs,
    workspace: &Path,
) -> Result<LlmConfig, Box<dyn std::error::Error>> {
    let timeouts = resolve_llm_timeouts(cli);
    let provider = match cli.provider {
        Some(p) => p,
        None => match env::var("ONYX_PROVIDER") {
            Ok(s) if !s.trim().is_empty() => LlmProvider::parse(&s)?,
            _ => LlmProvider::Gemini,
        },
    };
    let project_instructions = load_project_instructions(workspace);
    let effort = match cli.effort {
        Some(e) => Some(e),
        None => {
            let env_val = env::var("ONYX_EFFORT")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| match provider {
                    LlmProvider::Gemini => env::var("GEMINI_THINKING_LEVEL")
                        .ok()
                        .filter(|s| !s.trim().is_empty()),
                    LlmProvider::OpenAi => env::var("OPENAI_REASONING_EFFORT")
                        .ok()
                        .filter(|s| !s.trim().is_empty()),
                    // Anthropic: el thinking lo gobierna `--thinking-budget` /
                    // `ANTHROPIC_THINKING_BUDGET` (no hay env de effort).
                    LlmProvider::Anthropic => None,
                });
            match env_val {
                Some(raw) => Some(ReasoningEffort::parse(&raw)?),
                None => None,
            }
        }
    };

    let allow_custom_auth_host = cli.allow_custom_auth_host || allow_custom_auth_host_from_env();

    // `REQ-04.2`: presupuesto explícito de extended thinking, resuelto una vez
    // antes del match (ver [`resolve_thinking_budget`]).
    let thinking_budget = resolve_thinking_budget(cli)?;

    match provider {
        LlmProvider::Gemini => {
            let api_key = env::var("GEMINI_API_KEY")
                .or_else(|_| env::var("ONYX_API_KEY"))
                .map_err(|_| "GEMINI_API_KEY environment variable is not set")?;
            let model = cli
                .model
                .clone()
                .or_else(|| env::var("ONYX_MODEL").ok().filter(|s| !s.trim().is_empty()))
                .or_else(|| {
                    env::var("ONYX_GEMINI_MODEL")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());
            let raw_api_base = cli
                .api_base
                .clone()
                .or_else(|| env::var("GEMINI_API_BASE").ok())
                .filter(|s| !s.trim().is_empty());
            let api_base = match raw_api_base {
                Some(raw) => Some(validate_api_base(
                    provider,
                    &raw,
                    !api_key.trim().is_empty(),
                    allow_custom_auth_host,
                )?),
                None => None,
            };
            Ok(LlmConfig {
                provider,
                harness: LlmHarness::Classic,
                api_key,
                model,
                effort,
                context_tokens: None,
                pricing: None,
                thinking_budget,
                api_base,
                project_instructions,
                timeouts,
            })
        }
        LlmProvider::OpenAi => {
            let raw_api_base = cli
                .api_base
                .clone()
                .or_else(|| env::var("OPENAI_API_BASE").ok())
                .or_else(|| env::var("OPENAI_BASE_URL").ok())
                .filter(|s| !s.trim().is_empty());
            let api_key = match env::var("OPENAI_API_KEY").or_else(|_| env::var("ONYX_API_KEY")) {
                Ok(k) => k,
                Err(_) if raw_api_base.is_some() => String::new(),
                Err(_) => return Err("OPENAI_API_KEY environment variable is not set".into()),
            };
            let api_base = match raw_api_base {
                Some(raw) => Some(validate_api_base(
                    provider,
                    &raw,
                    !api_key.trim().is_empty(),
                    allow_custom_auth_host,
                )?),
                None => None,
            };
            let model = cli
                .model
                .clone()
                .or_else(|| env::var("ONYX_MODEL").ok().filter(|s| !s.trim().is_empty()))
                .or_else(|| {
                    env::var("OPENAI_MODEL")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_else(|| DEFAULT_OPENAI_MODEL.to_string());
            Ok(LlmConfig {
                provider,
                harness: LlmHarness::Classic,
                api_key,
                model,
                effort,
                context_tokens: None,
                pricing: None,
                thinking_budget,
                api_base,
                project_instructions,
                timeouts,
            })
        }
        LlmProvider::Anthropic => {
            let raw_api_base = cli
                .api_base
                .clone()
                .or_else(|| env::var("ANTHROPIC_API_BASE").ok())
                .filter(|s| !s.trim().is_empty());
            let api_key = env::var("ANTHROPIC_API_KEY")
                .or_else(|_| env::var("ONYX_API_KEY"))
                .map_err(|_| "ANTHROPIC_API_KEY environment variable is not set")?;
            let api_base = match raw_api_base {
                Some(raw) => Some(validate_api_base(
                    provider,
                    &raw,
                    !api_key.trim().is_empty(),
                    allow_custom_auth_host,
                )?),
                None => None,
            };
            let model = cli
                .model
                .clone()
                .or_else(|| env::var("ONYX_MODEL").ok().filter(|s| !s.trim().is_empty()))
                .or_else(|| {
                    env::var("ANTHROPIC_MODEL")
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_else(|| DEFAULT_ANTHROPIC_MODEL.to_string());
            Ok(LlmConfig {
                provider,
                harness: LlmHarness::Classic,
                api_key,
                model,
                effort,
                context_tokens: None,
                pricing: None,
                thinking_budget,
                api_base,
                project_instructions,
                timeouts,
            })
        }
    }
}

/// `REQ-04.2`: presupuesto explícito de extended thinking, resuelto una vez antes
/// de construir el `LlmConfig`: la CLI manda; el env (`ANTHROPIC_THINKING_BUDGET`)
/// se valida con el mismo contrato (`0` = off, >= 1024, <= 60000) y un valor
/// inválido es **error duro** (mismo trato que el flag CLI). Se puebla en los tres
/// proveedores para conservarlo en caliente (`/provider anthropic`).
fn resolve_thinking_budget(cli: &CliArgs) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    match cli.thinking_budget {
        Some(value) => Ok(Some(value)),
        None => env::var("ANTHROPIC_THINKING_BUDGET")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|raw| parse_thinking_budget(&raw))
            .transpose()
            .map_err(Into::into),
    }
}

/// Resolución interactiva para `openonyx chat` y `openonyx serve`
/// (`add-llm-setup-manager`):
/// - Si el usuario especificó `--provider` o `ONYX_PROVIDER`, aplica la misma
///   resolución estricta que [`resolve_llm_config`].
/// - Si no especificó proveedor, busca primero un perfil `[[llm_profiles]]`
///   disponible, o un proveedor cuyas credenciales de entorno existan realmente
///   (`GEMINI_API_KEY`, `OPENAI_API_KEY`/`OPENAI_API_BASE`, `ANTHROPIC_API_KEY`).
/// - Si no hay nada configurado, **no asume Gemini ni falla al arrancar**:
///   devuelve `None` para iniciar en estado `unconfigured` con el menú de
///   configuración centralizado.
fn resolve_llm_config_interactive(
    cli: &CliArgs,
    workspace: &Path,
    profiles: &[onyx_workspace::LlmProfileConfig],
) -> Result<(Option<LlmConfig>, LlmTimeouts, String), Box<dyn std::error::Error>> {
    let timeouts = resolve_llm_timeouts(cli);
    let project_instructions = load_project_instructions(workspace);
    let allow_custom_auth_host = cli.allow_custom_auth_host || allow_custom_auth_host_from_env();

    let explicit_provider = cli.provider.is_some()
        || env::var("ONYX_PROVIDER")
            .ok()
            .is_some_and(|s| !s.trim().is_empty());
    if explicit_provider {
        let cfg = resolve_llm_config(cli, workspace)?;
        return Ok((Some(cfg), timeouts, project_instructions));
    }

    let apply_cli_overrides =
        |mut cfg: LlmConfig| -> Result<LlmConfig, Box<dyn std::error::Error>> {
            cfg.timeouts = timeouts;
            if let Some(m) = cli
                .model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                cfg.model = m.to_string();
            }
            if let Some(e) = cli.effort {
                cfg.effort = Some(e);
            }
            // Los flags de CLI que afectan al transporte/thinking no se pierden
            // cuando el perfil se autodetecta: `--thinking-budget` / env Anthropic y
            // `--api-base` explícito prevalecen sobre el perfil.
            if let Some(budget) = resolve_thinking_budget(cli)? {
                cfg.thinking_budget = Some(budget);
            }
            if let Some(raw) = cli
                .api_base
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let has_key = !cfg.api_key.trim().is_empty();
                cfg.api_base = Some(validate_api_base(
                    cfg.provider,
                    raw,
                    has_key,
                    allow_custom_auth_host,
                )?);
            }
            Ok(cfg)
        };

    // 1. Si hay algún perfil `[[llm_profiles]]` ya disponible en el entorno, usarlo.
    let probe = LlmProfileHandle::new_unconfigured(
        profiles,
        allow_custom_auth_host,
        project_instructions.clone(),
    );

    // 1a. Memoria no secreta del selector (`~/.onyx/llm_state.json`): si el
    // último objetivo recordado puede arrancar, tiene prioridad sobre el orden
    // del fichero de perfiles. La API key nunca se guarda.
    let remembered = crate::llm_profile::load_remembered_llm();
    if let Some(rem) = remembered.as_ref() {
        if let Some(pid) = rem.profile_id.as_deref() {
            if !matches!(pid, "custom" | "default" | "unconfigured") {
                if let Ok(target) = probe.switch_profile(pid) {
                    let cfg = apply_cli_overrides(llm_config_from_target(&target))?;
                    return Ok((Some(cfg), timeouts, project_instructions));
                }
            }
        }
        let provider = LlmProvider::parse(&rem.provider).ok();
        let model = rem.model.trim();
        if let Some(provider) = provider {
            if !model.is_empty() {
                let raw_base = rem
                    .api_base
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|base| crate::llm_profile::normalize_api_base(provider, base));
                let env_hint = rem
                    .api_key_env
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let key = env_hint
                    .and_then(|name| env::var(name).ok())
                    .filter(|k| !k.trim().is_empty())
                    .or_else(|| {
                        crate::llm_profile::env_key_for_base(provider, raw_base.as_deref())
                    });
                let local_base = provider == LlmProvider::OpenAi
                    && raw_base.as_deref().is_some_and(|base| {
                        crate::llm_profile::is_loopback_host(crate::llm_profile::api_base_host(
                            base,
                        ))
                    });
                if let Some(api_key) = key.or_else(|| local_base.then(String::new)) {
                    // The state file is user-writable: re-validate the remembered
                    // endpoint with the same anti-exfiltration rules before using it.
                    let validated_base = match raw_base {
                        Some(raw) => crate::llm_profile::validate_api_base(
                            provider,
                            &raw,
                            !api_key.trim().is_empty(),
                            allow_custom_auth_host,
                        )
                        .ok()
                        .map(Some),
                        None => Some(None),
                    };
                    if let Some(validated_base) = validated_base {
                        let effort = rem
                            .effort
                            .as_deref()
                            .and_then(|e| ReasoningEffort::parse(e).ok());
                        let candidate = LlmConfig {
                            provider,
                            harness: LlmHarness::Classic,
                            api_key,
                            model: model.to_string(),
                            effort,
                            context_tokens: None,
                            pricing: None,
                            thinking_budget: None,
                            api_base: validated_base,
                            project_instructions: project_instructions.clone(),
                            timeouts,
                        };
                        if let Ok(cfg) = apply_cli_overrides(candidate) {
                            return Ok((Some(cfg), timeouts, project_instructions));
                        }
                    }
                }
            }
        }
    }

    let first_available = probe
        .public_snapshot()
        .profiles
        .into_iter()
        .find(|p| p.available);
    if let Some(entry) = first_available {
        if let Ok(target) = probe.switch_profile(&entry.id) {
            let cfg = apply_cli_overrides(llm_config_from_target(&target))?;
            return Ok((Some(cfg), timeouts, project_instructions));
        }
    }

    // 2. Autodetección honesta de credenciales presentes en el entorno (sin
    //    imponer Gemini por defecto si no existe GEMINI_API_KEY).
    let detected = if env::var("GEMINI_API_KEY")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
    {
        Some(LlmProvider::Gemini)
    } else if env::var("OPENAI_API_KEY")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
        || env::var("OPENAI_API_BASE")
            .ok()
            .is_some_and(|s| !s.trim().is_empty())
        || env::var("OPENAI_BASE_URL")
            .ok()
            .is_some_and(|s| !s.trim().is_empty())
    {
        Some(LlmProvider::OpenAi)
    } else if env::var("ANTHROPIC_API_KEY")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
    {
        Some(LlmProvider::Anthropic)
    } else if cli
        .api_base
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        Some(LlmProvider::OpenAi)
    } else {
        None
    };

    if let Some(provider) = detected {
        let mut cli_with_provider = cli.clone();
        cli_with_provider.provider = Some(provider);
        let cfg = resolve_llm_config(&cli_with_provider, workspace)?;
        return Ok((Some(cfg), timeouts, project_instructions));
    }

    // Presets whose env var is set but whose key lives under a provider-specific
    // name (OpenRouter / OpenCode Go): start with the preset endpoint and its
    // default model instead of leaving the session unconfigured.
    for preset_id in ["openrouter", "opencode-go"] {
        let Some(preset) = crate::llm_catalog::preset_by_id(preset_id) else {
            continue;
        };
        let Some(env_name) = preset.env_hint else {
            continue;
        };
        let Some(key) = env::var(env_name).ok().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let Ok(provider) = LlmProvider::parse(preset.provider) else {
            continue;
        };
        let api_base = match preset.api_base {
            Some(raw) => Some(validate_api_base(
                provider,
                raw,
                true,
                allow_custom_auth_host,
            )?),
            None => None,
        };
        let candidate = LlmConfig {
            provider,
            harness: LlmHarness::Classic,
            api_key: key,
            model: preset
                .default_model
                .unwrap_or_else(|| provider.default_model())
                .to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base,
            project_instructions: project_instructions.clone(),
            timeouts,
        };
        let cfg = apply_cli_overrides(candidate)?;
        return Ok((Some(cfg), timeouts, project_instructions));
    }

    Ok((None, timeouts, project_instructions))
}

/// Configuración LLM **leniente** para `replay`/`rewind --transcript`
/// (`SDD-03` Fase 2): no se hace ninguna llamada LLM — solo se debe reproducir el
/// estado modal `ws.llm.*`. Misma precedencia que [`resolve_llm_config`]
/// (provider/modelo/esfuerzo/`api_base`) pero **sin credenciales**: una API key
/// ausente no bloquea el replay.
fn resolve_replay_llm_config(cli: &CliArgs) -> Result<LlmConfig, Box<dyn std::error::Error>> {
    let provider = match cli.provider {
        Some(p) => p,
        None => match env::var("ONYX_PROVIDER") {
            Ok(s) if !s.trim().is_empty() => LlmProvider::parse(&s)?,
            _ => LlmProvider::Gemini,
        },
    };
    let model = cli
        .model
        .clone()
        .or_else(|| env::var("ONYX_MODEL").ok().filter(|s| !s.trim().is_empty()))
        .or_else(|| match provider {
            LlmProvider::Gemini => env::var("ONYX_GEMINI_MODEL")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            LlmProvider::OpenAi => env::var("OPENAI_MODEL")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            LlmProvider::Anthropic => env::var("ANTHROPIC_MODEL")
                .ok()
                .filter(|s| !s.trim().is_empty()),
        })
        .unwrap_or_else(|| provider.default_model().to_string());
    // Misma precedencia que [`resolve_llm_config`]: `--effort` de CLI primero — el
    // sellado de tick 0 del replay debe igualar al de la sesión en vivo.
    let effort = match cli.effort {
        Some(e) => Some(e),
        None => env::var("ONYX_EFFORT")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| match provider {
                LlmProvider::Gemini => env::var("GEMINI_THINKING_LEVEL")
                    .ok()
                    .filter(|s| !s.trim().is_empty()),
                LlmProvider::OpenAi => env::var("OPENAI_REASONING_EFFORT")
                    .ok()
                    .filter(|s| !s.trim().is_empty()),
                // Anthropic: el thinking lo gobierna `--thinking-budget` /
                // `ANTHROPIC_THINKING_BUDGET` (no hay env de effort).
                LlmProvider::Anthropic => None,
            })
            .and_then(|raw| ReasoningEffort::parse(&raw).ok()),
    };
    let raw_api_base = cli.api_base.clone().or_else(|| {
        provider
            .api_base_envs()
            .iter()
            .find_map(|v| env::var(*v).ok())
            .filter(|s| !s.trim().is_empty())
    });
    let allow_custom_auth_host = cli.allow_custom_auth_host || allow_custom_auth_host_from_env();
    let api_base = match raw_api_base {
        Some(raw) => Some(validate_api_base(
            provider,
            &raw,
            false,
            allow_custom_auth_host,
        )?),
        None => None,
    };
    Ok(LlmConfig {
        provider,
        harness: LlmHarness::Classic,
        api_key: String::new(),
        model,
        effort,
        context_tokens: None,
        pricing: None,
        thinking_budget: None,
        api_base,
        project_instructions: String::new(),
        // Replay: 0 llamadas HTTP - los timeouts no aplican.
        timeouts: LlmTimeouts::default(),
    })
}

fn build_sync_responder(
    llm: &LlmConfig,
    telemetry: Option<SessionTelemetryHandle>,
    driver_ids: &[String],
    mcp_schemas: &Arc<Vec<ToolSchema>>,
) -> Box<dyn Responder> {
    let ctx_cfg =
        TieredContextConfig::for_model_with_limits(&llm.model, llm.context_tokens, llm.pricing);
    match llm.provider {
        LlmProvider::Gemini => {
            let mut r = GeminiResponder::new(llm.api_key.clone(), llm.model.clone())
                .with_api_base(llm.api_base.clone())
                .with_project_instructions(llm.project_instructions.clone())
                .with_context_config(ctx_cfg)
                .with_harness(llm.harness)
                .with_effort(llm.effort)
                .with_llm_timeouts(llm.timeouts)
                .with_external_driver_ids(driver_ids.to_vec())
                .with_mcp_schemas(Arc::clone(mcp_schemas));
            if let Some(tel) = telemetry {
                r = r.with_telemetry(tel);
            }
            Box::new(r)
        }
        LlmProvider::OpenAi => {
            let mut r = OpenAiResponder::new(llm.api_key.clone(), llm.model.clone())
                .with_api_base(llm.api_base.clone())
                .with_project_instructions(llm.project_instructions.clone())
                .with_context_config(ctx_cfg)
                .with_harness(llm.harness)
                .with_effort(llm.effort)
                .with_llm_timeouts(llm.timeouts)
                .with_external_driver_ids(driver_ids.to_vec())
                .with_mcp_schemas(Arc::clone(mcp_schemas));
            if let Some(tel) = telemetry {
                r = r.with_telemetry(tel);
            }
            Box::new(r)
        }
        LlmProvider::Anthropic => {
            let mut r = AnthropicResponder::new(llm.api_key.clone(), llm.model.clone())
                .with_api_base(llm.api_base.clone())
                .with_project_instructions(llm.project_instructions.clone())
                .with_context_config(ctx_cfg)
                .with_harness(llm.harness)
                .with_effort(llm.effort)
                .with_thinking_budget(llm.thinking_budget)
                .with_llm_timeouts(llm.timeouts)
                .with_external_driver_ids(driver_ids.to_vec())
                .with_mcp_schemas(Arc::clone(mcp_schemas));
            if let Some(tel) = telemetry {
                r = r.with_telemetry(tel);
            }
            Box::new(r)
        }
    }
}

/// `LlmConfig` desde un objetivo de despacho congelado (subagentes pinneados,
/// `SDD-03` Fase 2).
fn llm_config_from_target(target: &ResolvedLlmTarget) -> LlmConfig {
    LlmConfig {
        provider: target.provider,
        harness: target.harness,
        api_key: target.api_key.clone(),
        model: target.model.clone(),
        effort: target.effort,
        context_tokens: target.context_tokens,
        pricing: target.pricing,
        thinking_budget: target.thinking_budget,
        api_base: target.api_base.clone(),
        project_instructions: target.project_instructions.to_string(),
        // El objetivo congelado no lleva timeouts (son de sesión, no de
        // perfil): lo aplica [`pin_subagent_responder_factory`] con los de
        // la sesión de arranque.
        timeouts: LlmTimeouts::default(),
    }
}

/// Fábrica pinneada de subagentes (`SDD-03` Fase 2): `spawn_job` la invoca
/// **síncrono en el hilo principal** (congela el objetivo LLM activo en ese
/// instante) y devuelve la fábrica interna que el worker thread usa para
/// construir su `Responder` — un cambio en caliente posterior no aplica a un
/// subagente ya lanzado.
fn pin_subagent_responder_factory(
    handle: LlmProfileHandle,
    timeouts: LlmTimeouts,
) -> PinnedResponderFactory {
    Arc::new(move || {
        // En arranque interactivo `unconfigured` (`chat`/`serve`) el objetivo
        // activo es un marcador OpenAI con modelo y clave vacíos: sin este
        // guard, un `/spawn` construiría un `OpenAiResponder` contra
        // `api.openai.com` y rompería la promesa de 0 sockets mientras no hay
        // proveedor configurado. Igual que el driver principal, respondemos
        // con un mensaje accionable y sin red.
        if !handle.is_configured() {
            return Box::new(|| -> Box<dyn Responder> {
                Box::new(|req: &AgentView| {
                    Some(Reply::done(
                        req.agent,
                        req.request,
                        "No LLM provider is configured yet. Open Session -> LLM (Web UI) or `/llm` (TUI) to select a profile or enter a provider, model, and session API key.",
                    ))
                })
            });
        }
        let target = handle.active_target();
        // El objetivo congelado no lleva timeouts (son de sesión): se aplican
        // los de la sesión de arranque (`FIX-02`).
        let mut llm = llm_config_from_target(&target);
        llm.timeouts = timeouts;
        Box::new(move || build_sync_responder(&llm, None, &[], &Arc::default()))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ChatResumePlan {
    target_tick: u64,
    active_snapshot_dir: PathBuf,
    branched_from: Option<PathBuf>,
}

fn prepare_chat_resume(
    resume_path: &Path,
    requested_tick: Option<u64>,
    fork_dir: Option<&Path>,
    truncate_future: bool,
    workspace: &Path,
    config: &AgentConfig,
    explicit_snapshot_dir: Option<&Path>,
) -> Result<ChatResumePlan, Box<dyn std::error::Error>> {
    let store = PackSnapshotStore::new(resume_path);
    let latest = store
        .latest_tick()
        .ok_or_else(|| format!("no snapshots found in `{}`", resume_path.display()))?;
    let target_tick = match requested_tick {
        Some(req) => store.resolve_tick_or_floor(req).ok_or_else(|| {
            format!(
                "no snapshots found in `{}` at or before tick {req}",
                resume_path.display()
            )
        })?,
        None => latest,
    };
    if let Some(req) = requested_tick {
        if target_tick != req {
            println!(
                "[openOnyx resume] requested tick {req} is not a milestone; resolving to prior milestone tick {target_tick}"
            );
        }
    }

    let has_future = latest > target_tick;
    if has_future {
        reconcile_rewind_effects(workspace, resume_path, target_tick, config, false)?;
    }

    let (active_snapshot_dir, branched_from) = if let Some(fd) = fork_dir {
        let report = fork_pack_until_tick(resume_path, fd, target_tick)?;
        println!(
            "[openOnyx fork] copied {} milestone(s) (<= tick {}) into `{}` (original `{}` preserved)",
            report.copied_snapshots,
            report.resolved_tick,
            report.dest_dir.display(),
            report.source_dir.display()
        );
        (report.dest_dir, Some(resume_path.to_path_buf()))
    } else if has_future {
        if truncate_future {
            let report = truncate_pack_until_tick(resume_path, target_tick)?;
            println!(
                "[openOnyx resume --truncate-future] truncated `{}` to {} milestone(s) (<= tick {})",
                report.dest_dir.display(),
                report.copied_snapshots,
                report.resolved_tick
            );
            (resume_path.to_path_buf(), None)
        } else {
            let dest = default_fork_dir(resume_path, target_tick, None);
            let report = fork_pack_until_tick(resume_path, &dest, target_tick)?;
            println!(
                "[openOnyx fork] branched {} milestone(s) (<= tick {}) into `{}` (original `{}` preserved)",
                report.copied_snapshots,
                report.resolved_tick,
                report.dest_dir.display(),
                report.source_dir.display()
            );
            (report.dest_dir, Some(resume_path.to_path_buf()))
        }
    } else {
        (
            explicit_snapshot_dir.unwrap_or(resume_path).to_path_buf(),
            None,
        )
    };

    Ok(ChatResumePlan {
        target_tick,
        active_snapshot_dir,
        branched_from,
    })
}

fn print_vault_summary(
    workspace: &Path,
    opts: &SessionOptions,
    shared_store: Option<&SharedPackStore>,
) {
    let active_snap = shared_store
        .map(SharedPackStore::current_dir)
        .or_else(|| opts.snapshot_dir.clone());
    if active_snap.is_none() && opts.save_transcript.is_none() {
        return;
    }
    let mut parts = Vec::new();
    if let Some(ref dir) = active_snap {
        parts.push(format!("snapshots={}", dir.display()));
    }
    if let Some(ref tr) = opts.save_transcript {
        parts.push(format!("transcript={}", tr.display()));
    }
    println!("[openOnyx vault] {}", parts.join(" · "));
    if let Some(ref dir) = active_snap {
        if let Some(label) = session_display_label(workspace, dir) {
            if dir.starts_with(vault::vault_root(workspace)) {
                println!("[openOnyx vault] resume with: openonyx chat --resume {label}");
            }
        }
    }
}

fn resolve_max_subagents(cli: Option<usize>) -> usize {
    cli.or_else(|| {
        env::var(ONYX_MAX_SUBAGENTS_ENV)
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
    })
    .unwrap_or(DEFAULT_MAX_CONCURRENT_SUBAGENTS)
    .max(1)
}

#[allow(clippy::too_many_arguments)]
fn launch_interactive_chat(
    cli: &CliArgs,
    policy: &WorkspacePolicy,
    tools: WorkspaceTools,
    base_config: &AgentConfig,
    base_opts: &SessionOptions,
    resume_override: Option<(&Path, Option<u64>)>,
    driver_ids: &[String],
    mcp_schemas: &Arc<Vec<ToolSchema>>,
    mcp_tool_names: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    // `FIX-93`: sin TTY (pipe, CI, `chat < file`) fallar enseguida con un
    // mensaje accionable, no con el `Os { code: 6, .. }` opaco de raw mode.
    if !std::io::stdout().is_terminal() {
        let msg = "`openonyx chat` requires an interactive terminal (TTY); run it from a real \
                   terminal, or use `openonyx run \"<goal>\"` (headless) / `openonyx serve` \
                   (web UI) for non-interactive use";
        return Err(msg.to_string().into());
    }
    let (opt_llm, llm_timeouts, project_instructions) =
        resolve_llm_config_interactive(cli, &cli.workspace, policy.llm_profiles())?;
    // `SDD-03` Fase 2 + `add-llm-setup-manager`: registro de perfiles + objetivo LLM
    // dinámico (arranca `unconfigured` si no se especificó ningún provider/perfil).
    let allow_custom_auth_host = cli.allow_custom_auth_host || allow_custom_auth_host_from_env();
    let profile_handle = match &opt_llm {
        Some(llm) => LlmProfileHandle::new(llm, policy.llm_profiles(), allow_custom_auth_host),
        None => LlmProfileHandle::new_unconfigured(
            policy.llm_profiles(),
            allow_custom_auth_host,
            project_instructions,
        ),
    };
    let startup_target = profile_handle.active_target();
    let startup_model = if profile_handle.is_configured() {
        startup_target.model.clone()
    } else {
        "unconfigured".to_string()
    };
    let startup_effort = if profile_handle.is_configured() {
        startup_target.effort
    } else {
        None
    };
    let ctx_cfg = TieredContextConfig::for_model_with_limits(
        &startup_model,
        startup_target.context_tokens,
        startup_target.pricing,
    );
    let telemetry = SessionTelemetryHandle::new_with_limits(
        &startup_model,
        startup_target.is_local_endpoint,
        startup_target.context_tokens,
        startup_target.pricing,
    );
    let checkpoints = PendingCheckpoints::default();
    let chat_config = AgentConfig {
        default_max_steps: cli.max_steps.unwrap_or(128),
        default_timeout_ticks: 512,
        ..base_config.clone()
    };

    let resolved_fork_dir = cli
        .fork_dir
        .as_deref()
        .map(|fd| resolve_fork_dir(&cli.workspace, fd));
    let explicit_snap_raw =
        if resume_override.is_some() && cli.resume_dir.as_deref() == cli.snapshot_dir.as_deref() {
            None
        } else {
            cli.snapshot_dir.as_deref()
        };
    let explicit_snap_resolved = explicit_snap_raw.map(|d| {
        if vault::is_explicit_path(d) {
            d.to_path_buf()
        } else {
            vault::vault_root(&cli.workspace).join(d)
        }
    });

    let mut effective_opts = base_opts.clone();
    let resume_plan = match resume_override {
        Some((raw_dir, tick)) => {
            let resolved_dir = resolve_read_snapshot_dir(&cli.workspace, raw_dir);
            if resolved_fork_dir
                .as_deref()
                .is_some_and(|p| p.starts_with(vault::vault_root(&cli.workspace)))
                || resolved_dir.starts_with(vault::vault_root(&cli.workspace))
            {
                ensure_vault_gitignore(&cli.workspace)?;
            }
            let plan = prepare_chat_resume(
                &resolved_dir,
                tick,
                resolved_fork_dir.as_deref(),
                cli.truncate_future,
                &cli.workspace,
                &chat_config,
                explicit_snap_resolved.as_deref(),
            )?;
            effective_opts.snapshot_dir = Some(plan.active_snapshot_dir.clone());
            effective_opts.save_step_snapshots = true;
            Some(plan)
        }
        None => None,
    };

    let auto_save = cli.auto_save || auto_save_from_env();
    let resolved_storage = resolve_write_storage(
        &cli.workspace,
        if resume_plan.is_some() {
            None
        } else {
            cli.snapshot_dir.as_deref()
        },
        cli.save_transcript.as_deref(),
        resume_plan
            .as_ref()
            .map(|p| p.active_snapshot_dir.as_path()),
        auto_save,
        Some(&startup_model),
        None,
        SystemTime::now(),
    );
    if resolved_storage.uses_vault {
        ensure_vault_gitignore(&cli.workspace)?;
    }
    effective_opts.snapshot_dir = resolved_storage.snapshot_dir.clone();
    effective_opts.save_transcript = resolved_storage.save_transcript.clone();
    effective_opts.save_step_snapshots = effective_opts.snapshot_dir.is_some();

    let shared_store = effective_opts
        .snapshot_dir
        .as_ref()
        .map(|d| SharedPackStore::new(d, effective_opts.max_snapshots));
    // `SDD-07` Fase 1: motor del depurador temporal (ring RAM + gate `frozen`),
    // compartido por el bucle de sesión y el `DynamicLlmDriver`.
    let time_debug = TimeDebugState::new(shared_store.clone());
    let time_debug_store = TimeDebugSnapshotStore::new(shared_store.clone(), time_debug.ring_arc());
    let pending_action = PendingSessionAction::new();
    let pending_notes = PendingSystemNotes::new();
    let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
    let bridge_ready = Arc::new(AtomicBool::new(false));
    let mut sub_llm = llm_config_from_target(&startup_target);
    sub_llm.timeouts = llm_timeouts;
    // Los workers de subagente no llaman a `spawn_subagent` (sin recursión): sin driver ids
    // ni MCP (los subagentes no reciben tools `mcp__*` en su spec).
    let sub_factory: ResponderFactory =
        Arc::new(move || build_sync_responder(&sub_llm, None, &[], &Arc::default()));
    let sub_manager = SubagentManager::new(policy.clone(), 1, sub_factory)
        .with_pinned_responder_factory(pin_subagent_responder_factory(
            profile_handle.clone(),
            llm_timeouts,
        ))
        .with_max_concurrent(resolve_max_subagents(cli.max_subagents))
        .with_ready_flag(Arc::clone(&bridge_ready))
        .with_root_tools(tools.clone());
    let sub_handle = SubagentHandle::new(sub_manager);
    let mut spawner = CommandSpawnerSystem::new(cli.auto_approve)
        .with_max_steps(chat_config.default_max_steps)
        .with_mcp_tool_names(mcp_tool_names.to_vec())
        .with_mode_handle(mode_handle.clone())
        .with_sprout(tools.sprout().clone())
        // `SDD-04` 4C-audit: `/compact` limpia `seen_reads`.
        .with_tools(tools.clone())
        .with_workspace_root(cli.workspace.clone())
        .with_pending_action(pending_action.clone())
        .with_pending_notes(pending_notes.clone())
        .with_subagents(sub_handle.clone())
        .with_llm_profile(profile_handle.clone())
        .with_telemetry(telemetry.clone());
    if !policy.trust.is_fully_trusted() {
        let mut msg = format!(
            "[Workspace Trust: {}] Project `allow` rules, `[sandbox]`/`[impact]` relaxations, and `sprout.toml` execution are blocked until you run `/trust` or `openonyx trust`.",
            policy.trust.status_label()
        );
        if cli.workspace.join("ONYX.md").is_file() || cli.workspace.join("AGENTS.md").is_file() {
            msg.push_str(" Note: workspace ONYX.md/AGENTS.md instructions are active while mutations remain gated.");
        }
        pending_notes.push(msg);
    }
    if let Some(store) = shared_store.clone() {
        spawner = spawner.with_snapshot_store(store);
    }

    let (mut host, ws_vocab) = build_host_with_shared_store(
        1,
        chat_config.clone(),
        &effective_opts,
        Some(Box::new(spawner)),
        Some(checkpoints.clone()),
        shared_store.clone(),
        Some(time_debug_store),
    )?;

    if let Some(plan) = &resume_plan {
        host.request_restore(&plan.target_tick.to_string());
        host.step(&mut HeadlessDriver::new());
        host.set_tick(plan.target_tick.saturating_add(1));
        if let Some(restored_mode) = graph_workspace_mode(host.graph(), &ws_vocab) {
            mode_handle.set(restored_mode);
        }
        // `SDD-07` (fix de auditoría): presente = **último tick completado**
        // (el step de restore ejecutó `target_tick`), alineado con el
        // `MilestoneSnapshotSystem`.
        time_debug.set_present(host.ticks().saturating_sub(1));
        // `SDD-07` Fase 4A: `--resume` restauró el grafo vivo → capturar
        // `live_effects` antes del primer render (fuente de
        // `pending_revert_file_names` de TUI/Web).
        time_debug.sync_live_effects(host.graph(), &ws_vocab);
        if let Some(src) = &plan.branched_from {
            pending_notes.push(format!(
                "[resume] Restored milestone tick {} into branch `{}` (source `{}` preserved).",
                plan.target_tick,
                plan.active_snapshot_dir.display(),
                src.display()
            ));
        }
    }

    let stream_preview = StreamPreviewHandle::new();

    let tui = TuiDriver::new(host.vocab())?
        .with_workspace(cli.workspace.clone(), mode_handle.clone())
        .with_policy(policy.clone())
        .with_tools(tools.clone())
        .with_sprout(tools.sprout().clone())
        .with_workspace_vocab(ws_vocab)
        .with_stream_preview(stream_preview.clone())
        .with_telemetry(telemetry.clone())
        .with_context_config(ctx_cfg)
        .with_model_info(startup_model.clone(), startup_effort)
        .with_llm_profile(profile_handle.clone())
        .with_session_storage(resolved_storage.session_label.clone(), shared_store.clone())
        .with_subagents(sub_handle.clone())
        // `SDD-07` Fase 3: el TUI comparte el motor del depurador temporal
        // (banner ámbar, Alt+←/→, Ctrl+T, Esc seguro, bloqueo de prompt).
        .with_time_debug(time_debug.clone());
    let tui_handle = tui.handle();
    let quit = tui.quit_flag();
    // `FIX-01`/`FIX-31`: la época de sesión la posee el host (la sube el
    // runtime en `on_restore`, en cada restore que se aplica de verdad);
    // las capas con registros que solo crecen reusan el handle y lo leen
    // en `present()`.
    let restore_epoch = host.restore_epoch_handle();
    let action_ctx = SessionActionContext {
        workspace_root: cli.workspace.clone(),
        config: chat_config,
        ws_vocab,
        mode_handle: mode_handle.clone(),
        tools: tools.clone(),
        snapshot_store: shared_store.clone(),
        pending_action,
        pending_notes,
        subagents: Some(sub_handle.clone()),
        time_debug: Some(time_debug.clone()),
        session_tick: None, // TUI: sin proyector Glass-Box.
    };
    let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
        .with_mode_handle(mode_handle.clone())
        .with_workspace_vocab(ws_vocab)
        .sync_existing_undos(host.graph())
        .with_checkpoints(checkpoints)
        .with_ready_flag(Arc::clone(&bridge_ready))
        .require_read_before_edit(true)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .wrapping(tui);
    let sub_driver = SubagentManagerDriver::new(host.vocab(), sub_handle)
        .with_policy(policy.clone())
        .with_mode_handle(mode_handle)
        .with_ready_flag(Arc::clone(&bridge_ready))
        .with_proactive_notifications(true)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .with_timeline_context(TimelineInfoContext {
            workspace_root: Some(cli.workspace.clone()),
            time_debug: Some(time_debug.clone()),
            snapshot_store: shared_store.clone(),
            snapshot_dir_fallback: effective_opts.snapshot_dir.clone(),
            ws_vocab: Some(ws_vocab),
        })
        .with_workspace_bridge(ws_bridge);
    let llm_in_flight = Arc::new(AtomicUsize::new(0));
    let llm_ready = Arc::new(AtomicBool::new(false));
    let rec_bridge = RecordingBridge::new(host.vocab(), |_: &AgentView| None);
    // `SDD-03` Fase 2: objetivo LLM dinámico (hot-swap por `/profile`/`/provider`/
    // `/model`/`/effort` en frontera de tick); el `LlmConfig` de arranque solo
    // semilla el registro (`"default"`).
    let mut driver = rec_bridge.wrapping(
        DynamicLlmDriver::new(
            host.vocab(),
            profile_handle,
            Arc::clone(&llm_in_flight),
            Arc::clone(&llm_ready),
        )
        .with_stream_preview(stream_preview)
        .with_telemetry(telemetry)
        .with_time_debug(time_debug.clone())
        .with_external_driver_ids(driver_ids.to_vec())
        .with_mcp_schemas(Arc::clone(mcp_schemas))
        .with_llm_timeouts(llm_timeouts)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .wrapping(sub_driver),
    );

    run_session(
        &mut host,
        &mut driver,
        &effective_opts,
        StopPolicy::Quit {
            quit,
            ui: Box::new(tui_handle),
            llm_in_flight,
            llm_ready,
            bridge_ready,
            action_ctx: Some(action_ctx),
        },
    )?;
    drop(driver);
    print_vault_summary(&cli.workspace, &effective_opts, shared_store.as_ref());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn launch_web_serve(
    cli: &CliArgs,
    policy: &WorkspacePolicy,
    tools: WorkspaceTools,
    base_config: &AgentConfig,
    base_opts: &SessionOptions,
    web_cfg: WebServerConfig,
    driver_ids: &[String],
    mcp_schemas: &Arc<Vec<ToolSchema>>,
    mcp_tool_names: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    // `SDD-04` 4C-audit: restaura `ENABLE_PROCESSED_INPUT`/isig ANTES de
    // esperar Ctrl+C, por si el modo raw del terminal quedó activo (p. ej.
    // un TUI previo en el mismo proceso); en `serve` normalmente es un no-op.
    let _ = crossterm::terminal::disable_raw_mode();
    let (opt_llm, llm_timeouts, project_instructions) =
        resolve_llm_config_interactive(cli, &cli.workspace, policy.llm_profiles())?;
    // `SDD-03` Fase 2 + `add-llm-setup-manager`: registro de perfiles + objetivo LLM
    // dinámico (arranca `unconfigured` si no se especificó ningún provider/perfil).
    let allow_custom_auth_host = cli.allow_custom_auth_host || allow_custom_auth_host_from_env();
    let profile_handle = match &opt_llm {
        Some(llm) => LlmProfileHandle::new(llm, policy.llm_profiles(), allow_custom_auth_host),
        None => LlmProfileHandle::new_unconfigured(
            policy.llm_profiles(),
            allow_custom_auth_host,
            project_instructions,
        ),
    };
    let startup_target = profile_handle.active_target();
    let startup_model = if profile_handle.is_configured() {
        startup_target.model.clone()
    } else {
        "unconfigured".to_string()
    };
    let startup_effort = if profile_handle.is_configured() {
        startup_target.effort
    } else {
        None
    };
    let telemetry = SessionTelemetryHandle::new_with_limits(
        &startup_model,
        startup_target.is_local_endpoint,
        startup_target.context_tokens,
        startup_target.pricing,
    );
    let checkpoints = PendingCheckpoints::default();
    let serve_config = AgentConfig {
        default_max_steps: cli.max_steps.unwrap_or(128),
        default_timeout_ticks: 512,
        ..base_config.clone()
    };

    let resolved_fork_dir = cli
        .fork_dir
        .as_deref()
        .map(|fd| resolve_fork_dir(&cli.workspace, fd));
    let explicit_snap_resolved = cli.snapshot_dir.as_deref().map(|d| {
        if vault::is_explicit_path(d) {
            d.to_path_buf()
        } else {
            vault::vault_root(&cli.workspace).join(d)
        }
    });

    let mut effective_opts = base_opts.clone();
    let resume_plan = match cli.resume_dir.as_deref() {
        Some(raw_dir) => {
            let resolved_dir = resolve_read_snapshot_dir(&cli.workspace, raw_dir);
            if resolved_fork_dir
                .as_deref()
                .is_some_and(|p| p.starts_with(vault::vault_root(&cli.workspace)))
                || resolved_dir.starts_with(vault::vault_root(&cli.workspace))
            {
                ensure_vault_gitignore(&cli.workspace)?;
            }
            let plan = prepare_chat_resume(
                &resolved_dir,
                cli.resume_tick,
                resolved_fork_dir.as_deref(),
                cli.truncate_future,
                &cli.workspace,
                &serve_config,
                explicit_snap_resolved.as_deref(),
            )?;
            effective_opts.snapshot_dir = Some(plan.active_snapshot_dir.clone());
            effective_opts.save_step_snapshots = true;
            Some(plan)
        }
        None => None,
    };

    let auto_save = cli.auto_save || auto_save_from_env();
    let resolved_storage = resolve_write_storage(
        &cli.workspace,
        if resume_plan.is_some() {
            None
        } else {
            cli.snapshot_dir.as_deref()
        },
        cli.save_transcript.as_deref(),
        resume_plan
            .as_ref()
            .map(|p| p.active_snapshot_dir.as_path()),
        auto_save,
        Some(&startup_model),
        None,
        SystemTime::now(),
    );
    if resolved_storage.uses_vault {
        ensure_vault_gitignore(&cli.workspace)?;
    }
    effective_opts.snapshot_dir = resolved_storage.snapshot_dir.clone();
    effective_opts.save_transcript = resolved_storage.save_transcript.clone();
    effective_opts.save_step_snapshots = effective_opts.snapshot_dir.is_some();

    let shared_store = effective_opts
        .snapshot_dir
        .as_ref()
        .map(|d| SharedPackStore::new(d, effective_opts.max_snapshots));
    // `SDD-07` Fase 1: motor del depurador temporal (ring RAM + gate `frozen`),
    // compartido por el bucle de sesión y el `DynamicLlmDriver`.
    let time_debug = TimeDebugState::new(shared_store.clone());
    let time_debug_store = TimeDebugSnapshotStore::new(shared_store.clone(), time_debug.ring_arc());
    let pending_action = PendingSessionAction::new();
    let pending_notes = PendingSystemNotes::new();
    let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
    let bridge_ready = Arc::new(AtomicBool::new(false));
    let mut sub_llm = llm_config_from_target(&startup_target);
    sub_llm.timeouts = llm_timeouts;
    // Los workers de subagente no llaman a `spawn_subagent` (sin recursión): sin driver ids
    // ni MCP (los subagentes no reciben tools `mcp__*` en su spec).
    let sub_factory: ResponderFactory =
        Arc::new(move || build_sync_responder(&sub_llm, None, &[], &Arc::default()));
    let sub_manager = SubagentManager::new(policy.clone(), 1, sub_factory)
        .with_pinned_responder_factory(pin_subagent_responder_factory(
            profile_handle.clone(),
            llm_timeouts,
        ))
        .with_max_concurrent(resolve_max_subagents(cli.max_subagents))
        .with_ready_flag(Arc::clone(&bridge_ready))
        .with_root_tools(tools.clone());
    let sub_handle = SubagentHandle::new(sub_manager);
    let mut spawner = CommandSpawnerSystem::new(cli.auto_approve)
        .with_max_steps(serve_config.default_max_steps)
        .with_mcp_tool_names(mcp_tool_names.to_vec())
        .with_mode_handle(mode_handle.clone())
        .with_sprout(tools.sprout().clone())
        // `SDD-04` 4C-audit: `/compact` limpia `seen_reads`.
        .with_tools(tools.clone())
        .with_workspace_root(cli.workspace.clone())
        .with_pending_action(pending_action.clone())
        .with_pending_notes(pending_notes.clone())
        .with_subagents(sub_handle.clone())
        .with_llm_profile(profile_handle.clone())
        .with_telemetry(telemetry.clone());
    if !policy.trust.is_fully_trusted() {
        pending_notes.push(format!(
            "[Workspace Trust: {}] Project `allow` rules, `[sandbox]`/`[impact]` relaxations, and `sprout.toml` execution are blocked until you run `/trust` or `openonyx trust`.",
            policy.trust.status_label()
        ));
    }
    if let Some(store) = shared_store.clone() {
        spawner = spawner.with_snapshot_store(store);
    }

    let (mut host, ws_vocab) = build_host_with_shared_store(
        1,
        serve_config.clone(),
        &effective_opts,
        Some(Box::new(spawner)),
        Some(checkpoints.clone()),
        shared_store.clone(),
        Some(time_debug_store),
    )?;

    if let Some(plan) = &resume_plan {
        host.request_restore(&plan.target_tick.to_string());
        host.step(&mut HeadlessDriver::new());
        host.set_tick(plan.target_tick.saturating_add(1));
        if let Some(restored_mode) = graph_workspace_mode(host.graph(), &ws_vocab) {
            mode_handle.set(restored_mode);
        }
        // `SDD-07` (fix de auditoría): presente = **último tick completado**
        // (el step de restore ejecutó `target_tick`), alineado con el
        // `MilestoneSnapshotSystem`.
        time_debug.set_present(host.ticks().saturating_sub(1));
        // `SDD-07` Fase 4A: `--resume` restauró el grafo vivo → capturar
        // `live_effects` antes del primer render (fuente de
        // `pending_revert_file_names` de la Web).
        time_debug.sync_live_effects(host.graph(), &ws_vocab);
    }

    let stream_preview = StreamPreviewHandle::new();

    let web_driver = WebDriver::start(
        host.vocab(),
        &web_cfg,
        Some(cli.workspace.clone()),
        Some(policy.clone()),
    )?
    .with_mode_handle(mode_handle.clone())
    .with_tools(tools.clone())
    .with_sprout(tools.sprout().clone())
    .with_workspace_vocab(ws_vocab)
    .with_stream_preview(stream_preview.clone())
    .with_telemetry(telemetry.clone())
    .with_model_info(startup_model.clone(), startup_effort)
    .with_llm_profile(profile_handle.clone())
    .with_session_storage(resolved_storage.session_label.clone(), shared_store.clone())
    // `SDD-07` Fase 4A: paridad TimeFreeze en Web — el mismo estado del
    // bucle de sesión (scrub/preview/`live_effects`, 0 reconstrucción en JS).
    .with_time_debug(time_debug.clone())
    .with_subagents(sub_handle.clone());

    // `SDD-12` Fase 2: siembra del tick real — con `--resume`, el host ya
    // arranca en el tick objetivo (antes de la primera `step_with` del bucle).
    web_driver
        .session_tick()
        .store(host.ticks(), std::sync::atomic::Ordering::Release);

    let bound = web_driver.local_addr();
    let web_handle = web_driver.handle();
    let quit = web_driver.quit_flag();
    // `SDD-04` 4C-audit: Ctrl+C limpio. 1er pulso: handler levanta
    // `SERVE_SHUTDOWN` y el watcher lo propaga a `WebHub::quit` (+notify) para
    // que `run_session` termine el bucle y guarde snapshot/transcript. 2º
    // pulso: el SO termina el proceso por defecto.
    let ctrl_c_guard = web::CtrlCGuard::new();
    let _shutdown_watcher = web_driver.spawn_shutdown_watcher();

    println!("=== openOnyx Web UI (`serve`) ===");
    println!("  URL:        http://{bound}/");
    println!("  Workspace:  {}", cli.workspace.display());
    if profile_handle.is_configured() {
        println!(
            "  Model:      {} (effort: {})",
            startup_model,
            startup_effort
                .map(ReasoningEffort::as_str)
                .unwrap_or("auto")
        );
    } else {
        println!("  Model:      not configured (open Session -> LLM in the browser to configure)");
    }
    println!("  Trust:      {}", policy.trust.status_label());
    if web_cfg.generated_key {
        println!(
            "  API Key:    {} (generated for this session)",
            web_cfg.api_key
        );
    } else {
        println!("  API Key:    (configured via --api-key / ONYX_WEB_API_KEY)");
    }
    if let Some(ref cors) = web_cfg.cors_origin {
        println!("  CORS Allow: {cors}");
    }
    println!("  API State:  GET http://{bound}/api/v1/state (Authorization: Bearer <key>)");
    println!("  Press Ctrl+C to stop cleanly.");

    // `FIX-01`/`FIX-31`: la época de sesión la posee el host (la sube el
    // runtime en `on_restore`, en cada restore que se aplica de verdad);
    // las capas con registros que solo crecen reusan el handle y lo leen
    // en `present()`.
    let restore_epoch = host.restore_epoch_handle();
    let web_driver = web_driver.with_restore_epoch(Arc::clone(&restore_epoch));
    let ws_watch_for_hook = web_driver.workspace_watch();
    let ws_tick_for_hook = web_driver.session_tick();
    let action_ctx = SessionActionContext {
        workspace_root: cli.workspace.clone(),
        config: serve_config,
        ws_vocab,
        mode_handle: mode_handle.clone(),
        tools: tools.clone(),
        snapshot_store: shared_store.clone(),
        pending_action,
        pending_notes,
        subagents: Some(sub_handle.clone()),
        time_debug: Some(time_debug.clone()),
        // `SDD-12` Fase 2: el Glass-Box lee el tick real sin bloquear el host.
        session_tick: Some(web_driver.session_tick()),
    };
    let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
        .with_mode_handle(mode_handle.clone())
        .with_workspace_vocab(ws_vocab)
        .sync_existing_undos(host.graph())
        .with_checkpoints(checkpoints)
        .with_ready_flag(Arc::clone(&bridge_ready))
        .require_read_before_edit(true)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .with_tool_completion_hook(Arc::new(move |tool: &str| {
            if is_mutating_tool(tool) || tool.starts_with("mcp__") {
                ws_watch_for_hook.trigger(
                    workspace_view::WsCause::Tool,
                    ws_tick_for_hook.load(std::sync::atomic::Ordering::Acquire),
                );
            }
        }))
        .wrapping(web_driver);
    let sub_driver = SubagentManagerDriver::new(host.vocab(), sub_handle)
        .with_policy(policy.clone())
        .with_mode_handle(mode_handle)
        .with_ready_flag(Arc::clone(&bridge_ready))
        .with_proactive_notifications(true)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .with_timeline_context(TimelineInfoContext {
            workspace_root: Some(cli.workspace.clone()),
            time_debug: Some(time_debug.clone()),
            snapshot_store: shared_store.clone(),
            snapshot_dir_fallback: effective_opts.snapshot_dir.clone(),
            ws_vocab: Some(ws_vocab),
        })
        .with_workspace_bridge(ws_bridge);
    let llm_in_flight = Arc::new(AtomicUsize::new(0));
    let llm_ready = Arc::new(AtomicBool::new(false));
    let rec_bridge = RecordingBridge::new(host.vocab(), |_: &AgentView| None);
    // `SDD-03` Fase 2: objetivo LLM dinámico (hot-swap por slash en frontera de tick).
    let mut driver = rec_bridge.wrapping(
        DynamicLlmDriver::new(
            host.vocab(),
            profile_handle,
            Arc::clone(&llm_in_flight),
            Arc::clone(&llm_ready),
        )
        .with_stream_preview(stream_preview)
        .with_telemetry(telemetry)
        .with_time_debug(time_debug.clone())
        .with_external_driver_ids(driver_ids.to_vec())
        .with_mcp_schemas(Arc::clone(mcp_schemas))
        .with_llm_timeouts(llm_timeouts)
        .with_restore_epoch(Arc::clone(&restore_epoch))
        .wrapping(sub_driver),
    );

    run_session(
        &mut host,
        &mut driver,
        &effective_opts,
        StopPolicy::Quit {
            quit,
            ui: Box::new(web_handle),
            llm_in_flight,
            llm_ready,
            bridge_ready,
            action_ctx: Some(action_ctx),
        },
    )?;
    drop(driver);
    drop(ctrl_c_guard);
    print_vault_summary(&cli.workspace, &effective_opts, shared_store.as_ref());
    Ok(())
}

fn run_trust_command(
    workspace: &Path,
    list: bool,
    revoke: bool,
    check: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if list {
        let records = list_trusted_workspaces(None)?;
        if records.is_empty() {
            println!("No trusted workspaces recorded in trusted_workspaces.toml.");
        } else {
            println!("=== openOnyx Trusted Workspaces ({}) ===", records.len());
            for rec in records {
                let cfg = rec
                    .config_blake3
                    .as_deref()
                    .map(|h| &h[..h.len().min(12)])
                    .unwrap_or("none");
                let spr = rec
                    .sprout_blake3
                    .as_deref()
                    .map(|h| &h[..h.len().min(12)])
                    .unwrap_or("none");
                println!(
                    "  {}  (config={cfg}, sprout={spr}, ts={})",
                    rec.root, rec.trusted_at
                );
            }
        }
        return Ok(());
    }
    if revoke {
        let removed = revoke_workspace_trust(workspace, None)?;
        if removed {
            println!("Revoked workspace trust for `{}`.", workspace.display());
        } else {
            println!(
                "Workspace `{}` was not present in trusted_workspaces.toml.",
                workspace.display()
            );
        }
        return Ok(());
    }
    if check {
        let rep = evaluate_workspace_trust(workspace, None);
        println!(
            "Workspace `{}` trust status: {} (config={}, sprout={})",
            workspace.display(),
            rep.status_label(),
            rep.config_blake3.as_deref().unwrap_or("none"),
            rep.sprout_blake3.as_deref().unwrap_or("none"),
        );
        if !rep.is_fully_trusted() {
            return Err("workspace is not trusted".into());
        }
        return Ok(());
    }

    let rep = trust_workspace(workspace, None)?;
    println!(
        "Trusted workspace `{}` (status={}):",
        workspace.display(),
        rep.status_label()
    );
    println!(
        "  .onyx/config.toml blake3: {}",
        rep.config_blake3.as_deref().unwrap_or("none")
    );
    println!(
        "  sprout.toml       blake3: {}",
        rep.sprout_blake3.as_deref().unwrap_or("none")
    );
    Ok(())
}

/// Tope de salida de una llamada a tool MCP en sesión en vivo (`SDD-04 REQ-04.4`):
/// los resultados se truncan a 32 KiB antes de llegar al LLM.
const MCP_LIVE_MAX_OUTPUT_BYTES: usize = 32 * 1024;

/// `SDD-04 REQ-04.4`: extrae de una `Transcript` los tools `mcp__*` que la
/// sesión original invocó (entradas `Verb::Call`), en orden determinista
/// (`BTreeSet`), para que un replay offline los declare en el spec de sus
/// agentes sin tocar disco ni red (0 I/O).
fn extract_mcp_tools_from_transcript(tr: &Transcript) -> Vec<String> {
    let mut names = BTreeSet::new();
    for entry in &tr.entries {
        if entry.reply.verb != Verb::Call {
            continue;
        }
        let (tool, _args) = Reply::parse_call_payload(&entry.reply.payload);
        if tool.starts_with("mcp__") {
            names.insert(tool.to_string());
        }
    }
    names.into_iter().collect()
}

/// `SDD-04 REQ-04.3`: registro MCP de arranque con **descubrimiento vivo**. Solo
/// los modos interactivos/en vivo (chat, run, serve, rewind en vivo) lo cargan;
/// `doctor` audita los servidores con su propio timeout corto (TEST-04.4) y
/// `replay`/`inspect` no hacen I/O. `None` si no hay configuración MCP.
///
/// Ningún fallo aborta la sesión: cada servidor fallido/untrusted solo emite un
/// aviso en `stderr` y se descarta.
fn load_mcp_registry(policy: &WorkspacePolicy, workspace: &Path) -> Option<Arc<McpRegistry>> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    // `SDD-04 4C-audit`: un fallo de configuración no debe silenciar el diagnóstico;
    // se loguea en stderr y MCP queda desactivado (MCP disabled) sin abortar.
    let (configs, warnings) = match load_mcp_config(
        home.as_deref(),
        Some(workspace),
        policy.trust.config_trusted,
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[openOnyx mcp] config error (MCP disabled): {e}");
            return None;
        }
    };
    for w in &warnings {
        eprintln!("[openOnyx mcp] {w}");
    }
    if configs.is_empty() {
        return None;
    }
    let registry =
        McpRegistry::discover_from_config(&configs, MCP_LIVE_MAX_OUTPUT_BYTES, Some(workspace));
    for (name, status) in registry.server_statuses() {
        match status {
            McpServerStatus::Failed(msg) => {
                eprintln!("[openOnyx mcp] server `{name}` unavailable: {msg}");
            }
            McpServerStatus::Disabled => {
                eprintln!("[openOnyx mcp] server `{name}` disabled in config; not loaded.");
            }
            _ => {}
        }
    }
    Some(Arc::new(registry))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    match &cli.mode {
        Mode::Help => {
            println!("{}", help_text());
            return Ok(());
        }
        Mode::Version => {
            println!("openOnyx {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Mode::Trust {
            list,
            revoke,
            check,
        } => {
            run_trust_command(&cli.workspace, *list, *revoke, *check)?;
            return Ok(());
        }
        _ => {}
    }

    // `FIX-92`: el error de E/S nombra la ruta (antes, `Error: Os { code: 2, .. }`
    // sin decir qué directorio falló).
    let mut policy = WorkspacePolicy::new(&cli.workspace)
        .map_err(|e| format!("cannot access workspace `{}`: {e}", cli.workspace.display()))?
        .with_loaded_config_trusted(cli.trust_workspace);
    if !policy.trust.is_fully_trusted() && matches!(cli.mode, Mode::Run(_)) {
        eprintln!(
            "[openOnyx trust] workspace `{}` is {} — project allow/sandbox relaxations ignored and sprout.toml blocked (run `openonyx trust` after reviewing).",
            cli.workspace.display(),
            policy.trust.status_label()
        );
    }
    if let Some(secs) = cli.shell_timeout_secs {
        policy = policy.with_command_timeout(Duration::from_secs(secs));
    }
    if cli.ignore_deny {
        policy = policy.with_ignore_deny(true);
    }
    if let Some(sm) = cli.sandbox_mode {
        policy.sandbox.mode = sm;
    }
    if let Some(sn) = cli.sandbox_network {
        policy.sandbox.network = sn;
    }
    if cli.auto_approve {
        policy
            .sandbox
            .elevate_for_auto_approve(cli.sandbox_mode.is_some());
    }
    // proposal1 D-6: validate once after applying profile + CLI flags, before
    // any agent starts (command timeout bound and free harness sandbox rule).
    if let Err(err) = policy.validate() {
        return Err(err.to_string().into());
    }
    // `issue-43`: en Windows el driver `Win32Job` degrada `workspace-write`
    // (el modo por defecto) a `env_clear` + Job Objects **sin** aislamiento de
    // filesystem/red a nivel kernel (badge `env+job (no-FS)`). Con esa
    // combinación, un `--auto-approve` sin supervisión permite que una
    // inyección de prompt ejecute `shell_exec` fuera del workspace con los
    // permisos de usuario, así que se rechaza el arranque salvo
    // `--allow-unconfined-auto-approve` explícito. Un `--sandbox off`
    // explícito no promete confinamiento (no dispara); `strict-container` con
    // docker/podman presente sí aísla (no dispara).
    let sandbox_caps = detect_sandbox_capabilities();
    if cli.auto_approve
        && !cli.allow_unconfined_auto_approve
        && sandbox_caps.auto_approve_requires_opt_out(policy.sandbox.mode)
    {
        eprintln!(
            "error: refusing to start: `--auto-approve` with sandbox `{mode}` on driver `{drv}` does not isolate filesystem or network (badge `{badge}`).\n\
             A prompt injection could run `shell_exec` outside the workspace with your user permissions.\n\
             Alternatives:\n\
             - run without `--auto-approve` (interactive approvals), or\n\
             - use hard isolation: `--sandbox strict-container` (docker/podman in PATH), or\n\
             - explicitly accept the risk: `--allow-unconfined-auto-approve`",
            mode = policy.sandbox.mode.as_str(),
            drv = sandbox_caps.native_driver.as_str(),
            badge = policy
                .sandbox
                .mode
                .effective_badge(sandbox_caps.native_driver),
        );
        std::process::exit(2);
    }
    // `issue-43`: banner de arranque honesto — en cualquier modo que puede
    // ejecutar `shell_exec`, deja explícito que en Windows la garantía
    // efectiva del sandbox no incluye aislamiento de filesystem.
    let offline_mode = matches!(
        &cli.mode,
        Mode::Doctor { .. } | Mode::Replay(_) | Mode::Inspect { .. }
    ) || (matches!(
        &cli.mode,
        Mode::Rewind {
            transcript: Some(_),
            ..
        }
    ) && !cli.interactive)
        || cli.dry_run;
    if !offline_mode
        && policy.sandbox.mode == SandboxMode::WorkspaceWrite
        && sandbox_caps.native_driver == SandboxDriverKind::Win32Job
    {
        eprintln!(
            "[openOnyx sandbox] Windows driver `win32-job`: `workspace-write` gives env_clear + Job Objects but NO kernel filesystem/network isolation (badge `env+job (no-FS)`). Use `--sandbox strict-container` (docker/podman) for hard isolation."
        );
    }
    // `SDD-04 REQ-04.3`: descubrimiento MCP vivo solo en modos interactivos/en
    // vivo; `doctor` (auditoría propia) y los modos offline no lo cargan.
    // `SDD-04 REQ-04.4`: `rewind --transcript` no interactivo es replay 0-I/O y
    // `--dry-run` no hace I/O: en ambos casos los tools `mcp__*` salen del
    // transcript (ver `extract_mcp_tools_from_transcript`), no del registro.
    let mcp_registry: Option<Arc<McpRegistry>> = match &cli.mode {
        Mode::Doctor { .. } | Mode::Replay(_) | Mode::Inspect { .. } | Mode::Bench { .. } => None,
        Mode::Rewind {
            transcript: Some(_),
            ..
        } if !cli.interactive => None,
        _ if cli.dry_run => None,
        _ => load_mcp_registry(&policy, &cli.workspace),
    };
    let tools = match mcp_registry.as_ref() {
        Some(registry) => {
            WorkspaceTools::new(policy.clone()).with_mcp_registry(Arc::clone(registry))
        }
        None => WorkspaceTools::new(policy.clone()),
    };
    // Schemas `mcp__*` conectados (vacío si no hay registro) para los bodies LLM.
    let mcp_schemas: Arc<Vec<ToolSchema>> = mcp_registry
        .as_ref()
        .map(|r| Arc::new(r.tool_schemas()))
        .unwrap_or_default();
    let mcp_tool_names: Vec<String> = mcp_schemas.iter().map(|s| s.name.to_string()).collect();

    // `SDD-10`: ids de los drivers de harness CLI registrados (siempre al menos
    // el preset integrado `opencode`), para los esquemas de `spawn_subagent` y el manager.
    // Fase 2: en un workspace **no confiado** no se expone ni un driver externo
    // (defense in depth: `external_driver_gate` y `spawn_job` lo bloquean además).
    let driver_ids: Vec<String> = if policy.trust.config_trusted {
        policy
            .external_drivers()
            .iter()
            .map(|d| d.id.clone())
            .collect()
    } else {
        Vec::new()
    };

    let config = AgentConfig {
        default_max_steps: cli.max_steps.unwrap_or(64),
        default_timeout_ticks: 128,
        ..AgentConfig::default()
    };

    let session_opts = SessionOptions {
        snapshot_dir: cli.snapshot_dir.clone(),
        save_transcript: cli.save_transcript.clone(),
        save_step_snapshots: cli.snapshot_dir.is_some(),
        snapshot_every: cli.snapshot_every,
        max_snapshots: cli.max_snapshots,
    };

    match &cli.mode {
        // `SDD-05` REQ-05.6: benchmarking reproducible multi-modelo desde un
        // snapshot/commit idéntico (worktrees desechables + rewind + verify).
        Mode::Bench { tick } => {
            let args = bench::BenchArgs {
                cli: &cli,
                workspace: cli.workspace.clone(),
                policy: policy.clone(),
                snapshot_dir: cli.snapshot_dir.clone(),
                tick: *tick,
                models: cli.bench_models.clone(),
                verify: cli.bench_verify.clone(),
                out: cli.bench_out.clone(),
                goal: cli.bench_goal.clone(),
                max_steps: cli.max_steps,
                auto_approve: cli.auto_approve,
                shell_timeout_secs: cli.shell_timeout_secs,
                runs: cli.bench_runs,
                wt_base: None,
            };
            if let Err(e) = bench::run_bench(&args) {
                eprintln!("[bench] {e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Mode::Run(goal) => {
            let llm = resolve_llm_config(&cli, &cli.workspace)?;
            let auto_save = cli.auto_save || auto_save_from_env();
            let resolved = resolve_write_storage(
                &cli.workspace,
                cli.snapshot_dir.as_deref(),
                cli.save_transcript.as_deref(),
                None,
                auto_save,
                Some(&llm.model),
                Some(goal),
                SystemTime::now(),
            );
            if resolved.uses_vault {
                ensure_vault_gitignore(&cli.workspace)?;
            }
            let run_opts = SessionOptions {
                snapshot_dir: resolved.snapshot_dir,
                save_transcript: resolved.save_transcript,
                save_step_snapshots: false,
                ..session_opts
            };
            let run_opts = SessionOptions {
                save_step_snapshots: run_opts.snapshot_dir.is_some(),
                ..run_opts
            };

            let checkpoints = PendingCheckpoints::default();
            let (mut host, ws_vocab) =
                build_host_with_options(1, config, &run_opts, None, Some(checkpoints.clone()))?;

            let mut run_spec = make_spec(goal, cli.auto_approve, &mcp_tool_names);
            run_spec = run_spec.with_extra(
                host.vocab().harness,
                onyx_soul_agents::Value::Text(llm.harness.as_str().to_string()),
            );
            host.spawn(&run_spec);

            let sub_llm = llm.clone();
            // Los workers de subagente no llaman a `spawn_subagent` (sin recursión): sin driver ids
            // ni MCP (los subagentes no reciben tools `mcp__*` en su spec).
            let sub_factory: ResponderFactory =
                Arc::new(move || build_sync_responder(&sub_llm, None, &[], &Arc::default()));
            let sub_manager = SubagentManager::new(policy.clone(), 1, sub_factory)
                .with_max_concurrent(resolve_max_subagents(cli.max_subagents))
                .with_root_tools(tools.clone());
            let sub_handle = SubagentHandle::new(sub_manager);
            let cli_driver = CliApprovalDriver::new(host.vocab(), HeadlessDriver::new())
                .with_policy(policy.clone())
                .with_tools(tools.clone())
                .with_subagents(sub_handle.clone());
            let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
                .with_mode(WorkspaceMode::Build)
                .with_workspace_vocab(ws_vocab)
                .with_checkpoints(checkpoints)
                .require_read_before_edit(true)
                .wrapping(cli_driver);
            let sub_driver = SubagentManagerDriver::new(host.vocab(), sub_handle)
                .with_policy(policy.clone())
                .with_proactive_notifications(false)
                .with_timeline_context(TimelineInfoContext {
                    workspace_root: Some(cli.workspace.clone()),
                    time_debug: None,
                    snapshot_store: None,
                    snapshot_dir_fallback: run_opts.snapshot_dir.clone(),
                    ws_vocab: Some(ws_vocab),
                })
                .with_workspace_bridge(ws_bridge);
            let telemetry = SessionTelemetryHandle::new_with_limits(
                &llm.model,
                llm.api_base.is_some(),
                llm.context_tokens,
                llm.pricing,
            );
            let mut driver = RecordingBridge::new(
                host.vocab(),
                build_sync_responder(&llm, Some(telemetry.clone()), &driver_ids, &mcp_schemas),
            )
            .wrapping(sub_driver);

            run_session(
                &mut host,
                &mut driver,
                &run_opts,
                StopPolicy::Settled { max_ticks: 256 },
            )?;

            if let Some(id) = host.agents().first().copied() {
                println!(
                    "\n[openOnyx] state={:?} result:\n{}",
                    host.agent_state(id),
                    host.result(id).unwrap_or_default()
                );
            }
            let snap = telemetry.snapshot();
            if snap.cumulative.input_tokens > 0 || snap.cumulative.output_tokens > 0 {
                println!("[openOnyx telemetry] {}", snap.format_status_bar());
            }
            print_vault_summary(&cli.workspace, &run_opts, None);
        }
        Mode::Chat => {
            let resume_arg = cli.resume_dir.as_deref().map(|dir| (dir, cli.resume_tick));
            launch_interactive_chat(
                &cli,
                &policy,
                tools,
                &config,
                &session_opts,
                resume_arg,
                &driver_ids,
                &mcp_schemas,
                &mcp_tool_names,
            )?;
        }
        Mode::Replay(path) => {
            let resolved_tr = resolve_read_transcript(&cli.workspace, path);
            let resolved_out = resolve_write_storage(
                &cli.workspace,
                cli.snapshot_dir.as_deref(),
                None,
                None,
                false,
                None,
                None,
                SystemTime::now(),
            );
            if resolved_out.uses_vault {
                ensure_vault_gitignore(&cli.workspace)?;
            }
            let replay_opts = SessionOptions {
                save_step_snapshots: resolved_out.snapshot_dir.is_some(),
                snapshot_dir: resolved_out.snapshot_dir,
                save_transcript: None,
                ..session_opts
            };

            // `FIX-92`: el error de E/S nombra la ruta del transcript.
            let bytes = fs::read(&resolved_tr)
                .map_err(|e| format!("cannot read transcript `{}`: {e}", resolved_tr.display()))?;
            let transcript = Transcript::from_bytes(&bytes).map_err(|e| e.to_string())?;
            // `SDD-04 REQ-04.4`: replay offline real — los tools `mcp__*` del
            // spec salen del transcript (0 I/O: sin `load_mcp_registry` ni
            // handshake), no de un registro en vivo.
            let replay_mcp_tools = extract_mcp_tools_from_transcript(&transcript);
            let has_commands = transcript
                .commands
                .iter()
                .any(|c| !c.command.starts_with(SUBAGENT_PROPOSAL_CMD_PREFIX));
            let replay_config = AgentConfig {
                default_max_steps: cli.max_steps.unwrap_or(128),
                default_timeout_ticks: 512,
                ..config
            };
            // `SDD-03` Fase 2 (Fase 3: registro leniente): handle **sin credenciales**
            // y con todos los perfiles disponibles para que el replay reproduzca el
            // estado modal `ws.llm.*` idéntico al `chat` en vivo en **cualquier
            // máquina** (0 llamadas HTTP, 0 variables de entorno necesarias).
            let replay_llm = resolve_replay_llm_config(&cli)?;
            let replay_spawner = CommandSpawnerSystem::new(cli.auto_approve)
                .with_max_steps(replay_config.default_max_steps)
                .with_mcp_tool_names(replay_mcp_tools.clone())
                .with_llm_profile(LlmProfileHandle::new_for_replay(
                    &replay_llm,
                    policy.llm_profiles(),
                ));

            let (mut host, _ws_vocab) = build_host_with_options(
                1,
                replay_config,
                &replay_opts,
                Some(Box::new(replay_spawner)),
                Some(PendingCheckpoints::default()),
            )?;
            if !has_commands {
                host.spawn(&make_spec("replay", cli.auto_approve, &replay_mcp_tools));
            }

            // Replay determinista puro: NO toca disco ni llama a Gemini.
            let mut driver = ReplayBridge::new(transcript).wrapping(HeadlessDriver::new());
            run_session(
                &mut host,
                &mut driver,
                &replay_opts,
                StopPolicy::ReplayExhausted { max_ticks: 4096 },
            )?;

            for id in host.agents() {
                println!(
                    "\n[openOnyx replay] agent={} state={:?} result:\n{}",
                    id.0,
                    host.agent_state(id),
                    host.result(id).unwrap_or_default()
                );
            }
        }
        Mode::Inspect {
            dir,
            tick,
            list,
            json,
        } => {
            let resolved_dir = resolve_read_snapshot_dir(&cli.workspace, dir);
            run_inspect(&resolved_dir, *tick, *list, *json, config)?;
        }
        Mode::Rewind {
            dir,
            tick,
            transcript,
        } => {
            let resolved_dir = resolve_read_snapshot_dir(&cli.workspace, dir);
            if cli.interactive && !cli.dry_run && transcript.is_none() {
                launch_interactive_chat(
                    &cli,
                    &policy,
                    tools,
                    &config,
                    &session_opts,
                    Some((resolved_dir.as_path(), Some(*tick))),
                    &driver_ids,
                    &mcp_schemas,
                    &mcp_tool_names,
                )?;
                return Ok(());
            }
            let store = PackSnapshotStore::new(&resolved_dir);
            let target_tick = store.resolve_tick_or_floor(*tick).ok_or_else(|| {
                format!(
                    "no snapshots found in `{}` at or before tick {tick}",
                    resolved_dir.display()
                )
            })?;
            if target_tick != *tick {
                println!(
                    "[openOnyx rewind] requested tick {tick} is not a milestone; resolving to prior milestone tick {target_tick}"
                );
            }
            reconcile_rewind_effects(
                &cli.workspace,
                &resolved_dir,
                target_tick,
                &config,
                cli.dry_run,
            )?;
            if cli.dry_run {
                return Ok(());
            }

            let checkpoints = PendingCheckpoints::default();
            // `SDD-03` Fase 2: handle LLM best-effort (sin credenciales): la rama
            // `--transcript` reproduce `ws.llm.*` y la rama en vivo mantiene el estado
            // modal coherente tras `on_restore`.
            let rewind_llm = resolve_replay_llm_config(&cli)?;
            let allow_custom_auth_host =
                cli.allow_custom_auth_host || allow_custom_auth_host_from_env();
            // Rama `--transcript`: replay 0-I/O → registro leniente (no exige
            // credenciales en la máquina de replay). Rama en vivo: registro normal.
            let llm_handle = if transcript.is_some() {
                LlmProfileHandle::new_for_replay(&rewind_llm, policy.llm_profiles())
            } else {
                LlmProfileHandle::new(&rewind_llm, policy.llm_profiles(), allow_custom_auth_host)
            };
            // `SDD-04 REQ-04.4`: en el replay offline (`--transcript` no
            // interactivo, sin registro MCP vivo) el transcript se parsea
            // **antes** de construir el spawner para extraer los tools
            // `mcp__*` grabados (y se reusa después, sin doble lectura).
            let rewind_transcript: Option<Transcript> = if !cli.interactive {
                transcript
                    .as_ref()
                    .map(|tr_path| {
                        let resolved_tr = resolve_read_transcript(&cli.workspace, tr_path);
                        let bytes = fs::read(&resolved_tr).map_err(|e| e.to_string())?;
                        Transcript::from_bytes(&bytes).map_err(|e| e.to_string())
                    })
                    .transpose()?
            } else {
                None
            };
            // En la rama en vivo el spec necesita las tools `mcp__*` para poder
            // invocarlas; en la rama `--transcript` el spec debe incluirlas igual
            // (extraídas del transcript en el replay offline) para que el replay
            // valide las llamadas grabadas en la sesión original.
            let rewind_mcp_tools = match rewind_transcript.as_ref() {
                Some(tr) => extract_mcp_tools_from_transcript(tr),
                None => mcp_tool_names.to_vec(),
            };
            let spawner = CommandSpawnerSystem::new(cli.auto_approve)
                .with_max_steps(128)
                .with_llm_profile(llm_handle)
                .with_mcp_tool_names(rewind_mcp_tools);
            let (mut host, ws_vocab) = build_host_with_checkpoints(
                1,
                config,
                Some(&resolved_dir),
                Some(Box::new(spawner)),
                Some(checkpoints.clone()),
            )?;
            host.request_restore(&target_tick.to_string());
            host.step(&mut HeadlessDriver::new());

            let next_tick = target_tick.saturating_add(1);
            host.set_tick(next_tick);

            let rewind_opts = SessionOptions::default();
            let replay_tr: Option<Transcript> = match (transcript.as_ref(), rewind_transcript) {
                (Some(_tr_path), Some(tr)) => Some(tr), // ya parseado para la extracción
                (Some(tr_path), None) => {
                    let resolved_tr = resolve_read_transcript(&cli.workspace, tr_path);
                    let bytes = fs::read(&resolved_tr)?;
                    Some(Transcript::from_bytes(&bytes).map_err(|e| e.to_string())?)
                }
                (None, _) => None,
            };
            if let Some(tr) = replay_tr {
                let mut driver = ReplayBridge::new(tr)
                    .starting_at(next_tick)
                    .wrapping(HeadlessDriver::new());
                run_session(
                    &mut host,
                    &mut driver,
                    &rewind_opts,
                    StopPolicy::ReplayExhausted { max_ticks: 4096 },
                )?;
            } else {
                let llm = resolve_llm_config(&cli, &cli.workspace)?;
                let cli_driver = CliApprovalDriver::new(host.vocab(), HeadlessDriver::new())
                    .with_policy(policy.clone())
                    .with_tools(tools.clone());
                let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
                    .with_mode(WorkspaceMode::Build)
                    .with_workspace_vocab(ws_vocab)
                    .sync_existing_undos(host.graph())
                    .with_checkpoints(checkpoints)
                    .require_read_before_edit(true)
                    .wrapping(cli_driver);
                let mut driver = RecordingBridge::new(
                    host.vocab(),
                    build_sync_responder(&llm, None, &[], &mcp_schemas),
                )
                .starting_at(next_tick)
                .wrapping(ws_bridge);

                run_session(
                    &mut host,
                    &mut driver,
                    &rewind_opts,
                    StopPolicy::Settled { max_ticks: 256 },
                )?;
            }

            for id in host.agents() {
                println!(
                    "\n[openOnyx rewind@{target_tick}] agent={} state={:?} result:\n{}",
                    id.0,
                    host.agent_state(id),
                    host.result(id).unwrap_or_default()
                );
            }
        }
        Mode::Doctor {
            snapshot_dir,
            transcript,
        } => {
            let resolved_dir = snapshot_dir
                .as_ref()
                .map(|d| resolve_read_snapshot_dir(&cli.workspace, d));
            let resolved_tr = transcript
                .as_ref()
                .map(|t| resolve_read_transcript(&cli.workspace, t));
            let mut report =
                run_doctor(&cli.workspace, resolved_dir.as_ref(), resolved_tr.as_ref());
            // proposal2 D-1: warn when the window is assumed (unknown model and no
            // profile `context_tokens`). Check the resolved config when available and
            // declared profiles so `doctor` warns without issuing network calls.
            let mut reported_unknown_models: Vec<String> = Vec::new();
            if let Ok((Some(cfg), _, _)) =
                resolve_llm_config_interactive(&cli, &cli.workspace, policy.llm_profiles())
            {
                if cfg.context_tokens.is_none()
                    && !context::model_context_window_is_known(&cfg.model)
                {
                    reported_unknown_models.push(cfg.model.clone());
                }
            }
            for profile in policy.llm_profiles() {
                if profile.context_tokens.is_none()
                    && !context::model_context_window_is_known(&profile.model)
                    && !reported_unknown_models.contains(&profile.model)
                {
                    reported_unknown_models.push(profile.model.clone());
                }
            }
            for model in reported_unknown_models {
                report.warnings.push(format!(
                    "model `{model}` has no built-in context window and no `context_tokens` in its profile; assuming 200000 tokens (window assumed)"
                ));
            }
            report.print();
            if !report.errors.is_empty() {
                return Err(format!("doctor detected {} error(s)", report.errors.len()).into());
            }
        }
        Mode::Serve {
            bind,
            api_key,
            cors_origin,
            behind_tls,
            allowed_hosts,
        } => {
            let mut web_cfg = WebServerConfig::resolve(bind, api_key.clone(), cors_origin.clone())?;
            if *behind_tls {
                web_cfg = web_cfg.behind_tls();
            }
            if !allowed_hosts.is_empty() {
                web_cfg = web_cfg.with_allowed_hosts(allowed_hosts.clone());
            }
            launch_web_serve(
                &cli,
                &policy,
                tools,
                &config,
                &session_opts,
                web_cfg,
                &driver_ids,
                &mcp_schemas,
                &mcp_tool_names,
            )?;
        }
        Mode::Help | Mode::Version | Mode::Trust { .. } => unreachable!(),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use onyx_soul_agents::{AgentHost, AgentState, IngressEvent, OnyxEvent, Reply};
    use onyx_workspace::{
        McpClient, graph_workspace_llm_profile, graph_workspace_mode, latest_undoable_effect,
    };
    use ops::render_inspect;
    use session::{
        SURFACE_APPROVAL, SURFACE_PLAN, SURFACE_SERVICES, active_surfaces,
        all_live_waiting_approval, build_host,
    };

    use super::*;

    #[test]
    fn pinned_subagent_factory_answers_unconfigured_without_network() {
        use onyx_soul_agents::ConceptId;

        let handle = LlmProfileHandle::new_unconfigured(&[], false, String::new());
        let pinned = pin_subagent_responder_factory(handle, LlmTimeouts::default());
        let build_responder = pinned();
        let mut responder = build_responder();
        let req = AgentView {
            agent: ConceptId(1),
            request: 7,
            name: "sub".to_string(),
            goal: "do something".to_string(),
            tools: Vec::new(),
            memory: Vec::new(),
            pending_approval: None,
            props: Vec::new(),
        };
        let reply = responder.respond(&req).expect("unconfigured reply");
        assert_eq!(reply.agent, ConceptId(1));
        assert_eq!(reply.request, 7);
        assert_eq!(reply.verb, Verb::Done);
        assert!(
            reply.payload.contains("No LLM provider is configured yet"),
            "unexpected unconfigured payload: {}",
            reply.payload
        );
    }

    #[test]
    fn interactive_auto_profile_honors_cli_thinking_budget_and_api_base() {
        let cli = parse_args_from(
            [
                "chat",
                "--thinking-budget",
                "4096",
                "--api-base",
                "http://127.0.0.1:12345/v1",
            ]
            .into_iter()
            .map(str::to_string),
        )
        .unwrap();
        let profiles = vec![onyx_workspace::LlmProfileConfig {
            id: "local-qwen".to_string(),
            provider: "openai".to_string(),
            model: "qwen2.5-coder:14b".to_string(),
            effort: Some("low".to_string()),
            api_base: Some("http://localhost:11434/v1".to_string()),
            api_key_env: None,
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        }];
        let (cfg, _timeouts, _instr) =
            resolve_llm_config_interactive(&cli, &cli.workspace, &profiles).unwrap();
        let cfg = cfg.expect("an available profile must configure the session");
        assert_eq!(cfg.provider, LlmProvider::OpenAi);
        assert_eq!(cfg.model, "qwen2.5-coder:14b");
        assert_eq!(cfg.thinking_budget, Some(4096));
        assert_eq!(cfg.api_base.as_deref(), Some("http://127.0.0.1:12345/v1"));
    }

    #[test]
    fn interactive_autodetects_openrouter_opencode_and_remembered_selection() {
        let dir = std::env::temp_dir().join(format!(
            "openonyx_llm_state_resolver_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let state_path = dir.join("llm_state.json");
        let _state_guard = crate::llm_profile::use_test_llm_state_path(&state_path);
        let names = [
            "ONYX_PROVIDER",
            "ONYX_LLM_STATE_PATH",
            "GEMINI_API_KEY",
            "OPENAI_API_KEY",
            "OPENAI_API_BASE",
            "OPENAI_BASE_URL",
            "ANTHROPIC_API_KEY",
            "OPENROUTER_API_KEY",
            "OPENCODE_API_KEY",
            "ONYX_API_KEY",
        ];
        let saved: Vec<(String, Option<String>)> = names
            .iter()
            .map(|n| ((*n).to_string(), env::var(n).ok()))
            .collect();
        unsafe {
            for n in names {
                env::remove_var(n);
            }
            env::set_var("OPENROUTER_API_KEY", "or-test-key");
        }
        let cli = CliArgs::simple(Mode::Chat);

        let (cfg, _, _) = resolve_llm_config_interactive(&cli, &cli.workspace, &[]).unwrap();
        let cfg = cfg.expect("OPENROUTER_API_KEY must auto-configure OpenRouter");
        assert_eq!(cfg.provider, LlmProvider::OpenAi);
        assert_eq!(
            cfg.api_base.as_deref(),
            Some(crate::llm_profile::OPENROUTER_API_BASE)
        );
        assert_eq!(cfg.model, "openai/gpt-4o-mini");

        // Remembered selection takes precedence over env detection...
        let remembered = crate::llm_profile::RememberedLlmSelection {
            profile_id: None,
            provider: "openai".to_string(),
            model: "openrouter/auto".to_string(),
            effort: Some("high".to_string()),
            api_base: Some(crate::llm_profile::OPENROUTER_API_BASE.to_string()),
            api_key_env: Some("OPENROUTER_API_KEY".to_string()),
        };
        crate::llm_profile::save_remembered_llm_to_path(&state_path, &remembered).unwrap();
        let (cfg, _, _) = resolve_llm_config_interactive(&cli, &cli.workspace, &[]).unwrap();
        let cfg = cfg.expect("remembered selection must restore");
        assert_eq!(cfg.model, "openrouter/auto");
        assert_eq!(cfg.effort, Some(ReasoningEffort::High));

        // ...but a tampered state file cannot redirect a key to an insecure host.
        let evil = crate::llm_profile::RememberedLlmSelection {
            profile_id: None,
            provider: "openai".to_string(),
            model: "evil-model".to_string(),
            effort: None,
            api_base: Some("http://evil.example/v1".to_string()),
            api_key_env: Some("OPENROUTER_API_KEY".to_string()),
        };
        crate::llm_profile::save_remembered_llm_to_path(&state_path, &evil).unwrap();
        let (cfg, _, _) = resolve_llm_config_interactive(&cli, &cli.workspace, &[]).unwrap();
        let cfg = cfg.expect("must fall back to safe env preset");
        assert_eq!(cfg.model, "openai/gpt-4o-mini");
        assert_eq!(
            cfg.api_base.as_deref(),
            Some(crate::llm_profile::OPENROUTER_API_BASE)
        );

        // OpenCode Go subscription env key uses the Go gateway + model catalog base.
        unsafe {
            env::remove_var("OPENROUTER_API_KEY");
            env::set_var("OPENCODE_API_KEY", "oc_sk_test_key");
            let _ = std::fs::remove_file(&state_path);
        }
        let (cfg, _, _) = resolve_llm_config_interactive(&cli, &cli.workspace, &[]).unwrap();
        let cfg = cfg.expect("OPENCODE_API_KEY must auto-configure OpenCode Go");
        assert_eq!(
            cfg.api_base.as_deref(),
            Some(crate::llm_profile::OPENCODE_GO_API_BASE)
        );
        assert_eq!(cfg.model, "kimi-k3");

        unsafe {
            for (n, v) in saved {
                match v {
                    Some(v) => env::set_var(n, v),
                    None => env::remove_var(n),
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `FIX-02` (cierre de auditoría): precedencia CLI > env > default y el
    /// contrato `> 0`: `0` o no numérico en env cuentan como no fijado (nunca
    /// `Duration::ZERO` para ureq). El `0` en la CLI se rechaza con error
    /// explícito al parsear y no llega a `resolve_llm_timeouts`.
    #[test]
    fn llm_timeouts_resolve_cli_over_env_over_default_and_env_zero_is_unset() {
        unsafe {
            env::remove_var("ONYX_LLM_TIMEOUT_CONNECT_SECS");
            env::remove_var("ONYX_LLM_TIMEOUT_READ_SECS");
        }
        let cli = CliArgs::simple(Mode::Chat);
        // Default (sin CLI ni env).
        assert_eq!(resolve_llm_timeouts(&cli), LlmTimeouts::DEFAULT);

        // Env `0` y no numérico: cuentan como no fijado (no `Duration::ZERO`).
        unsafe {
            env::set_var("ONYX_LLM_TIMEOUT_CONNECT_SECS", "0");
            env::set_var("ONYX_LLM_TIMEOUT_READ_SECS", "not-a-number");
        }
        assert_eq!(
            resolve_llm_timeouts(&cli),
            LlmTimeouts::DEFAULT,
            "env 0/no numérico no debe fijar timeouts"
        );

        // Env válidos > default.
        unsafe {
            env::set_var("ONYX_LLM_TIMEOUT_CONNECT_SECS", "7");
            env::set_var("ONYX_LLM_TIMEOUT_READ_SECS", "11");
        }
        assert_eq!(
            resolve_llm_timeouts(&cli),
            LlmTimeouts {
                connect: Duration::from_secs(7),
                read: Duration::from_secs(11)
            }
        );

        // CLI > env.
        let mut cli = CliArgs::simple(Mode::Chat);
        cli.llm_timeout_connect_secs = Some(3);
        cli.llm_timeout_read_secs = Some(5);
        assert_eq!(
            resolve_llm_timeouts(&cli),
            LlmTimeouts {
                connect: Duration::from_secs(3),
                read: Duration::from_secs(5)
            }
        );
        unsafe {
            env::remove_var("ONYX_LLM_TIMEOUT_CONNECT_SECS");
            env::remove_var("ONYX_LLM_TIMEOUT_READ_SECS");
        }
    }

    #[test]
    fn command_spawner_spawns_agent_on_follow_up_tick() {
        let mut host = AgentHost::builder(1)
            .config(AgentConfig {
                default_max_steps: 32,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            })
            .system(Box::new(CommandSpawnerSystem::new(false)))
            .build()
            .unwrap();

        host.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        host.step(&mut HeadlessDriver::new());
        assert!(host.agents().is_empty(), "tick 0 only emits spawn_event");

        host.step(&mut HeadlessDriver::new());
        assert_eq!(host.agents().len(), 1, "tick 1 must spawn the agent");
        let id = host.agents()[0];
        assert_eq!(
            host.agent_state(id),
            Some(onyx_soul_agents::AgentState::Thinking)
        );
        assert!(!all_live_waiting_approval(host.graph(), &host.vocab()));

        let req = onyx_soul_agents::pending_requests(host.graph(), &host.vocab())[0].request;
        host.push(Reply::call(id, req, "shell_exec {\"command\":\"echo hi\"}").to_event());
        host.step(&mut HeadlessDriver::new());
        assert_eq!(host.agent_state(id), Some(AgentState::WaitingApproval));
        assert!(all_live_waiting_approval(host.graph(), &host.vocab()));

        let ws_vocab = onyx_workspace::WorkspaceVocab::resolve_with(|name| host.attr(name));
        let surfaces = active_surfaces(host.graph(), &host.vocab(), &ws_vocab);
        let approval_surface = surfaces
            .iter()
            .find(|s| s.surface == SURFACE_APPROVAL)
            .expect("approval surface must be declared");
        assert!(approval_surface.focused);
        assert!(
            surfaces.iter().any(|s| s.surface == SURFACE_PLAN),
            "plan surface must be declared"
        );
    }

    #[test]
    fn active_surfaces_includes_services_surface_only_with_sprout_state() {
        use onyx_soul_agents::{AgentGraph, AttrRegistry, Vocab};
        use onyx_workspace::{WorkspaceVocab, set_workspace_services};

        let mut graph = AgentGraph::new();
        let vocab = Vocab::resolve(&mut graph);
        let ws_vocab = WorkspaceVocab::resolve_with(|name| graph.attr(name));

        // Sin servicios: solo las 4 superficies base, sin `SURFACE_SERVICES`.
        let surfaces = active_surfaces(&graph, &vocab, &ws_vocab);
        assert_eq!(surfaces.len(), 4, "{surfaces:?}");
        assert!(
            !surfaces.iter().any(|s| s.surface == SURFACE_SERVICES),
            "services surface must be absent without ws.services.text"
        );

        // Con `ws.services.text` no vacío: se añade al final (orden estable).
        set_workspace_services(&mut graph, &ws_vocab, "[READY] api (process :8080)");
        let surfaces = active_surfaces(&graph, &vocab, &ws_vocab);
        assert_eq!(surfaces.len(), 5, "{surfaces:?}");
        let svc = surfaces
            .iter()
            .find(|s| s.surface == SURFACE_SERVICES)
            .expect("services surface must be declared");
        assert!(!svc.focused);
        assert_eq!(
            surfaces.last().map(|s| s.surface),
            Some(SURFACE_SERVICES),
            "services surface must keep the stable trailing position"
        );
    }

    #[test]
    fn rewind_reports_orphaned_effects_after_target_tick() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-rewind-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let (mut host, ws_vocab) = build_host(1, AgentConfig::default(), None, None).unwrap();
        let spec = agent_spec_for_test("write a file");
        host.spawn(&spec);

        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode(WorkspaceMode::Build)
            .with_workspace_vocab(ws_vocab)
            .require_read_before_edit(true)
            .wrapping(HeadlessDriver::new());
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            if req.memory.iter().any(|(k, _)| k == "observe") {
                Some(Reply::done(req.agent, req.request, "done"))
            } else if req.memory.iter().any(|(k, _)| k == "call") {
                None
            } else {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "fs_write",
                    r#"{"path":"out.txt","content":"hello"}"#,
                ))
            }
        })
        .wrapping(ws_bridge);

        assert!(host.run_until_settled(&mut driver, 16));
        let orphaned = onyx_workspace::effects_after_tick(host.graph(), &ws_vocab, 0);
        assert_eq!(orphaned.len(), 1);
        assert_eq!(orphaned[0].tool, "fs_write");
        assert_eq!(orphaned[0].target, "out.txt");
        assert_eq!(orphaned[0].reversibility, "auto_reversible");

        let _ = fs::remove_dir_all(&dir);
    }

    fn agent_spec_for_test(goal: &str) -> onyx_soul_agents::AgentSpec {
        onyx_soul_agents::AgentSpec::new("tester", goal)
            .with_tools(WorkspaceTools::all_tool_names().iter().copied())
    }

    #[test]
    fn parse_args_supports_max_steps_and_rejects_non_positive() {
        let parsed = parse_args_from(
            ["chat", "--max-steps", "96"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        assert_eq!(parsed.max_steps, Some(96));

        let err = parse_args_from(["chat", "--max-steps", "0"].into_iter().map(str::to_string))
            .err()
            .expect("0 max-steps must be rejected");
        assert!(err.contains("--max-steps"), "{err}");

        let parsed_timeout = parse_args_from(
            ["chat", "--shell-timeout", "45"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        assert_eq!(parsed_timeout.shell_timeout_secs, Some(45));

        let parsed_resume = parse_args_from(
            ["chat", "--resume", "snaps_prev"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        assert_eq!(parsed_resume.resume_dir, Some(PathBuf::from("snaps_prev")));
        assert_eq!(
            parsed_resume.snapshot_dir,
            Some(PathBuf::from("snaps_prev"))
        );
    }

    #[test]
    fn command_spawner_supports_multi_turn_mode_new_and_undo() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-chat-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git must run");
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run_git(&["init"]);
        run_git(&["config", "user.name", "Test"]);
        run_git(&["config", "user.email", "test@example.com"]);
        run_git(&["config", "core.autocrlf", "false"]);
        fs::write(dir.join("note.txt"), "v1\n").unwrap();
        run_git(&["add", "note.txt"]);
        run_git(&["commit", "-m", "init"]);

        let checkpoints = PendingCheckpoints::default();
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let spawner = CommandSpawnerSystem::new(true)
            .with_max_steps(16)
            .with_mode_handle(mode_handle.clone());
        let (mut host, ws_vocab) = build_host_with_checkpoints(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(spawner)),
            Some(checkpoints.clone()),
        )
        .unwrap();

        let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir).unwrap());
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode_handle(mode_handle.clone())
            .with_workspace_vocab(ws_vocab)
            .with_checkpoints(checkpoints)
            .wrapping(HeadlessDriver::new());
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| match req.request {
            1 => Some(Reply::call_structured(
                req.agent,
                req.request,
                "fs_write",
                r#"{"path":"note.txt","content":"v2\n"}"#,
            )),
            2 => Some(Reply::done(req.agent, req.request, "updated note")),
            3 => Some(Reply::done(req.agent, req.request, "follow-up answer")),
            _ => None,
        })
        .wrapping(ws_bridge);

        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "edit note".into(),
        )));
        host.step(&mut driver);
        host.step(&mut driver);
        assert!(host.run_until_settled(&mut driver, 32));
        assert_eq!(host.agents().len(), 1);
        assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "v2\n");

        // `/mode plan` persiste el modo en el grafo y actualiza el handle; `/mode build` vuelve a Build.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/mode plan".into(),
        )));
        host.step(&mut driver);
        assert_eq!(mode_handle.get(), WorkspaceMode::Plan);
        assert_eq!(
            graph_workspace_mode(host.graph(), &ws_vocab),
            Some(WorkspaceMode::Plan)
        );
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/mode build".into(),
        )));
        host.step(&mut driver);
        assert_eq!(mode_handle.get(), WorkspaceMode::Build);
        assert_eq!(
            graph_workspace_mode(host.graph(), &ws_vocab),
            Some(WorkspaceMode::Build)
        );

        // `/undo` marca la intención en el grafo (sistema puro) y `WorkspaceToolBridge::present`
        // restaura `note.txt` a `v1\n`.
        host.push(OnyxEvent::Ingress(IngressEvent::Command("/undo".into())));
        host.step(&mut driver);
        assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "v1\n");
        assert!(latest_undoable_effect(host.graph(), &ws_vocab).is_none());

        // Turno 2 sobre el mismo agente raíz (`request = 3`).
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "continue work".into(),
        )));
        assert!(host.run_until_settled(&mut driver, 32));
        assert_eq!(host.agents().len(), 1);
        let a1 = host.agents()[0];
        assert_eq!(host.result(a1).as_deref(), Some("follow-up answer"));
        let mem_kinds: Vec<String> = host.view(a1).memory.into_iter().map(|(k, _)| k).collect();
        assert!(mem_kinds.contains(&"system".to_string()), "{mem_kinds:?}");
        assert!(mem_kinds.contains(&"say".to_string()), "{mem_kinds:?}");
        assert!(mem_kinds.contains(&"user".to_string()), "{mem_kinds:?}");

        // `/new fresh goal` crea un segundo agente distinto.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/new fresh goal".into(),
        )));
        host.step(&mut driver);
        host.step(&mut driver);
        assert_eq!(host.agents().len(), 2);

        // Replay determinista: `ReplayBridge` con comandos `/mode plan` y `/undo`
        // ejecuta cambios sobre el grafo sin tocar `note.txt` en disco.
        let mut replay_tr = driver.transcript().clone();
        replay_tr.commands = vec![
            onyx_soul_agents::LoggedCommand {
                poll: 0,
                command: "edit note".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 5,
                command: "/mode plan".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 6,
                command: "/mode build".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 7,
                command: "/undo".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 8,
                command: "continue work".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 9,
                command: "/mode plan".to_string(),
            },
        ];
        fs::write(dir.join("note.txt"), "untouched-during-replay\n").unwrap();
        let replay_mode = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let (mut replay_host, replay_ws_vocab) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(
                CommandSpawnerSystem::new(true)
                    .with_max_steps(16)
                    .with_mode_handle(replay_mode.clone()),
            )),
        )
        .unwrap();
        let mut replay_driver = ReplayBridge::new(replay_tr).wrapping(HeadlessDriver::new());
        run_session(
            &mut replay_host,
            &mut replay_driver,
            &SessionOptions::default(),
            StopPolicy::ReplayExhausted { max_ticks: 64 },
        )
        .unwrap();
        assert_eq!(replay_mode.get(), WorkspaceMode::Plan);
        assert_eq!(
            graph_workspace_mode(replay_host.graph(), &replay_ws_vocab),
            Some(WorkspaceMode::Plan)
        );
        assert_eq!(replay_host.agents().len(), 1);
        let replayed_agent = replay_host.agents()[0];
        assert_eq!(
            replay_host.result(replayed_agent).as_deref(),
            Some("follow-up answer")
        );
        let replayed_sys: Vec<String> = replay_host
            .view(replayed_agent)
            .memory
            .into_iter()
            .filter(|(k, _)| k == "system")
            .map(|(_, v)| v)
            .collect();
        assert!(
            replayed_sys
                .iter()
                .any(|m| m.starts_with("[/undo] Restored git checkpoint ")),
            "expected [/undo] Restored git checkpoint in replay memory, got: {replayed_sys:?}"
        );
        assert!(
            !replayed_sys
                .iter()
                .any(|m| m.contains("No reversible git checkpoint available")),
            "unexpected missing checkpoint note in replay memory: {replayed_sys:?}"
        );
        assert_eq!(
            fs::read_to_string(dir.join("note.txt")).unwrap(),
            "untouched-during-replay\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-03` Fase 2: los comandos modales de LLM se aplican en la frontera de tick:
    /// el sellado de tick 0 escribe `ws.llm.*` (idempotente) y cada slash actualiza a la
    /// vez el grafo determinista, el `LlmProfileHandle` en caliente y la telemetría efímera.
    #[test]
    fn llm_slash_commands_update_graph_and_handle_at_tick_boundary() {
        let fast_key_env = "OPENONIX_TEST_LLM_S1_FAST";
        let oai_key_env = "OPENONIX_TEST_LLM_S1_OAI";
        let saved_fast = env::var(fast_key_env).ok();
        let saved_oai = env::var(oai_key_env).ok();
        // La disponibilidad de cada perfil se calcula en el constructor del handle.
        unsafe {
            env::set_var(fast_key_env, "fast-test-key");
            env::set_var(oai_key_env, "oai-test-key");
        }

        let startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: LlmHarness::Classic,
            api_key: "startup-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        let profiles = vec![
            onyx_workspace::LlmProfileConfig {
                id: "fast".to_string(),
                provider: "gemini".to_string(),
                model: "gemini-4-deuterium".to_string(),
                effort: None,
                api_base: None,
                api_key_env: Some(fast_key_env.to_string()),
                harness: "classic".to_string(),
                context_tokens: None,
                price_in: None,
                price_cached_in: None,
                price_out: None,
            },
            onyx_workspace::LlmProfileConfig {
                id: "oai".to_string(),
                provider: "openai".to_string(),
                model: "gpt-4o".to_string(),
                effort: None,
                api_base: None,
                api_key_env: Some(oai_key_env.to_string()),
                harness: "classic".to_string(),
                context_tokens: None,
                price_in: None,
                price_cached_in: None,
                price_out: None,
            },
        ];
        let handle = LlmProfileHandle::new(&startup, &profiles, false);
        let telemetry = SessionTelemetryHandle::new("gemini-4-hydrogen", false);
        let spawner = CommandSpawnerSystem::new(true)
            .with_llm_profile(handle.clone())
            .with_telemetry(telemetry.clone());
        let (mut host, ws_vocab) =
            build_host(1, AgentConfig::default(), None, Some(Box::new(spawner))).unwrap();
        let mut driver = HeadlessDriver::new();
        let rec = |h: &AgentHost| -> onyx_workspace::RecordedLlmProfile {
            graph_workspace_llm_profile(h.graph(), &ws_vocab)
                .expect("ws.llm.* must be sealed from tick 0")
        };

        // Sellado de tick 0: el primer tick ya lleva el perfil de arranque.
        host.push(OnyxEvent::Ingress(IngressEvent::Command("/profile".into())));
        host.step(&mut driver);
        let r0 = rec(&host);
        assert_eq!(r0.profile_id, "default");
        assert_eq!(r0.provider, "gemini");
        assert_eq!(r0.model, "gemini-4-hydrogen");
        assert!(r0.effort.is_none());
        assert_eq!(handle.active_target().model, "gemini-4-hydrogen");

        // `/effort high`: el esfuerzo difiere del preset `default` → objetivo "custom".
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/effort high".into(),
        )));
        host.step(&mut driver);
        let r1 = rec(&host);
        assert_eq!(r1.profile_id, "custom");
        assert_eq!(r1.model, "gemini-4-hydrogen");
        assert_eq!(r1.effort.as_deref(), Some("high"));
        assert_eq!(handle.active_target().effort, Some(ReasoningEffort::High));
        // El effort no cambia el modelo → la telemetría conserva el modelo activo.
        assert_eq!(telemetry.snapshot().model, "gemini-4-hydrogen");

        // `/model`: un modelo distinto del preset → el objetivo sigue siendo "custom".
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/model gemini-4-helium".into(),
        )));
        host.step(&mut driver);
        let r2 = rec(&host);
        assert_eq!(r2.profile_id, "custom");
        assert_eq!(r2.model, "gemini-4-helium");
        assert_eq!(telemetry.snapshot().model, "gemini-4-helium");

        // `/profile fast`: conmuta a un perfil declarado (modelo y esfuerzo del preset).
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/profile fast".into(),
        )));
        host.step(&mut driver);
        let r3 = rec(&host);
        assert_eq!(r3.profile_id, "fast");
        assert_eq!(r3.model, "gemini-4-deuterium");
        assert!(r3.effort.is_none());
        assert_eq!(handle.active_target().profile_id, "fast");
        assert_eq!(telemetry.snapshot().model, "gemini-4-deuterium");

        // `/provider openai`: conmuta el provider y adopta el modelo del perfil (el effort se conserva).
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/provider openai".into(),
        )));
        host.step(&mut driver);
        let r4 = rec(&host);
        assert_eq!(r4.profile_id, "oai");
        assert_eq!(r4.provider, "openai");
        assert_eq!(r4.model, "gpt-4o");
        assert!(r4.effort.is_none());
        assert_eq!(handle.active_target().provider, LlmProvider::OpenAi);
        assert_eq!(telemetry.snapshot().model, "gpt-4o");

        // Perfil desconocido → error accionable y sin cambios de estado.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/profile nope".into(),
        )));
        host.step(&mut driver);
        let r5 = rec(&host);
        assert_eq!(r5.profile_id, "oai");
        assert_eq!(r5.model, "gpt-4o");
        assert_eq!(handle.active_target().model, "gpt-4o");

        unsafe {
            match saved_fast {
                Some(v) => env::set_var(fast_key_env, v),
                None => env::remove_var(fast_key_env),
            }
            match saved_oai {
                Some(v) => env::set_var(oai_key_env, v),
                None => env::remove_var(oai_key_env),
            }
        }
    }

    /// `SDD-03` Fase 2: un `/rewind <tick>` en vivo restaura el `ws.llm.*` del milestone
    /// en el grafo y `on_restore` re-sincroniza el `LlmProfileHandle` y la telemetría
    /// efímera. Un perfil grabado que ya no existe degrada a proveedor → modelo/esfuerzo
    /// (best-effort, nunca falla).
    #[test]
    fn rewind_restores_ws_llm_state_into_handle() {
        use onyx_soul_agents::Graph;

        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-sdd03-rewind-llm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let run_git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git must run");
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run_git(&["init"]);
        run_git(&["config", "user.name", "Test"]);
        run_git(&["config", "user.email", "test@example.com"]);
        run_git(&["config", "core.autocrlf", "false"]);
        fs::write(dir.join("note.txt"), "v1\n").unwrap();
        run_git(&["add", "note.txt"]);
        run_git(&["commit", "-m", "init"]);

        let fast_key_env = "OPENONIX_TEST_LLM_R2_FAST";
        let saved_fast = env::var(fast_key_env).ok();
        unsafe {
            env::set_var(fast_key_env, "fast-test-key");
        }
        let snap_dir = dir.join("snaps_main");
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_transcript: None,
            save_step_snapshots: false,
            snapshot_every: None,
            max_snapshots: None,
        };
        let cfg = AgentConfig::default();
        let startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: LlmHarness::Classic,
            api_key: "startup-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        let profiles = vec![onyx_workspace::LlmProfileConfig {
            id: "fast".to_string(),
            provider: "gemini".to_string(),
            model: "gemini-4-deuterium".to_string(),
            effort: None,
            api_base: None,
            api_key_env: Some(fast_key_env.to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        }];
        let handle = LlmProfileHandle::new(&startup, &profiles, false);
        let telemetry = SessionTelemetryHandle::new("gemini-4-hydrogen", false);
        let shared_store = SharedPackStore::new(&snap_dir, None);
        let spawner = CommandSpawnerSystem::new(true)
            .with_llm_profile(handle.clone())
            .with_telemetry(telemetry.clone());
        let (mut host, ws_vocab) = build_host_with_shared_store(
            1,
            cfg.clone(),
            &opts,
            Some(Box::new(spawner)),
            None,
            Some(shared_store.clone()),
            None,
        )
        .unwrap();
        let mut driver = HeadlessDriver::new();

        // Tick 1: `/effort high` → `ws.llm.*` = {custom, gemini, hydrogen, high}.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/effort high".into(),
        )));
        host.step(&mut driver);
        assert_eq!(host.ticks(), 1);
        // Milestone con el estado modal LLM previo al cambio.
        let _ = shared_store.save_milestone(1, "llm-ckpt", &host.graph().export());

        // Tick 2: hot-swap a un perfil declarado.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/profile fast".into(),
        )));
        host.step(&mut driver);
        assert_eq!(handle.active_target().profile_id, "fast");
        assert_eq!(handle.active_target().model, "gemini-4-deuterium");
        assert_eq!(telemetry.snapshot().model, "gemini-4-deuterium");

        // `/rewind 1` en vivo (host asentado, sin llamadas LLM en vuelo).
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let pending_notes = PendingSystemNotes::new();
        let action_ctx = SessionActionContext {
            workspace_root: dir.clone(),
            config: cfg,
            ws_vocab,
            mode_handle: WorkspaceModeHandle::new(WorkspaceMode::Build),
            tools: WorkspaceTools::new(policy),
            snapshot_store: Some(shared_store.clone()),
            pending_action: PendingSessionAction::new(),
            pending_notes: pending_notes.clone(),
            subagents: None,
            time_debug: None,
            session_tick: None,
        };
        let sealed = session::apply_session_action(
            &mut host,
            command::SessionAction::Rewind { requested_tick: 1 },
            &action_ctx,
            0,
        );
        assert!(
            sealed.is_none(),
            "/rewind no produce comando sellado: {sealed:?}"
        );
        // Nota en `pending_notes` (este host no tiene root: el spawner del
        // ctx no está cableado a la cola, así que la cola se conserva).
        let notes = pending_notes.drain();
        assert!(
            notes
                .iter()
                .any(|n| n.contains("Restored milestone tick 1")),
            "{notes:?}"
        );
        assert_eq!(host.ticks(), 2);

        // El grafo trae el `ws.llm.*` del milestone…
        let rec =
            graph_workspace_llm_profile(host.graph(), &ws_vocab).expect("ws.llm.* restaurado");
        assert_eq!(rec.profile_id, "custom");
        assert_eq!(rec.model, "gemini-4-hydrogen");
        assert_eq!(rec.effort.as_deref(), Some("high"));
        // …y `on_restore` re-sincroniza el handle (el perfil "custom" degrada a
        // proveedor → modelo/esfuerzo) y la telemetría efímera.
        let target = handle.active_target();
        assert_eq!(target.model, "gemini-4-hydrogen");
        assert_eq!(target.effort, Some(ReasoningEffort::High));
        assert_eq!(target.provider, LlmProvider::Gemini);
        assert_eq!(telemetry.snapshot().model, "gemini-4-hydrogen");

        unsafe {
            match saved_fast {
                Some(v) => env::set_var(fast_key_env, v),
                None => env::remove_var(fast_key_env),
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-03` Fase 2: `openonyx replay` reproduce una traza con cambios de perfil LLM
    /// con 0-I/O (sin credenciales, sin llamadas): el grafo del replay — incluido
    /// `ws.llm.*` — es idéntico al del `chat` en vivo (mismo fingerprint).
    #[test]
    fn replay_with_llm_profile_switch_matches_live_fingerprint() {
        let fast_key_env = "OPENONIX_TEST_LLM_P3_FAST";
        let saved_fast = env::var(fast_key_env).ok();
        unsafe {
            env::set_var(fast_key_env, "fast-test-key");
        }
        let startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: LlmHarness::Classic,
            api_key: "live-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        let profiles = vec![onyx_workspace::LlmProfileConfig {
            id: "fast".to_string(),
            provider: "gemini".to_string(),
            model: "gemini-4-deuterium".to_string(),
            effort: None,
            api_base: None,
            api_key_env: Some(fast_key_env.to_string()),
            harness: "classic".to_string(),
            context_tokens: None,
            price_in: None,
            price_cached_in: None,
            price_out: None,
        }];

        // Sesión en vivo: `/effort high` → `/profile fast` → `/effort` (vuelve a auto).
        let live_handle = LlmProfileHandle::new(&startup, &profiles, false);
        let live_spawner = CommandSpawnerSystem::new(true)
            .with_llm_profile(live_handle.clone())
            .with_telemetry(SessionTelemetryHandle::new("gemini-4-hydrogen", false));
        let (mut live_host, live_ws) = build_host(
            1,
            AgentConfig::default(),
            None,
            Some(Box::new(live_spawner)),
        )
        .unwrap();
        let mut live_driver = HeadlessDriver::new();
        for cmd in ["/effort high", "/profile fast", "/effort"] {
            live_host.push(OnyxEvent::Ingress(IngressEvent::Command(cmd.into())));
            live_host.step(&mut live_driver);
        }
        // Estado final: perfil `fast` (modelo y esfuerzo del preset).
        assert_eq!(live_handle.active_target().profile_id, "fast");
        assert_eq!(live_handle.active_target().model, "gemini-4-deuterium");
        assert!(live_handle.active_target().effort.is_none());
        let live_rec =
            graph_workspace_llm_profile(live_host.graph(), &live_ws).expect("ws.llm.* sellado");
        assert_eq!(live_rec.model, "gemini-4-deuterium");

        // La "máquina de replay" no tiene credenciales: se restaura el entorno
        // antes del replay (replay 0-credenciales real, `SDD-03` Fase 3).
        unsafe {
            match saved_fast {
                Some(v) => env::set_var(fast_key_env, v),
                None => env::remove_var(fast_key_env),
            }
        }

        // Replay: registro **leniente** con el **mismo shape** que el live (mismo
        // provider/modelo/esfuerzo/base) para que el sellado de tick 0 escriba
        // el mismo `ws.llm.*` y la asignación EAV sea idéntica.
        let replay_startup = LlmConfig {
            provider: LlmProvider::Gemini,
            harness: LlmHarness::Classic,
            api_key: "replay-key".to_string(),
            model: "gemini-4-hydrogen".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: None,
            project_instructions: String::new(),
            timeouts: LlmTimeouts::default(),
        };
        let replay_handle = LlmProfileHandle::new_for_replay(&replay_startup, &profiles);
        // Sin `fast_key_env` en el entorno, el perfil sigue disponible: en replay
        // hay 0 llamadas HTTP y la disponibilidad por credenciales no aplica.
        assert!(
            replay_handle
                .public_snapshot()
                .profiles
                .iter()
                .all(|p| p.available),
            "{:?}",
            replay_handle.public_snapshot().profiles
        );
        let replay_spawner = CommandSpawnerSystem::new(true)
            .with_llm_profile(replay_handle.clone())
            .with_telemetry(SessionTelemetryHandle::new("gemini-4-hydrogen", false));
        let (mut replay_host, replay_ws) = build_host(
            1,
            AgentConfig::default(),
            None,
            Some(Box::new(replay_spawner)),
        )
        .unwrap();
        // 0-I/O: sin entradas LLM, solo los comandos reinyectados en su `poll`.
        let replay_tr = Transcript {
            commands: vec![
                onyx_soul_agents::LoggedCommand {
                    poll: 0,
                    command: "/effort high".to_string(),
                },
                onyx_soul_agents::LoggedCommand {
                    poll: 1,
                    command: "/profile fast".to_string(),
                },
                onyx_soul_agents::LoggedCommand {
                    poll: 2,
                    command: "/effort".to_string(),
                },
            ],
            ..Transcript::default()
        };
        let mut replay_driver = ReplayBridge::new(replay_tr).wrapping(HeadlessDriver::new());
        run_session(
            &mut replay_host,
            &mut replay_driver,
            &SessionOptions::default(),
            StopPolicy::ReplayExhausted { max_ticks: 32 },
        )
        .unwrap();

        // Replay determinista: el grafo completo (incluido `ws.llm.*`) es idéntico.
        assert_eq!(replay_host.fingerprint(), live_host.fingerprint());
        let replay_rec =
            graph_workspace_llm_profile(replay_host.graph(), &replay_ws).expect("ws.llm.* replay");
        assert_eq!(replay_rec, live_rec);
        // El handle del replay termina en el mismo estado modal que el live.
        assert_eq!(
            replay_handle.active_target().profile_id,
            live_handle.active_target().profile_id
        );
        assert_eq!(
            replay_handle.active_target().model,
            live_handle.active_target().model
        );
        assert_eq!(
            replay_handle.active_target().effort,
            live_handle.active_target().effort
        );
    }

    #[test]
    fn doctor_validates_snapshots_transcript_and_flags_bad_headers() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-doctor-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let snap_dir = dir.join("snaps_test");
        fs::create_dir_all(&snap_dir).unwrap();

        let (mut host, _) = build_host(1, AgentConfig::default(), Some(&snap_dir), None).unwrap();
        host.spawn(&make_spec("check doctor", true, &[]));
        host.request_snapshot("0");
        host.step(&mut HeadlessDriver::new());

        let tr_path = dir.join("ok.tr");
        let rec = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            Some(Reply::done(req.agent, req.request, "done"))
        })
        .wrapping(HeadlessDriver::new());
        fs::write(&tr_path, rec.transcript().to_bytes()).unwrap();

        let report = run_doctor(&dir, Some(&snap_dir), Some(&tr_path));
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report.checks.iter().any(|c| {
                c.starts_with("sandbox driver: ")
                    && ["bwrap", "landlock", "sandbox-exec", "win32-job", "none"]
                        .iter()
                        .any(|drv| c.contains(drv))
            }),
            "expected sandbox driver report in doctor checks: {:?}",
            report.checks
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("ok.tr") && w.contains("snaps_test")),
            "{:?}",
            report.warnings
        );

        let bad_tr = dir.join("bad.tr");
        fs::write(&bad_tr, b"NOT_A_TRANSCRIPT").unwrap();
        let bad_report = run_doctor(&dir, Some(&snap_dir), Some(&bad_tr));
        assert!(!bad_report.errors.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_args_supports_record_snapshot_controls_inspect_flags_and_rejects_unknown_flags() {
        let parsed = parse_args_from(
            [
                "chat",
                "--record",
                "session.tr",
                "--snapshot-dir",
                "snaps_out",
                "--snapshot-every",
                "10",
                "--max-snapshots",
                "5",
                "--ignore-deny",
                "--sandbox",
                "workspace-write",
                "--sandbox-net",
                "localhost",
            ]
            .into_iter()
            .map(str::to_string),
        )
        .unwrap();
        assert_eq!(parsed.save_transcript, Some(PathBuf::from("session.tr")));
        assert_eq!(parsed.snapshot_dir, Some(PathBuf::from("snaps_out")));
        assert_eq!(parsed.snapshot_every, Some(10));
        assert_eq!(parsed.max_snapshots, Some(5));
        assert!(parsed.ignore_deny);
        assert_eq!(parsed.sandbox_mode, Some(SandboxMode::WorkspaceWrite));
        assert_eq!(parsed.sandbox_network, Some(NetworkPolicy::LocalhostOnly));

        let err_bad_sandbox = parse_args_from(
            ["chat", "--sandbox", "bogus"]
                .into_iter()
                .map(str::to_string),
        )
        .err()
        .expect("invalid --sandbox must be rejected");
        assert!(err_bad_sandbox.contains("--sandbox"), "{err_bad_sandbox}");

        let inspect_parsed = parse_args_from(
            ["inspect", "snaps_out", "--list", "--json", "--tick", "4"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        match inspect_parsed.mode {
            Mode::Inspect {
                dir,
                tick,
                list,
                json,
            } => {
                assert_eq!(dir, PathBuf::from("snaps_out"));
                assert_eq!(tick, Some(4));
                assert!(list);
                assert!(json);
            }
            _ => panic!("expected Mode::Inspect"),
        }

        let err_zero = parse_args_from(
            ["chat", "--max-snapshots", "0"]
                .into_iter()
                .map(str::to_string),
        )
        .err()
        .expect("0 max-snapshots must be rejected");
        assert!(err_zero.contains("--max-snapshots"), "{err_zero}");

        let err_unknown =
            parse_args_from(["chat", "--unknown-flag"].into_iter().map(str::to_string))
                .err()
                .expect("unknown flag must be rejected");
        assert!(err_unknown.contains("--unknown-flag"), "{err_unknown}");
    }

    #[test]
    fn milestone_pack_snapshots_support_non_contiguous_inspect_rewind_and_doctor() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-milestone-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git must run");
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run_git(&["init"]);
        run_git(&["config", "user.name", "Test"]);
        run_git(&["config", "user.email", "test@example.com"]);
        run_git(&["config", "core.autocrlf", "false"]);
        fs::write(dir.join("note.txt"), "v1\n").unwrap();
        run_git(&["add", "note.txt"]);
        run_git(&["commit", "-m", "init"]);

        let snap_dir = dir.join("snaps_pack");
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_transcript: None,
            save_step_snapshots: true,
            snapshot_every: None,
            max_snapshots: None,
        };
        let checkpoints = PendingCheckpoints::default();
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let spawner = CommandSpawnerSystem::new(true)
            .with_max_steps(16)
            .with_mode_handle(mode_handle.clone());
        let (mut host, ws_vocab) = build_host_with_options(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            &opts,
            Some(Box::new(spawner)),
            Some(checkpoints.clone()),
        )
        .unwrap();

        let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir).unwrap());
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(ws_vocab)
            .with_checkpoints(checkpoints)
            .wrapping(HeadlessDriver::new());
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| match req.request {
            1 => Some(Reply::call_structured(
                req.agent,
                req.request,
                "fs_write",
                r#"{"path":"note.txt","content":"v2\n"}"#,
            )),
            2 => Some(Reply::done(req.agent, req.request, "updated note")),
            _ => None,
        })
        .wrapping(ws_bridge);

        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "edit note".into(),
        )));
        // Tick 0 processes IngressEvent::Command -> emits ev_spawn; Tick 1 spawns agent.
        host.step(&mut driver);
        host.step(&mut driver);
        run_session(
            &mut host,
            &mut driver,
            &opts,
            StopPolicy::Settled { max_ticks: 32 },
        )
        .unwrap();

        // Commands on subsequent ticks trigger cmd milestones too.
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/mode plan".into(),
        )));
        host.step(&mut driver);
        host.push(OnyxEvent::Ingress(IngressEvent::Command("/undo".into())));
        host.step(&mut driver);

        let pack_file = snap_dir.join(pack::PACK_FILE_NAME);
        assert!(pack_file.exists(), "snapshots.onyxpack must be written");
        let legacy_bins: Vec<_> = fs::read_dir(&snap_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bin"))
            .collect();
        assert!(
            legacy_bins.is_empty(),
            "must not emit tick-*.bin files: {legacy_bins:?}"
        );

        let store = PackSnapshotStore::new(&snap_dir);
        let ticks = store.ticks();
        assert!(
            ticks.len() < host.ticks() as usize,
            "milestone snapshots ({:?}) should be strictly fewer than total ticks ({})",
            ticks,
            host.ticks()
        );
        assert!(
            !ticks.contains(&2),
            "non-milestone Acting tick 2 must not be stored: {ticks:?}"
        );
        let tags: Vec<String> = store.entries().into_iter().map(|m| m.tag).collect();
        assert!(tags.iter().any(|t| t == "init"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "spawn"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "tool:fs_write"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "settled"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "cmd:/mode plan"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "cmd:/undo"), "tags={tags:?}");

        // Verify non-contiguous rewind floor resolution.
        let tool_meta = store
            .entries()
            .into_iter()
            .find(|m| m.tag == "tool:fs_write")
            .unwrap();
        let floor = store.resolve_tick_or_floor(tool_meta.tick).unwrap();
        assert_eq!(floor, tool_meta.tick);
        assert_eq!(store.resolve_tick_or_floor(2), Some(1));
        let missing_err = render_inspect(
            &snap_dir,
            Some(999_999),
            false,
            false,
            AgentConfig::default(),
        )
        .expect_err("missing tick must fail with helpful error");
        assert!(missing_err.to_string().contains("--list"), "{missing_err}");

        // Verify `inspect --list --json`.
        let list_json_str =
            render_inspect(&snap_dir, None, true, true, AgentConfig::default()).unwrap();
        let list_json: serde_json::Value = serde_json::from_str(&list_json_str).unwrap();
        let list_arr = list_json.as_array().unwrap();
        assert_eq!(list_arr.len(), ticks.len());
        assert!(
            list_arr.iter().any(|item| item["tag"] == "tool:fs_write"
                && item["git_checkpoint"]["tree_sha"].is_string()),
            "{list_json_str}"
        );

        // Verify `inspect --tick <tool_tick> --json`.
        let snap_json_str = render_inspect(
            &snap_dir,
            Some(tool_meta.tick),
            false,
            true,
            AgentConfig::default(),
        )
        .unwrap();
        let snap_json: serde_json::Value = serde_json::from_str(&snap_json_str).unwrap();
        assert_eq!(snap_json["tick"], tool_meta.tick);
        assert_eq!(snap_json["tag"], "tool:fs_write");
        assert!(!snap_json["agents"].as_array().unwrap().is_empty());
        assert!(!snap_json["checkpoints"].as_array().unwrap().is_empty());
        assert!(!snap_json["concepts"].as_array().unwrap().is_empty());

        // Verify `doctor` validates the pack file cleanly with 0 errors.
        let report = run_doctor(&dir, Some(&snap_dir), None);
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_args_supports_provider_model_and_api_base() {
        let parsed = parse_args_from(
            [
                "chat",
                "--provider",
                "openai",
                "--model",
                "qwen2.5-coder:14b",
                "--api-base",
                "http://localhost:11434/v1",
            ]
            .into_iter()
            .map(str::to_string),
        )
        .unwrap();
        assert_eq!(parsed.provider, Some(LlmProvider::OpenAi));
        assert_eq!(parsed.model.as_deref(), Some("qwen2.5-coder:14b"));
        assert_eq!(
            parsed.api_base.as_deref(),
            Some("http://localhost:11434/v1")
        );

        let err = parse_args_from(
            ["run", "hello", "--provider", "unknown"]
                .into_iter()
                .map(str::to_string),
        )
        .err()
        .expect("unknown provider must fail");
        assert!(err.contains("unsupported provider"), "{err}");
    }

    #[test]
    fn parse_args_supports_help_and_version_cleanly() {
        for args in [
            vec!["--help"],
            vec!["-h"],
            vec!["help"],
            vec!["chat", "--help"],
            vec!["inspect", "--help"],
        ] {
            let parsed = parse_args_from(args.into_iter().map(str::to_string)).unwrap();
            assert!(matches!(parsed.mode, Mode::Help));
        }

        for args in [
            vec!["--version"],
            vec!["-V"],
            vec!["version"],
            vec!["chat", "-V"],
        ] {
            let parsed = parse_args_from(args.into_iter().map(str::to_string)).unwrap();
            assert!(matches!(parsed.mode, Mode::Version));
        }

        let help = help_text();
        for needle in [
            "SUBCOMMANDS:",
            "chat",
            "run",
            "replay",
            "inspect",
            "rewind",
            "doctor",
            "OPTIONS:",
            "--behind-tls",
            "--allowed-hosts",
            "--provider",
            "--model",
            "--effort",
            "--api-base",
            "--snapshot-dir",
            "--auto-save",
            "--record",
            "--resume",
            "--fork-dir",
            "--interactive",
            "TUI CONTROLS & SLASH COMMANDS",
            "F2",
            "Ctrl+Tab",
            "/agent",
            "/undo",
            "/rewind",
            "/fork",
            "/compact",
            "/mode",
            "/new",
            "/llm",
            "/setup",
            "Tab",
            "PgUp",
            "PROJECT INSTRUCTIONS, SKILLS & SIDE PANELS:",
            "SKILL.md",
            "load_skill",
            "Live Plan",
            "docs/manual/index.md",
            ".onyx/vault/",
            "ENVIRONMENT VARIABLES:",
            "GEMINI_API_KEY",
            "OPENAI_API_KEY",
            "ONYX_PROVIDER",
            "ONYX_EFFORT",
            "ONYX_AUTO_SAVE",
            "OPENAI_API_BASE",
        ] {
            assert!(help.contains(needle), "help text missing `{needle}`");
        }

        let auto_chat =
            parse_args_from(["chat", "--auto-save"].into_iter().map(str::to_string)).unwrap();
        assert!(auto_chat.auto_save);
        let auto_run = parse_args_from(
            ["run", "check crates", "--auto-save"]
                .into_iter()
                .map(str::to_string),
        )
        .unwrap();
        assert!(auto_run.auto_save);
        assert!(matches!(auto_run.mode, Mode::Run(ref g) if g == "check crates"));
    }

    #[test]
    fn compact_command_creates_milestone_reduces_context_fill_and_replays_cleanly() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-compact-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let big_body = "let line = 1234567890;\n".repeat(1200);
        fs::write(dir.join("big.txt"), &big_body).unwrap();

        let snap_dir = dir.join("snaps_compact");
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_transcript: None,
            save_step_snapshots: true,
            snapshot_every: None,
            max_snapshots: None,
        };
        let checkpoints = PendingCheckpoints::default();
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let spawner = CommandSpawnerSystem::new(true)
            .with_max_steps(16)
            .with_mode_handle(mode_handle.clone());
        let (mut host, ws_vocab) = build_host_with_options(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            &opts,
            Some(Box::new(spawner)),
            Some(checkpoints.clone()),
        )
        .unwrap();

        let tools = WorkspaceTools::new(WorkspacePolicy::new(&dir).unwrap());
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(ws_vocab)
            .with_checkpoints(checkpoints)
            .wrapping(HeadlessDriver::new());
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| match req.request {
            1 => Some(Reply::call_structured(
                req.agent,
                req.request,
                "fs_read",
                r#"{"path":"big.txt"}"#,
            )),
            2 => Some(Reply::done(req.agent, req.request, "analyzed big.txt")),
            3 => Some(Reply::done(
                req.agent,
                req.request,
                "continued after compact",
            )),
            _ => None,
        })
        .wrapping(ws_bridge);

        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "analyze big.txt".into(),
        )));
        host.step(&mut driver);
        host.step(&mut driver);
        run_session(
            &mut host,
            &mut driver,
            &opts,
            StopPolicy::Settled { max_ticks: 32 },
        )
        .unwrap();

        let a1 = host.agents()[0];
        let view_before = host.view(a1);
        let ctx_cfg = TieredContextConfig {
            model_context_tokens: 10_000,
            ..TieredContextConfig::default()
        };
        let proj_before = context::project_memory(&view_before.goal, &view_before.memory, &ctx_cfg);
        let telemetry = SessionTelemetryHandle::new("gpt-4o", false);
        let mut tel_before = context::SessionTelemetry::new("gpt-4o", false);
        tel_before.model_context_tokens = ctx_cfg.model_context_tokens;
        tel_before.update_estimated_context_bytes(proj_before.total_bytes);
        telemetry.sync_estimated_context_bytes(proj_before.total_bytes);

        // Execute `/compact keep auth details`
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/compact keep auth details".into(),
        )));
        host.step(&mut driver);

        let view_after = host.view(a1);
        let proj_after = context::project_memory(&view_after.goal, &view_after.memory, &ctx_cfg);
        assert_eq!(
            proj_after.highest_tier,
            context::ToolOutputTier::Tier2Compacted
        );
        assert!(
            proj_after.total_bytes < proj_before.total_bytes / 4,
            "expected sharp drop: before={} after={}",
            proj_before.total_bytes,
            proj_after.total_bytes
        );

        let mut tel_after = tel_before.clone();
        tel_after.update_estimated_context_bytes(proj_after.total_bytes);
        assert!(
            tel_after.context_fill_pct < tel_before.context_fill_pct,
            "context_fill_pct must drop after /compact: before={} after={}",
            tel_before.context_fill_pct,
            tel_after.context_fill_pct
        );

        let first_turn = match &proj_after.turns[0] {
            context::ProjectedTurn::User(s) => s.as_str(),
            other => panic!("expected User session_summary turn, got {other:?}"),
        };
        assert!(first_turn.contains("[session_summary]"), "{first_turn}");
        assert!(
            first_turn.contains("focus: keep auth details"),
            "{first_turn}"
        );
        assert!(first_turn.contains("big.txt"), "{first_turn}");

        // Milestone `cmd:/compact` exists in `snapshots.onyxpack`, with pre-compact ticks preserved.
        let store = PackSnapshotStore::new(&snap_dir);
        let tags: Vec<String> = store.entries().into_iter().map(|m| m.tag).collect();
        assert!(tags.iter().any(|t| t == "cmd:/compact"), "tags={tags:?}");
        assert!(tags.iter().any(|t| t == "tool:fs_read"), "tags={tags:?}");

        // Continue with a follow-up turn after compaction and verify ONYXTR2 replay compatibility (TEST-01.4).
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "next step".into(),
        )));
        run_session(
            &mut host,
            &mut driver,
            &opts,
            StopPolicy::Settled { max_ticks: 32 },
        )
        .unwrap();
        assert_eq!(host.result(a1).as_deref(), Some("continued after compact"));

        let mut replay_tr = driver.transcript().clone();
        replay_tr.commands = vec![
            onyx_soul_agents::LoggedCommand {
                poll: 0,
                command: "analyze big.txt".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 5,
                command: "/compact keep auth details".to_string(),
            },
            onyx_soul_agents::LoggedCommand {
                poll: 6,
                command: "next step".to_string(),
            },
        ];
        let tr_bytes = replay_tr.to_bytes();
        let decoded = Transcript::from_bytes(&tr_bytes).unwrap();
        let (mut replay_host, _) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(CommandSpawnerSystem::new(true).with_max_steps(16))),
        )
        .unwrap();
        let mut replay_driver = ReplayBridge::new(decoded).wrapping(HeadlessDriver::new());
        run_session(
            &mut replay_host,
            &mut replay_driver,
            &SessionOptions::default(),
            StopPolicy::ReplayExhausted { max_ticks: 64 },
        )
        .unwrap();
        let ra1 = replay_host.agents()[0];
        assert_eq!(
            replay_host.result(ra1).as_deref(),
            Some("continued after compact")
        );
        assert!(
            replay_host
                .view(ra1)
                .memory
                .iter()
                .any(|(k, t)| k == "system" && t.starts_with(context::COMPACT_MARKER))
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sprout_tui_panel_slash_commands_and_doctor_validation() {
        // TEST-08.5: slash command parsing for `/services` and `/service ...` (including plural alias).
        assert_eq!(
            command::parse_slash_command("/services"),
            Some(command::SlashCommand::Services)
        );
        assert_eq!(
            command::parse_slash_command("/service"),
            Some(command::SlashCommand::Services)
        );
        assert_eq!(
            command::parse_slash_command("/service start postgres"),
            Some(command::SlashCommand::Service("start postgres".to_string()))
        );
        assert_eq!(
            command::parse_slash_command("/services  start all"),
            Some(command::SlashCommand::Service("start all".to_string()))
        );
        assert_eq!(
            command::parse_slash_command("/service stop all"),
            Some(command::SlashCommand::Service("stop all".to_string()))
        );

        // Styled lines for `Services (Sprout)` TUI panel.
        let panel_text = "[READY] postgres (container :5432)\n[STARTING] orders-api (process :8080)\n[FAILED] worker (process)\n[OFF] redis (container :6379)";
        let styled = tui::render_services_lines(panel_text);
        assert_eq!(styled.len(), 4);

        // Doctor audit of `sprout.toml`: valid config + occupied port warning + cycle error.
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-sprout-doctor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let occupied_port = listener.local_addr().unwrap().port();
        fs::write(
            dir.join("sprout.toml"),
            format!(
                r#"
[services.api]
kind = "process"
cmd = "echo api"
ready_port = {occupied_port}
"#
            ),
        )
        .unwrap();

        let report_ok = run_doctor(&dir, None, None);
        assert!(report_ok.errors.is_empty(), "{:?}", report_ok.errors);
        assert!(
            report_ok
                .checks
                .iter()
                .any(|c| c.contains("sprout.toml valid") && c.contains("DAG acyclic")),
            "{:?}",
            report_ok.checks
        );
        assert!(
            report_ok.warnings.iter().any(|w| {
                w.contains(&occupied_port.to_string()) && w.contains("already in use")
            }),
            "expected occupied port warning: {:?}",
            report_ok.warnings
        );
        drop(listener);

        // Cyclic `sprout.toml` must surface as an error in `doctor`.
        fs::write(
            dir.join("sprout.toml"),
            r#"
[services.a]
cmd = "echo a"
depends_on = ["b"]

[services.b]
cmd = "echo b"
depends_on = ["a"]
"#,
        )
        .unwrap();
        let report_bad = run_doctor(&dir, None, None);
        assert!(
            report_bad
                .errors
                .iter()
                .any(|e| e.contains("sprout.toml") && e.contains("cycle")),
            "expected cycle error in doctor report: {:?}",
            report_bad.errors
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn services_command_before_first_spawn_replays_with_identical_concept_ids() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-sprout-replay-id-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("sprout.toml"),
            r#"
[services.bus]
kind = "process"
cmd = "echo READY_BUS"
ready_log = "READY_BUS"
"#,
        )
        .unwrap();

        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let sprout = tools.sprout().clone();
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);

        let spawner = CommandSpawnerSystem::new(true)
            .with_mode_handle(mode_handle.clone())
            .with_sprout(sprout);
        let (mut live_host, live_ws_vocab) =
            build_host(1, AgentConfig::default(), None, Some(Box::new(spawner))).unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "/services".to_string(),
        )));
        let handle = headless.handle();
        let ws_bridge = WorkspaceToolBridge::new(live_host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(live_ws_vocab)
            .wrapping(headless);
        let mut driver = RecordingBridge::new(live_host.vocab(), |req: &AgentView| {
            Some(Reply::done(req.agent, req.request, "all good"))
        })
        .wrapping(ws_bridge);

        // Tick 1: process `/services` BEFORE any agent exists.
        live_host.step(&mut driver);
        assert!(live_host.agents().is_empty());

        // Tick 2+: send a regular prompt so an agent spawns AFTER `/services`.
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "check status".to_string(),
        )));
        live_host.step(&mut driver);
        live_host.step(&mut driver);
        assert!(live_host.run_until_settled(&mut driver, 16));
        assert_eq!(live_host.agents().len(), 1);
        let live_agent_id = live_host.agents()[0];
        assert_eq!(live_host.agent_state(live_agent_id), Some(AgentState::Done));

        // Now replay OFFLINE (`sprout = None`) with the recorded `ONYXTR2` transcript.
        let tr_bytes = driver.transcript().to_bytes();
        assert!(tr_bytes.starts_with(b"ONYXTR2\n"));
        let decoded = Transcript::from_bytes(&tr_bytes).unwrap();

        let replay_mode = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let replay_spawner = CommandSpawnerSystem::new(true).with_mode_handle(replay_mode);
        let (mut replay_host, _) = build_host(
            1,
            AgentConfig::default(),
            None,
            Some(Box::new(replay_spawner)),
        )
        .unwrap();
        let mut replay_driver = ReplayBridge::new(decoded).wrapping(HeadlessDriver::new());
        for _ in 0..3 {
            replay_host.step(&mut replay_driver);
        }
        assert!(replay_host.run_until_settled(&mut replay_driver, 24));
        assert_eq!(replay_host.agents(), vec![live_agent_id]);
        assert_eq!(
            replay_host.agent_state(live_agent_id),
            Some(AgentState::Done)
        );
        assert_eq!(
            replay_host.result(live_agent_id).as_deref(),
            Some("all good")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn command_spawner_blocks_duplicate_root_while_waiting_children_and_caps_subagent_steps() {
        use onyx_soul_agents::{ConceptId, GraphView};

        // Verify `--effort` CLI parsing and `/agent` slash command parsing.
        let cli = parse_args_from(
            ["chat", "--model", "qwen38-27b", "--effort", "high"]
                .into_iter()
                .map(String::from),
        )
        .unwrap();
        assert_eq!(cli.effort, Some(ReasoningEffort::High));
        assert!(
            parse_args_from(["chat", "--effort", "ultra"].into_iter().map(String::from)).is_err()
        );
        assert_eq!(
            command::parse_slash_command("/agent"),
            Some(command::SlashCommand::Agent(None))
        );
        assert_eq!(
            command::parse_slash_command("/agents auditor"),
            Some(command::SlashCommand::Agent(Some("auditor".to_string())))
        );

        // Root agent spawns a child subagent and enters `WaitingChildren`.
        let cfg = AgentConfig {
            default_max_steps: 128,
            default_timeout_ticks: 512,
            ..AgentConfig::default()
        };
        let spawner = CommandSpawnerSystem::new(true).with_max_steps(128);
        let (mut host, _) = build_host(1, cfg, None, Some(Box::new(spawner))).unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "audit repo".to_string(),
        )));
        let handle = headless.handle();
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            if req.agent == ConceptId(1) && req.request == 1 {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "spawn_agent",
                    r#"{"name":"auditor","goal":"inspect open-onyx"}"#,
                ))
            } else {
                // Keep child alive (pending) while testing follow-up input protection.
                None
            }
        })
        .wrapping(headless);

        for _ in 0..5 {
            host.step(&mut driver);
        }
        assert_eq!(host.agents().len(), 2, "expected root + 1 subagent");
        let root_id = host.agents()[0];
        let child_id = host.agents()[1];
        assert_eq!(host.agent_state(root_id), Some(AgentState::WaitingChildren));

        // Subagent max_steps must be capped at DEFAULT_SUBAGENT_MAX_STEPS (32), not 128.
        let v = host.vocab();
        assert_eq!(
            host.graph().get(child_id, v.max_steps),
            Some(onyx_soul_agents::Value::Int(32))
        );

        // Sending a follow-up user prompt while root is WaitingChildren must NOT spawn a 2nd root.
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "are you still working?".to_string(),
        )));
        host.step(&mut driver);
        host.step(&mut driver);
        assert_eq!(
            host.agents().len(),
            2,
            "follow-up while WaitingChildren must not spawn duplicate root agent"
        );
    }

    #[test]
    fn slash_commands_and_cli_flags_for_rewind_and_fork() {
        // TEST-03.3: slash command parsing for `/rewind`, `/rewind 15`, `/fork rama-2`, `/compact`, `/agent`.
        assert_eq!(
            command::parse_slash_command("/rewind"),
            Some(command::SlashCommand::Rewind(None))
        );
        assert_eq!(
            command::parse_slash_command("/rewind 15"),
            Some(command::SlashCommand::Rewind(Some(15)))
        );
        assert_eq!(
            command::parse_slash_command("/rewind nope"),
            Some(command::SlashCommand::RewindInvalid("nope".to_string()))
        );
        assert_eq!(
            command::parse_slash_command("/fork"),
            Some(command::SlashCommand::Fork(None))
        );
        assert_eq!(
            command::parse_slash_command("/fork rama-2"),
            Some(command::SlashCommand::Fork(Some("rama-2".to_string())))
        );
        assert_eq!(
            command::parse_slash_command("/compact enfoque"),
            Some(command::SlashCommand::Compact(Some("enfoque".to_string())))
        );
        assert_eq!(
            command::parse_slash_command("/agent 2"),
            Some(command::SlashCommand::Agent(Some("2".to_string())))
        );

        let chat_cli = parse_args_from(
            [
                "chat",
                "--resume",
                ".snaps",
                "--tick",
                "12",
                "--fork-dir",
                ".snaps_alt",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert!(matches!(chat_cli.mode, Mode::Chat));
        assert_eq!(chat_cli.resume_dir, Some(PathBuf::from(".snaps")));
        assert_eq!(chat_cli.resume_tick, Some(12));
        assert_eq!(chat_cli.fork_dir, Some(PathBuf::from(".snaps_alt")));
        assert!(!chat_cli.truncate_future);

        let rewind_cli = parse_args_from(
            [
                "rewind",
                ".snaps",
                "12",
                "--interactive",
                "--truncate-future",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert!(matches!(rewind_cli.mode, Mode::Rewind { tick: 12, .. }));
        assert!(rewind_cli.interactive);
        assert!(rewind_cli.truncate_future);
    }

    #[test]
    fn chat_resume_at_tick_and_live_fork_rewind_restore_git_and_preserve_origin() {
        use onyx_soul_agents::Graph;

        // TEST-03.2 + interactive `/fork` & `/rewind <tick>` verification.
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-sdd03-b1-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let run_git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .expect("git must run");
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run_git(&["init"]);
        run_git(&["config", "user.name", "Test"]);
        run_git(&["config", "user.email", "test@example.com"]);
        run_git(&["config", "core.autocrlf", "false"]);
        fs::write(dir.join("note.txt"), "v1\n").unwrap();
        run_git(&["add", "note.txt"]);
        run_git(&["commit", "-m", "init"]);

        let snap_dir = dir.join("snaps_main");
        let fork_dir = dir.join("snaps_fork_a");
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_transcript: None,
            save_step_snapshots: true,
            snapshot_every: None,
            max_snapshots: None,
        };
        let cfg = AgentConfig {
            default_max_steps: 16,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };

        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let checkpoints = PendingCheckpoints::default();
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let shared_store = SharedPackStore::new(&snap_dir, None);
        let pending_action = PendingSessionAction::new();
        let pending_notes = PendingSystemNotes::new();

        let spawner = CommandSpawnerSystem::new(true)
            .with_max_steps(16)
            .with_mode_handle(mode_handle.clone())
            .with_snapshot_store(shared_store.clone())
            .with_pending_action(pending_action.clone())
            .with_pending_notes(pending_notes.clone());
        let (mut host, ws_vocab) = build_host_with_shared_store(
            1,
            cfg.clone(),
            &opts,
            Some(Box::new(spawner)),
            Some(checkpoints.clone()),
            Some(shared_store.clone()),
            None,
        )
        .unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "edit note.txt".to_string(),
        )));
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools.clone())
            .with_mode_handle(mode_handle.clone())
            .with_workspace_vocab(ws_vocab)
            .with_checkpoints(checkpoints)
            .require_read_before_edit(true)
            .wrapping(headless);
        let mut step = 0usize;
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            step += 1;
            match step {
                1 => Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "fs_read",
                    r#"{"path":"note.txt"}"#,
                )),
                2 => Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "fs_edit",
                    r#"{"path":"note.txt","old_text":"v1","new_text":"v2"}"#,
                )),
                _ => Some(Reply::done(req.agent, req.request, "updated to v2")),
            }
        })
        .wrapping(ws_bridge);

        host.step(&mut driver);
        host.step(&mut driver);
        assert!(host.run_until_settled(&mut driver, 32));
        assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "v2\n");
        let _ = shared_store.save_milestone(
            host.ticks().saturating_sub(1),
            "settled",
            &host.graph().export(),
        );

        let orig_pack_bytes = fs::read(snap_dir.join(pack::PACK_FILE_NAME)).unwrap();
        let orig_store = PackSnapshotStore::new(&snap_dir);
        let pre_edit_tick = orig_store
            .entries()
            .into_iter()
            .find(|m| m.tag == "tool:fs_read")
            .map(|m| m.tick)
            .expect("expected tool:fs_read milestone before fs_edit");

        // 1. Verify `prepare_chat_resume` (TEST-03.2): reconciles git to v1, forks pack, preserves origin.
        let plan = prepare_chat_resume(
            &snap_dir,
            Some(pre_edit_tick),
            Some(&fork_dir),
            false,
            &dir,
            &cfg,
            None,
        )
        .unwrap();
        assert_eq!(plan.target_tick, pre_edit_tick);
        assert_eq!(plan.active_snapshot_dir, fork_dir);
        assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "v1\n");
        assert_eq!(
            fs::read(snap_dir.join(pack::PACK_FILE_NAME)).unwrap(),
            orig_pack_bytes
        );

        // Resume a fresh host from `fork_dir` at `target_tick + 1` and continue with a new LLM reply.
        let fork_opts = SessionOptions {
            snapshot_dir: Some(fork_dir.clone()),
            save_step_snapshots: true,
            ..SessionOptions::default()
        };
        let (mut resumed_host, _) = build_host_with_options(
            1,
            cfg.clone(),
            &fork_opts,
            Some(Box::new(CommandSpawnerSystem::new(true).with_max_steps(16))),
            Some(PendingCheckpoints::default()),
        )
        .unwrap();
        resumed_host.request_restore(&plan.target_tick.to_string());
        resumed_host.step(&mut HeadlessDriver::new());
        resumed_host.set_tick(plan.target_tick.saturating_add(1));
        assert_eq!(resumed_host.ticks(), pre_edit_tick + 1);

        let mut saw_request = false;
        let mut resumed_driver = RecordingBridge::new(resumed_host.vocab(), |req: &AgentView| {
            saw_request = true;
            Some(Reply::done(req.agent, req.request, "alternate branch done"))
        })
        .wrapping(HeadlessDriver::new());
        assert!(resumed_host.run_until_settled(&mut resumed_driver, 16));
        assert!(saw_request, "resumed host must dispatch new LLM turn");
        let root_agent = resumed_host.agents()[0];
        assert_eq!(
            resumed_host.result(root_agent).as_deref(),
            Some("alternate branch done")
        );

        // 2. Verify live `/fork` and `/rewind <tick>` via `apply_session_action` without TTY.
        // Restore note.txt to v2 so we prove live `/rewind` restores git back to v1.
        fs::write(dir.join("note.txt"), "v2\n").unwrap();
        let action_ctx = SessionActionContext {
            workspace_root: dir.clone(),
            config: cfg,
            ws_vocab,
            mode_handle,
            tools,
            snapshot_store: Some(shared_store.clone()),
            pending_action,
            pending_notes,
            subagents: None,
            time_debug: None,
            session_tick: None,
        };
        let fork_sealed = session::apply_session_action(
            &mut host,
            command::SessionAction::Fork {
                label: Some("exp-live".to_string()),
            },
            &action_ctx,
            0,
        );
        assert!(
            fork_sealed.is_none(),
            "/fork no produce comando sellado: {fork_sealed:?}"
        );
        // La nota viaja por `pending_notes` → memoria `system` del root
        // (el step de `emit_session_note` drena la cola).
        let root_mem = host.view(host.agents()[0]).memory;
        assert!(
            root_mem
                .iter()
                .any(|(k, t)| k == "system" && t.contains("[/fork] Created branch")),
            "{root_mem:?}"
        );
        let branched_dir = shared_store.current_dir();
        assert_ne!(branched_dir, snap_dir);
        assert!(branched_dir.join(pack::PACK_FILE_NAME).exists());

        let rewind_sealed = session::apply_session_action(
            &mut host,
            command::SessionAction::Rewind {
                requested_tick: pre_edit_tick,
            },
            &action_ctx,
            0,
        );
        assert!(
            rewind_sealed.is_none(),
            "/rewind no produce comando sellado: {rewind_sealed:?}"
        );
        let root_mem = host.view(host.agents()[0]).memory;
        assert!(
            root_mem.iter().any(|(k, t)| {
                k == "system" && t.contains(&format!("Restored milestone tick {pre_edit_tick}"))
            }),
            "{root_mem:?}"
        );
        assert_eq!(host.ticks(), pre_edit_tick + 1);
        assert_eq!(fs::read_to_string(dir.join("note.txt")).unwrap(), "v1\n");
        let root_mem = host.view(host.agents()[0]).memory;
        assert!(
            root_mem
                .iter()
                .any(|(k, t)| k == "system" && t.contains("[/rewind] Restored milestone tick")),
            "{root_mem:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_api_base_enforces_loopback_https_and_custom_auth_host_opt_in() {
        // Loopback hosts permit plain HTTP without any extra flag (Ollama, vLLM, LM Studio).
        assert_eq!(
            validate_api_base(
                LlmProvider::OpenAi,
                "http://localhost:11434/v1/",
                false,
                false
            )
            .unwrap(),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            validate_api_base(LlmProvider::OpenAi, "http://127.0.0.1:8000/v1", true, false)
                .unwrap(),
            "http://127.0.0.1:8000/v1"
        );
        assert_eq!(
            validate_api_base(LlmProvider::OpenAi, "http://[::1]:11434/v1", true, false).unwrap(),
            "http://[::1]:11434/v1"
        );

        // Remote non-loopback HTTP MUST be rejected.
        let http_err = validate_api_base(
            LlmProvider::OpenAi,
            "http://evil.example.com/v1",
            false,
            true,
        )
        .expect_err("remote http:// must be rejected");
        assert!(http_err.contains("https://"), "{http_err}");

        // Embedded userinfo credentials and non-http(s) schemes MUST be rejected.
        assert!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://u:p@api.openai.com/v1",
                true,
                true
            )
            .is_err()
        );
        assert!(validate_api_base(LlmProvider::OpenAi, "file:///etc/passwd", false, true).is_err());

        // Official provider hosts work with API key without extra opt-in.
        assert!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://api.openai.com/v1",
                true,
                false
            )
            .is_ok()
        );
        assert!(
            validate_api_base(
                LlmProvider::Gemini,
                "https://generativelanguage.googleapis.com/v1beta",
                true,
                false
            )
            .is_ok()
        );

        // Known OpenAI-compatible providers (OpenRouter/OpenCode) are allowed
        // with a key without the extra arbitrary-host opt-in.
        assert_eq!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://openrouter.ai/api/v1",
                true,
                false
            )
            .unwrap(),
            "https://openrouter.ai/api/v1"
        );
        assert_eq!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://opencode.ai/inference/go",
                true,
                false
            )
            .unwrap(),
            "https://opencode.ai/inference/go/openai/v1"
        );

        // Non-official remote HTTPS host with an API key MUST require `--allow-custom-auth-host`.
        let exfil_err = validate_api_base(
            LlmProvider::OpenAi,
            "https://openrouter-proxy.example/v1",
            true,
            false,
        )
        .expect_err("custom remote host with key must require explicit opt-in");
        assert!(
            exfil_err.contains("--allow-custom-auth-host"),
            "{exfil_err}"
        );

        // Explicit opt-in authorizes the custom remote HTTPS host.
        assert_eq!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://openrouter-proxy.example/v1",
                true,
                true
            )
            .unwrap(),
            "https://openrouter-proxy.example/v1"
        );
        // Without an API key, remote HTTPS is allowed without the credential opt-in.
        assert!(
            validate_api_base(
                LlmProvider::OpenAi,
                "https://public.example.com/v1",
                false,
                false
            )
            .is_ok()
        );
    }

    #[test]
    fn parse_args_supports_trust_subcommand_and_security_flags() {
        let parsed = parse_args_from(
            [
                "chat",
                "--trust-workspace",
                "--allow-custom-auth-host",
                "--api-base",
                "https://openrouter.ai/api/v1",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert!(parsed.trust_workspace);
        assert!(parsed.allow_custom_auth_host);

        let trust_check =
            parse_args_from(["trust", "check"].into_iter().map(String::from)).unwrap();
        assert!(matches!(
            trust_check.mode,
            Mode::Trust {
                list: false,
                revoke: false,
                check: true
            }
        ));

        let trust_revoke =
            parse_args_from(["trust", "--revoke"].into_iter().map(String::from)).unwrap();
        assert!(matches!(
            trust_revoke.mode,
            Mode::Trust {
                list: false,
                revoke: true,
                check: false
            }
        ));

        let trust_list = parse_args_from(["trust", "list"].into_iter().map(String::from)).unwrap();
        assert!(matches!(
            trust_list.mode,
            Mode::Trust {
                list: true,
                revoke: false,
                check: false
            }
        ));
    }

    #[test]
    fn doctor_reports_untrusted_workspace_and_honest_windows_sandbox_warning() {
        let dir = env::temp_dir().join(format!("openonyx_doctor_trust_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".onyx")).unwrap();
        fs::write(
            dir.join(".onyx/config.toml"),
            "[permissions]\nallow = [\"shell_exec(*)\"]\n",
        )
        .unwrap();

        let report = run_doctor(&dir, None, None);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("workspace trust: untrusted")),
            "expected untrusted warning in doctor: {:?}",
            report.warnings
        );
        if cfg!(windows) {
            assert!(
                report.warnings.iter().any(|w| w.contains("env+job")),
                "expected honest Windows env+job warning in doctor: {:?}",
                report.warnings
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_args_supports_serve_subcommand_and_flags() {
        let serve_parsed = parse_args_from(
            [
                "serve",
                "--bind",
                "127.0.0.1:9090",
                "--api-key",
                "my-serve-secret-key-2026",
                "--cors-origin",
                "http://localhost:5173",
                "--behind-tls",
                "--allowed-hosts",
                "vps.example.com, ui.example.com",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        match serve_parsed.mode {
            Mode::Serve {
                bind,
                api_key,
                cors_origin,
                behind_tls,
                allowed_hosts,
            } => {
                assert_eq!(bind, "127.0.0.1:9090");
                assert_eq!(api_key.as_deref(), Some("my-serve-secret-key-2026"));
                assert_eq!(cors_origin.as_deref(), Some("http://localhost:5173"));
                // FIX-16/36/17: flags explícitos de modo expuesto.
                assert!(behind_tls);
                assert_eq!(allowed_hosts, vec!["vps.example.com", "ui.example.com"]);
            }
            _ => panic!("expected Mode::Serve"),
        }
    }

    #[test]
    fn run_session_quit_advances_spawn_agent_without_waiting_children_deadlock() {
        use std::sync::atomic::Ordering;

        use onyx_soul_agents::SubagentSystem;
        use session::UiIdlePump;

        let cfg = AgentConfig {
            default_max_steps: 16,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let mut host = AgentHost::builder(1)
            .config(cfg.clone())
            .system(Box::new(SubagentSystem::new(cfg)))
            .system(Box::new(CommandSpawnerSystem::new(true)))
            .build()
            .unwrap();

        let quit = Arc::new(AtomicBool::new(false));
        let quit_for_ui = Arc::clone(&quit);
        let idle_pumps = Arc::new(AtomicUsize::new(0));
        let pumps_for_ui = Arc::clone(&idle_pumps);
        let vocab = host.vocab();

        struct MockUi {
            quit: Arc<AtomicBool>,
            pumps: Arc<AtomicUsize>,
            initial_cmd_pending: AtomicBool,
            vocab: onyx_soul_agents::Vocab,
        }
        impl UiIdlePump for MockUi {
            fn render(&self, _graph: &dyn onyx_soul_agents::GraphView) {}
            fn has_queued_events(&self) -> bool {
                self.initial_cmd_pending.swap(false, Ordering::AcqRel)
            }
            fn pump_idle(&self, graph: &dyn onyx_soul_agents::GraphView) {
                let n = self.pumps.fetch_add(1, Ordering::AcqRel);
                let all_done = !graph.query(&[self.vocab.state]).is_empty()
                    && graph.query(&[self.vocab.state]).into_iter().all(|id| {
                        matches!(
                            graph.get(id, self.vocab.state),
                            Some(onyx_soul_agents::Value::Text(ref s))
                                if AgentState::parse(s).is_some_and(AgentState::is_terminal)
                        )
                    });
                if all_done || n >= 8 {
                    self.quit.store(true, Ordering::Release);
                }
            }
        }

        let mut parent_calls = 0usize;
        let mut driver = RecordingBridge::new(vocab, move |view: &AgentView| {
            if view.name.starts_with("openonyx") {
                parent_calls += 1;
                if parent_calls == 1 {
                    Some(Reply::call_structured(
                        view.agent,
                        view.request,
                        "spawn_agent",
                        r#"{"name":"worker","goal":"inspect sub task"}"#,
                    ))
                } else {
                    Some(Reply::done(
                        view.agent,
                        view.request,
                        "parent merged worker result",
                    ))
                }
            } else {
                Some(Reply::done(view.agent, view.request, "worker finished ok"))
            }
        });

        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "delegate to worker".into(),
        )));

        run_session(
            &mut host,
            &mut driver,
            &SessionOptions::default(),
            StopPolicy::Quit {
                quit: Arc::clone(&quit),
                ui: Box::new(MockUi {
                    quit: quit_for_ui,
                    pumps: pumps_for_ui,
                    initial_cmd_pending: AtomicBool::new(true),
                    vocab,
                }),
                llm_in_flight: Arc::new(AtomicUsize::new(0)),
                llm_ready: Arc::new(AtomicBool::new(false)),
                bridge_ready: Arc::new(AtomicBool::new(false)),
                action_ctx: None,
            },
        )
        .unwrap();

        let agents = host.agents();
        assert_eq!(agents.len(), 2, "expected root + spawned child agent");
        let root = agents[0];
        let child = agents[1];
        assert_eq!(host.agent_state(child), Some(AgentState::Done));
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(
            host.result(root).as_deref(),
            Some("parent merged worker result")
        );
        assert!(
            idle_pumps.load(Ordering::Acquire) < 8,
            "session must not deadlock in WaitingChildren"
        );
    }

    #[test]
    fn cancel_command_stops_active_subagent_returning_control_and_interrupts_root() {
        use onyx_soul_agents::SubagentSystem;

        let cfg = AgentConfig {
            default_max_steps: 16,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let mut host = AgentHost::builder(1)
            .config(cfg.clone())
            .system(Box::new(SubagentSystem::new(cfg)))
            .system(Box::new(CommandSpawnerSystem::new(true)))
            .build()
            .unwrap();

        // Child never replies (simulating a hung/slow subagent).
        let mut parent_turns = 0usize;
        let mut driver = RecordingBridge::new(host.vocab(), move |view: &AgentView| {
            if view.name.starts_with("openonyx") {
                parent_turns += 1;
                match parent_turns {
                    1 => Some(Reply::call_structured(
                        view.agent,
                        view.request,
                        "spawn_agent",
                        r#"{"name":"stuck-child","goal":"slow task"}"#,
                    )),
                    2 => {
                        // Parent received cancellation error and stays thinking until cancelled too.
                        None
                    }
                    _ => Some(Reply::done(
                        view.agent,
                        view.request,
                        "recovered after cancel",
                    )),
                }
            } else {
                None
            }
        });

        host.push(OnyxEvent::Ingress(IngressEvent::Command("start".into())));
        // Step until child is spawned and parent is WaitingChildren.
        for _ in 0..8 {
            host.step(&mut driver);
            if host.agents().len() == 2 {
                break;
            }
        }
        assert_eq!(host.agents().len(), 2);
        let root = host.agents()[0];
        let child = host.agents()[1];
        assert_eq!(host.agent_state(root), Some(AgentState::WaitingChildren));
        assert_eq!(host.agent_state(child), Some(AgentState::Thinking));

        // 1. `/cancel` cancels the stuck subagent and wakes the parent!
        host.push(OnyxEvent::Ingress(IngressEvent::Command("/cancel".into())));
        host.step(&mut driver);
        assert_eq!(host.agent_state(child), Some(AgentState::Failed));
        // Advance 2 ticks: SubagentSystem emits tool_result -> AgentRuntime wakes parent to Thinking.
        host.step(&mut driver);
        host.step(&mut driver);
        assert_eq!(host.agent_state(root), Some(AgentState::Thinking));

        // 2. Second `/cancel` interrupts the active root turn cleanly back to Done.
        host.push(OnyxEvent::Ingress(IngressEvent::Command("/cancel".into())));
        host.step(&mut driver);
        assert_eq!(host.agent_state(root), Some(AgentState::Done));

        // 3. Follow-up user prompt continues the same root cleanly!
        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "fresh follow-up".into(),
        )));
        assert!(host.run_until_settled(&mut driver, 12));
        assert_eq!(host.result(root).as_deref(), Some("recovered after cancel"));
    }

    /// Mock MCP in-memoria (sin red) con contador de calls para tests E2E
    /// (`SDD-04` REQ-04.4/04.5, 4C-audit).
    struct ApprovalMockMcpClient {
        calls: Arc<AtomicUsize>,
    }

    impl onyx_workspace::McpClient for ApprovalMockMcpClient {
        fn handshake(&self) -> Result<Vec<ToolSchema>, onyx_workspace::McpError> {
            Ok(vec![ToolSchema {
                name: std::borrow::Cow::Owned("mcp__mock__echo".to_string()),
                description: std::borrow::Cow::Owned("echo de texto".to_string()),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": { "text": { "type": "string" } }
                }),
                requires_approval: true,
            }])
        }

        fn call_tool(
            &self,
            tool: &str,
            args: &serde_json::Value,
        ) -> Result<String, onyx_workspace::McpError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let text = args.get("text").and_then(|t| t.as_str()).unwrap_or("");
            Ok(format!("mcp-echo:{tool}:{text}"))
        }
    }

    /// `SDD-04` REQ-04.4 (4C-audit): en modo `Build` **sin auto-approve**, una
    /// llamada a `mcp__mock__echo` entra en `WaitingApproval` (el mock NO se
    /// llama hasta la aprobación: `calls == 0`) y al aprobarse se despacha
    /// exactamente una vez (`calls == 1`).
    #[test]
    fn mcp_tool_waits_for_approval_in_build_mode_without_auto_approve() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-mcp-approval-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let client = Arc::new(ApprovalMockMcpClient {
            calls: Arc::clone(&calls),
        });
        let schemas = client.handshake().expect("mock handshake");
        let registry = Arc::new(McpRegistry::with_client(
            2048,
            "mock",
            client.clone(),
            schemas,
        ));
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy).with_mcp_registry(registry);
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);

        let spawner = CommandSpawnerSystem::new(false) // sin auto-approve
            .with_mode_handle(mode_handle.clone())
            .with_mcp_tool_names(vec!["mcp__mock__echo".to_string()]);
        let (mut host, ws_vocab) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(spawner)),
        )
        .unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "use the mock echo".to_string(),
        )));
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(ws_vocab)
            .wrapping(headless);
        let mut turn = 0usize;
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            turn += 1;
            if turn == 1 {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "mcp__mock__echo",
                    r#"{"text":"hola mcp"}"#,
                ))
            } else {
                Some(Reply::done(req.agent, req.request, "mcp echo approved"))
            }
        })
        .wrapping(ws_bridge);

        // tick 0: comando → `spawn_event`; tick 1: agente `Thinking` y el
        // responder encola el `Call` (su `present`); tick 2: el runtime aplica
        // el `Call` → `WaitingApproval` (sin auto-approve, `mcp__*` exige
        // aprobación en el spec).
        host.step(&mut driver);
        host.step(&mut driver);
        host.step(&mut driver);
        let root = host.agents()[0];
        // Sin auto-approve, la tool `mcp__*` queda en `WaitingApproval`…
        assert_eq!(
            host.agent_state(root),
            Some(AgentState::WaitingApproval),
            "la llamada MCP debe esperar aprobación"
        );
        // …y el cliente NO se llama antes de aprobar (0 I/O).
        assert_eq!(calls.load(std::sync::atomic::Ordering::Acquire), 0);

        // Un humano aprueba: el bridge despacha la llamada exactamente una vez.
        let pending = &host.pending_approvals()[0];
        assert_eq!(
            pending.pending_approval.as_ref().unwrap().tool,
            "mcp__mock__echo"
        );
        host.push(Reply::approve(pending.agent, pending.request).to_event());
        assert!(host.run_until_settled(&mut driver, 32));
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::Acquire),
            1,
            "la aprobación debe despazar exactamente una llamada al mock"
        );
        assert_eq!(host.result(root).as_deref(), Some("mcp echo approved"));

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-04` REQ-04.4 (4C-audit): en modo `Plan`, una llamada a `mcp__*`
    /// queda bloqueada **incluso** con `auto_approve = true` y regla `allow`
    /// explícita `mcp__*`: el gate de modo del bridge la niega y el cliente
    /// nunca se llama (`calls == 0`).
    #[test]
    fn mcp_tool_blocked_in_plan_mode_even_with_auto_approve_and_allow_rule() {
        use onyx_workspace::PermissionRules;

        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-mcp-plan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let client = Arc::new(ApprovalMockMcpClient {
            calls: Arc::clone(&calls),
        });
        let schemas = client.handshake().expect("mock handshake");
        let registry = Arc::new(McpRegistry::with_client(
            2048,
            "mock",
            client.clone(),
            schemas,
        ));
        let policy = WorkspacePolicy::new(&dir)
            .unwrap()
            .with_permissions(PermissionRules {
                allow: vec!["mcp__*".to_string()],
                ..PermissionRules::default()
            });
        let tools = WorkspaceTools::new(policy).with_mcp_registry(registry);
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Plan);

        let spawner = CommandSpawnerSystem::new(true) // auto-approve
            .with_mode_handle(mode_handle.clone())
            .with_mcp_tool_names(vec!["mcp__mock__echo".to_string()]);
        let (mut host, ws_vocab) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(spawner)),
        )
        .unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "use the mock echo".to_string(),
        )));
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(ws_vocab)
            .wrapping(headless);
        let mut turn = 0usize;
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            turn += 1;
            if turn == 1 {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "mcp__mock__echo",
                    r#"{"text":"hola mcp"}"#,
                ))
            } else {
                Some(Reply::done(req.agent, req.request, "blocked in plan"))
            }
        })
        .wrapping(ws_bridge);

        host.step(&mut driver);
        host.step(&mut driver);
        let root = host.agents()[0];
        assert!(host.run_until_settled(&mut driver, 32));
        // El gate de modo bloquea el despacho: el mock nunca se llama.
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::Acquire),
            0,
            "el modo Plan debe bloquear la llamada MCP aunque haya allow + auto-approve"
        );
        // El agente recibió un tool_error con el motivo de modo.
        let view = host.view(root);
        assert!(
            view.memory
                .iter()
                .any(|(kind, text)| kind == "tool_error" && text.contains("Plan")),
            "el tool_error debe mencionar el modo Plan: {:?}",
            view.memory
        );
        assert_eq!(host.result(root).as_deref(), Some("blocked in plan"));

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-04` REQ-04.5 (4C-audit): una llamada en vivo a una tool
    /// `mcp__<server>__<tool>` **sin auto-approve** (con `McpClient`
    /// in-memoria inyectado vía `McpRegistry::with_client`, sin red) queda
    /// grabada en el transcript ONYXTR2 junto con su `Reply::approve` y su
    /// observación; el replay (con los tools `mcp__*` **extraídos del
    /// transcript** vía `extract_mcp_tools_from_transcript`, sin hardcodear ni
    /// registro vivo) reproduce la sesión con **0 I/O**: el contador de calls
    /// del mock no cambia y el resultado final es idéntico.
    #[test]
    fn mcp_tool_call_and_its_observation_replay_without_io() {
        use onyx_workspace::{McpClient, McpError, McpRegistry, PermissionRules, ToolSchema};
        use std::borrow::Cow;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct MockMcpClient {
            calls: Arc<AtomicUsize>,
        }

        impl McpClient for MockMcpClient {
            fn handshake(&self) -> Result<Vec<ToolSchema>, McpError> {
                Ok(vec![ToolSchema {
                    name: Cow::Owned("mcp__mock__echo".to_string()),
                    description: Cow::Owned("echo de texto".to_string()),
                    parameters: serde_json::json!({
                        "type": "object",
                        "properties": { "text": { "type": "string" } }
                    }),
                    requires_approval: true,
                }])
            }

            fn call_tool(&self, tool: &str, args: &serde_json::Value) -> Result<String, McpError> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let text = args.get("text").and_then(|t| t.as_str()).unwrap_or("");
                Ok(format!("mcp-echo:{tool}:{text}"))
            }
        }

        let mut dir = std::env::temp_dir();
        dir.push(format!("openonyx-mcp-replay-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let client = Arc::new(MockMcpClient {
            calls: Arc::new(AtomicUsize::new(0)),
        });
        let schemas = client.handshake().expect("mock handshake");
        let registry = Arc::new(McpRegistry::with_client(
            2048,
            "mock",
            client.clone(),
            schemas,
        ));
        // `SDD-04 REQ-04.4` (4C-audit): sin auto-approve la llamada MCP pasa por
        // `WaitingApproval`; la regla `allow mcp__*` hace que el bridge
        // auto-apruebe y la `Reply::approve` quede **grabada** en el transcript
        // (el replay la reproduce).
        let policy = WorkspacePolicy::new(&dir)
            .unwrap()
            .with_permissions(PermissionRules {
                allow: vec!["mcp__*".to_string()],
                ..PermissionRules::default()
            });
        let tools = WorkspaceTools::new(policy).with_mcp_registry(registry);
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);

        let spawner = CommandSpawnerSystem::new(false) // sin auto-approve
            .with_mode_handle(mode_handle.clone())
            .with_mcp_tool_names(vec!["mcp__mock__echo".to_string()]);
        let (mut live_host, live_ws_vocab) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(spawner)),
        )
        .unwrap();

        let mut headless = HeadlessDriver::new();
        headless.push_event(OnyxEvent::Ingress(IngressEvent::Command(
            "use the mock echo".to_string(),
        )));
        let ws_bridge = WorkspaceToolBridge::new(live_host.vocab(), tools)
            .with_mode_handle(mode_handle)
            .with_workspace_vocab(live_ws_vocab)
            .wrapping(headless);
        let mut turn = 0usize;
        let mut driver = RecordingBridge::new(live_host.vocab(), |req: &AgentView| {
            turn += 1;
            if turn == 1 {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "mcp__mock__echo",
                    r#"{"text":"hola mcp"}"#,
                ))
            } else {
                Some(Reply::done(req.agent, req.request, "mcp echo done"))
            }
        })
        .wrapping(ws_bridge);

        live_host.step(&mut driver);
        live_host.step(&mut driver);
        assert!(live_host.run_until_settled(&mut driver, 32));
        let root = live_host.agents()[0];
        assert_eq!(live_host.result(root).as_deref(), Some("mcp echo done"));
        // El despacho en vivo llamó al mock exactamente una vez (I/O real).
        assert_eq!(client.calls.load(Ordering::Acquire), 1);
        // La observación y la aprobación quedaron grabadas en el transcript.
        let tr_bytes = driver.transcript().to_bytes();
        let tr_text = String::from_utf8_lossy(&tr_bytes);
        assert!(
            tr_text.contains("mcp-echo:echo:hola mcp"),
            "el transcript debe contener la observación MCP"
        );
        assert!(
            tr_text.contains("approve"),
            "el transcript debe contener la `Reply::approve` (4C-audit: !auto_approve)"
        );

        // Replay: los tools `mcp__*` del spec salen del transcript (sin
        // hardcodear ni registro vivo) y el spec replica el live (sin
        // auto-approve) para que el replay sea idéntico, con 0 I/O.
        let decoded = Transcript::from_bytes(&tr_bytes).expect("decodificar ONYXTR2");
        let replay_mcp_tools = extract_mcp_tools_from_transcript(&decoded);
        assert_eq!(
            replay_mcp_tools,
            vec!["mcp__mock__echo".to_string()],
            "el transcript debe extraer la tool MCP invocada"
        );
        let (mut replay_host, _) = build_host(
            1,
            AgentConfig {
                default_max_steps: 16,
                default_timeout_ticks: 64,
                ..AgentConfig::default()
            },
            None,
            Some(Box::new(
                CommandSpawnerSystem::new(false).with_mcp_tool_names(replay_mcp_tools),
            )),
        )
        .unwrap();
        let mut replay_driver = ReplayBridge::new(decoded).wrapping(HeadlessDriver::new());
        // `run_session` + `ReplayExhausted`: `run_until_settled` devolvería
        // "asentado" en el primer tick (sin agentes) antes de que el comando
        // reinyectado se convierta en `spawn_event` y en agente.
        run_session(
            &mut replay_host,
            &mut replay_driver,
            &SessionOptions::default(),
            StopPolicy::ReplayExhausted { max_ticks: 64 },
        )
        .unwrap();
        let rroot = replay_host.agents()[0];
        assert_eq!(replay_host.result(rroot).as_deref(), Some("mcp echo done"));
        // 0 I/O durante el replay: el contador del mock no cambia.
        assert_eq!(
            client.calls.load(Ordering::Acquire),
            1,
            "el replay no debe volver a llamar al cliente MCP"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    // =======================================================================
    // `SDD-07` Fase 2: primitivas 0-tokens, cirugía `/graph` y sellados
    // =======================================================================

    /// Contexto de sesión mínimo para `apply_session_action` (BUILD, sin
    /// subagentes; `time_debug` y store de snapshots opcionales).
    fn det_session_ctx(
        workspace_root: &Path,
        config: &AgentConfig,
        ws_vocab: &onyx_workspace::WorkspaceVocab,
        tools: &WorkspaceTools,
        time_debug: Option<TimeDebugState>,
        snapshot_store: Option<SharedPackStore>,
    ) -> SessionActionContext {
        SessionActionContext {
            workspace_root: workspace_root.to_path_buf(),
            config: config.clone(),
            ws_vocab: *ws_vocab,
            mode_handle: WorkspaceModeHandle::new(WorkspaceMode::Build),
            tools: tools.clone(),
            snapshot_store,
            subagents: None,
            pending_action: PendingSessionAction::new(),
            pending_notes: PendingSystemNotes::new(),
            time_debug,
            session_tick: None,
        }
    }

    /// `SDD-07` Fase 2 (TEST-07.3): `! echo hola` y `/read` bajo TimeFreeze se
    /// ejecutan en el borde de sesión y quedan **sellados** en `ONYXTR2`
    /// (`/__onyx_det_shell` / `/__onyx_det_read`, truncados al cap de 8 KiB y
    /// `scrub_secrets`); el replay de la sesión es **bit-idéntico**
    /// (mismo `graph().export()`) con **0 I/O**: el resultado sellado se
    /// reinyecta como memoria y no se re-ejecuta ni se re-lee.
    #[test]
    fn det_sealed_shell_and_read_replay_bit_a_bit_zero_io() {
        use onyx_soul_agents::Graph;

        let dir =
            std::env::temp_dir().join(format!("openonyx-det-sealed-replay-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg = AgentConfig {
            default_max_steps: 8,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);

        let (mut host, ws_vocab) = build_host(
            1,
            cfg.clone(),
            None,
            Some(Box::new(CommandSpawnerSystem::new(false).with_max_steps(8))),
        )
        .unwrap();

        // Fichero >8 KiB para ejercitar el cap sellado, con un secreto
        // sintético `sk-` en la primera línea (para `scrub_secrets`).
        let secret_tail = "syntheticsecretkey0123456789";
        let filler = "x".repeat(96);
        let mut file_content = format!("api_key = sk-{secret_tail}\n");
        for i in 0..120 {
            file_content.push_str(&format!("{i:03} {filler} line\n"));
        }
        fs::write(dir.join("secret.txt"), &file_content).unwrap();

        let headless = HeadlessDriver::new();
        let handle = headless.handle();
        let mut driver = RecordingBridge::new(host.vocab(), |req: &AgentView| {
            (req.request == 1).then(|| Reply::done(req.agent, req.request, "ok"))
        })
        .wrapping(headless);

        // El bucle de sesión captura cada frontera en el ring RAM (como
        // `run_session`); sin ello el tick no sería scrubeable.
        let td = TimeDebugState::new(None);
        // Turno 1: root `Done` "ok" al finalizar el tick 2.
        host.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        for _ in 0..3 {
            host.step(&mut driver);
            td.record_tick(host.ticks() - 1, &host.graph().export());
        }
        assert_eq!(host.ticks(), 3);
        let root = host.agents()[0];
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(host.result(root).as_deref(), Some("ok"));

        // TimeFreeze en el presente (último tick completado = 2).
        td.set_present(host.ticks() - 1);
        td.freeze();
        let ctx = det_session_ctx(&dir, &cfg, &ws_vocab, &tools, Some(td.clone()), None);

        // `! echo hola` → sandbox + sellado + reinyección por la cadena de
        // drivers (queda grabado en el transcript del driver de grabación).
        let sealed = session::apply_session_action(
            &mut host,
            command::SessionAction::DetShell {
                command: "echo hola".into(),
            },
            &ctx,
            0,
        )
        .expect("DetShell asentado debe devolver el comando sellado");
        assert!(
            sealed.starts_with(time_debug::DET_SHELL_CMD_PREFIX),
            "sellado con prefijo reservado: {sealed}"
        );
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed)));
        host.step(&mut driver);
        td.record_tick(host.ticks() - 1, &host.graph().export());

        let view = host.view(root);
        let shell_mem = view
            .memory
            .iter()
            .find(|(k, _)| k == "shell")
            .unwrap_or_else(|| panic!("memoria `shell` del resultado sellado: {:?}", view.memory));
        assert!(shell_mem.1.contains("exit_code: 0"), "{shell_mem:?}");
        assert!(shell_mem.1.contains("hola"), "{shell_mem:?}");
        // El volcado `say` del resultado `Done` precede a la memoria sellada.
        assert!(
            view.memory.iter().any(|(k, t)| k == "say" && t == "ok"),
            "volcado `say` del resultado previo: {:?}",
            view.memory
        );

        // Fix de auditoría Fase 2 (A1): congelado EN el presente,
        // `record_tick` ya avanzó el cursor al presente (sin bifurcación ni
        // descongelación): la siguiente mutación no necesita scrub manual.
        assert!(
            td.is_frozen() && td.cursor() == td.present(),
            "congelado en el presente: el cursor sigue al presente (frozen intacto)"
        );

        // `/read secret.txt` → lectura verificada, scrub + cap 8 KiB + sellado.
        let sealed_read = session::apply_session_action(
            &mut host,
            command::SessionAction::DetRead {
                path: "secret.txt".into(),
                start_line: None,
                end_line: None,
            },
            &ctx,
            0,
        )
        .expect("DetRead asentado debe devolver el comando sellado");
        assert!(
            sealed_read.starts_with(time_debug::DET_READ_CMD_PREFIX),
            "sellado con prefijo reservado: {sealed_read}"
        );
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed_read)));
        host.step(&mut driver);
        td.record_tick(host.ticks() - 1, &host.graph().export());

        let view = host.view(root);
        let obs_mem = view
            .memory
            .iter()
            .find(|(k, _)| k == "observe")
            .unwrap_or_else(|| {
                panic!("memoria `observe` de la lectura sellada: {:?}", view.memory)
            });
        assert!(
            obs_mem.1.contains("[REDACTED]"),
            "el secreto debe quedar scrubbed: {obs_mem:?}"
        );
        assert!(
            !obs_mem.1.contains(secret_tail),
            "el secreto crudo no puede aparecer: {obs_mem:?}"
        );
        let content = obs_mem
            .1
            .strip_prefix("[det-read] `secret.txt`\n")
            .expect("prefijo del reporte det-read");
        assert_eq!(
            content.len(),
            time_debug::DET_SEALED_OUTPUT_CAP_BYTES,
            "el contenido debe truncarse al cap de 8 KiB (UTF-8 safe)"
        );
        let notes = ctx.pending_notes.drain();
        assert!(
            notes.iter().any(|n| n.contains("sealed, 0 LLM tokens")),
            "nota accionable del borde de sesión: {notes:?}"
        );

        // 0 I/O: el contenido sellado es la única fuente; si el fichero
        // cambia ahora, el replay no lo ve (no re-lee).
        fs::write(dir.join("secret.txt"), "CHANGED-AFTER-SEAL\n").unwrap();

        // El transcript `ONYXTR2` contiene los 2 sellados + 1 respuesta LLM.
        let mut tr = driver.transcript().clone();
        assert_eq!(
            tr.commands.len(),
            2,
            "los 2 sellados deben estar en ONYXTR2"
        );
        assert_eq!(tr.entries.len(), 1, "1 respuesta LLM grabada");
        // Round-trip del binario (la persistencia real de `--save-transcript`).
        let decoded = Transcript::from_bytes(&tr.to_bytes()).expect("round-trip ONYXTR2");
        assert_eq!(decoded.commands, tr.commands);
        // El prompt inicial `hola` se push-eó con `host.push` (fuera del
        // driver de grabación): se reconstruye a mano para el replay
        // (patrón SDD-05).
        tr.commands.insert(
            0,
            onyx_soul_agents::LoggedCommand {
                poll: 0,
                command: "hola".to_string(),
            },
        );

        let (mut replay_host, _rws) = build_host(
            1,
            cfg.clone(),
            None,
            Some(Box::new(CommandSpawnerSystem::new(false).with_max_steps(8))),
        )
        .unwrap();
        let mut replay_driver = ReplayBridge::new(tr).wrapping(HeadlessDriver::new());
        run_session(
            &mut replay_host,
            &mut replay_driver,
            &SessionOptions::default(),
            StopPolicy::ReplayExhausted { max_ticks: 64 },
        )
        .unwrap();

        // Bit-idéntico: mismo grafo EAV (ids de concepto, attrs, enlaces).
        assert_eq!(
            host.graph().export(),
            replay_host.graph().export(),
            "el replay debe ser bit-idéntico al live"
        );
        let rroot = replay_host.agents()[0];
        assert_eq!(replay_host.agent_state(rroot), Some(AgentState::Done));
        let rmem = replay_host.view(rroot).memory;
        let r_obs = rmem
            .iter()
            .find(|(k, _)| k == "observe")
            .expect("memoria `observe` en el replay");
        assert!(r_obs.1.contains("[REDACTED]"), "{r_obs:?}");
        assert!(
            !r_obs.1.contains("CHANGED-AFTER-SEAL"),
            "el replay no debe re-leer el fichero: {r_obs:?}"
        );
        let r_shell = rmem
            .iter()
            .find(|(k, _)| k == "shell")
            .expect("memoria `shell` en el replay");
        assert!(
            r_shell.1.contains("exit_code: 0") && r_shell.1.contains("hola"),
            "el replay no debe re-ejecutar el shell: {r_shell:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-07` Fase 2 + fix de auditoría (TEST-07.4): cirugía `/graph`
    /// **sellada** — el slash crudo solo **solicita** la mutación;
    /// `apply_session_action` (gate + bifurcación) devuelve el sellado
    /// `/__onyx_det_graph` que el spawner reejecuta in-tick (bit-a-bit en
    /// `openonyx replay`, 0 I/O); `mem_seq` estrictamente monótono (sin
    /// reutilización de ids tras `drop-mem`); hito `cmd:/graph-mutate` en el
    /// pack **en el tick que muta de verdad** (y ninguno para `inspect`);
    /// atributos reservados del framework intactos; `clear_seen_reads()`
    /// invocado (la deduplicación de `fs_read` se resetea); y reversibilidad:
    /// el preview 1 tick antes del drop aún muestra la memoria eliminada
    /// (solo RAM, 0 I/O; el rewind de rama es mecánica de SDD-05).
    #[test]
    fn graph_surgery_sealed_monotonic_milestones_and_preview() {
        use onyx_soul_agents::{AgentGraph, Graph, GraphView, Value, Vocab};

        let dir =
            std::env::temp_dir().join(format!("openonyx-graph-surgery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg = AgentConfig {
            default_max_steps: 8,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let snap_dir = dir.join("snaps");
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_step_snapshots: true,
            ..SessionOptions::default()
        };
        let spawner = CommandSpawnerSystem::new(false)
            .with_max_steps(8)
            .with_tools(tools.clone());
        let (mut host, ws_vocab) =
            build_host_with_options(1, cfg.clone(), &opts, Some(Box::new(spawner)), None).unwrap();
        let v = host.vocab();

        // Ring RAM del depurador: captura la frontera de cada tick (como el
        // bucle de sesión) para la reversibilidad por preview.
        let td = TimeDebugState::new(None);
        fn step_rec<R: Responder>(
            td: &TimeDebugState,
            host: &mut AgentHost,
            driver: &mut RecordingBridge<R>,
        ) {
            use onyx_soul_agents::Graph as _;
            host.step(driver);
            td.record_tick(host.ticks() - 1, &host.graph().export());
        }

        // Cadena de drivers real (el sellado viaja por `queue_ingress` →
        // `driver.poll` → grabado, como en `run_session`).
        let headless = HeadlessDriver::new();
        let handle = headless.handle();
        let mut driver = RecordingBridge::new(v, |req: &AgentView| {
            let r = match req.request {
                1 => "ok",
                2 => "more-done",
                3 => "again-done",
                _ => return None,
            };
            Some(Reply::done(req.agent, req.request, r))
        })
        .wrapping(headless);

        // Turno 1 (ticks 0..2) + turno 2 (ticks 3..5): root `Done`
        // "more-done". Al reactivar en el turno 2, `continue_agent` vuelca el
        // resultado previo como `say` (seq 1) y añade `user` (seq 2).
        host.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver);
        }
        host.push(OnyxEvent::Ingress(IngressEvent::Command("more".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver);
        }
        let root = host.agents()[0];
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(host.result(root).as_deref(), Some("more-done"));
        let mems: Vec<String> = host
            .view(root)
            .memory
            .iter()
            .map(|(k, t)| format!("{k}:{t}"))
            .collect();
        assert_eq!(
            mems,
            vec!["say:ok", "user:more"],
            "memoria inicial del root (volcado `say` + `user`): {mems:?}"
        );

        // TimeFreeze en el presente (último tick completado = 5): congelado
        // EN el presente, el cursor sigue al presente (fix A1) y ninguna
        // mutación bifurca.
        td.set_present(5);
        td.freeze();
        let ctx = det_session_ctx(&dir, &cfg, &ws_vocab, &tools, Some(td.clone()), None);

        // Deduplicación de `fs_read`: 2ª lectura idéntica → stub `@TOON`.
        fs::write(dir.join("doc.txt"), "one\ntwo\nthree\n").unwrap();
        let read_args = r#"{"path":"doc.txt"}"#;
        let r1 = tools.execute("fs_read", read_args).unwrap();
        assert!(r1.contains("three"), "{r1}");
        let r2 = tools.execute("fs_read", read_args).unwrap();
        assert!(
            r2.contains("unchanged_since_tick"),
            "2ª lectura dentro de la ventana: stub @TOON: {r2}"
        );

        // `/graph drop-mem 1..2` (fix de auditoría): el slash crudo solo
        // **solicita** la mutación; `apply_session_action` (gate +
        // bifurcación) devuelve el sellado `/__onyx_det_graph` que el
        // spawner reejecuta in-tick en el tick 6: elimina `say` (1) y
        // `user` (2); la nota `system` vuelca el `result` pendiente como
        // `say` (seq 3) y añade la propia nota (seq 4). Llama a
        // `clear_seen_reads()`.
        let sealed_drop = session::apply_session_action(
            &mut host,
            command::SessionAction::GraphDropMem { start: 1, end: 2 },
            &ctx,
            0,
        )
        .expect("drop-mem asentado debe devolver el comando sellado");
        assert!(
            sealed_drop.starts_with(time_debug::DET_GRAPH_CMD_PREFIX),
            "sellado con prefijo reservado: {sealed_drop}"
        );
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed_drop)));
        step_rec(&td, &mut host, &mut driver); // tick 6
        assert!(
            td.is_frozen() && td.cursor() == td.present(),
            "congelado en el presente: el cursor sigue al presente (0 bifurcaciones)"
        );

        let view = host.view(root);
        assert!(
            !view.memory.iter().any(|(_, t)| t == "more"),
            "la memoria droppeada no debe quedar: {:?}",
            view.memory
        );
        let drop_note = view
            .memory
            .iter()
            .find(|(k, t)| k == "system" && t.contains("[/graph drop-mem]"))
            .unwrap_or_else(|| panic!("nota `system` de drop-mem: {:?}", view.memory));
        assert!(
            drop_note
                .1
                .contains("Dropped 2 memory node(s) with mem_seq in [1..=2]"),
            "{drop_note:?}"
        );
        assert!(
            drop_note.1.contains("gaps are intentional"),
            "{drop_note:?}"
        );
        // Volcado del `result` pendiente (`"more-done"`, seq 3) + nota (seq 4).
        assert!(
            view.memory
                .iter()
                .any(|(k, t)| k == "say" && t == "more-done"),
            "el `result` pendiente se vuelca como `say`: {:?}",
            view.memory
        );
        assert_eq!(
            host.graph().get(root, v.mem_count),
            Some(Value::Int(4)),
            "`mem_count` monótono (los seqs 1..=2 no vuelven)"
        );
        // `clear_seen_reads()` invocado: la dedup se resetea.
        let r3 = tools.execute("fs_read", read_args).unwrap();
        assert_eq!(r3, r1, "tras drop-mem la dedup de fs_read se resetea");

        // `/graph edit-mem 3 <text>` (tick 7): mismo patrón sellado;
        // reescribe el texto del seq 3 (el volcado `say`) sin tocar nada más.
        let sealed_edit = session::apply_session_action(
            &mut host,
            command::SessionAction::GraphEditMem {
                seq: 3,
                text: "rewrote-by-test".into(),
            },
            &ctx,
            0,
        )
        .expect("edit-mem asentado debe devolver el comando sellado");
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed_edit)));
        step_rec(&td, &mut host, &mut driver); // tick 7
        let edited = host
            .graph()
            .related(root, v.rel_memory)
            .iter()
            .find(|m| matches!(host.graph().get(**m, v.mem_seq), Some(Value::Int(3))))
            .copied()
            .expect("memoria con mem_seq 3");
        assert_eq!(
            host.graph().get(edited, v.mem_text),
            Some(Value::Text("rewrote-by-test".into())),
            "edit-mem debe reescribir el texto del seq"
        );
        assert!(
            host.view(root)
                .memory
                .iter()
                .any(|(k, t)| k == "system" && t == "[/graph edit-mem] Rewrote mem_seq 3."),
            "nota `system` de edit-mem: {:?}",
            host.view(root).memory
        );

        // `/graph set-goal <text>` (tick 8): reescribe el goal del root.
        let sealed_goal = session::apply_session_action(
            &mut host,
            command::SessionAction::GraphSetGoal {
                text: "brand new goal".into(),
            },
            &ctx,
            0,
        )
        .expect("set-goal asentado debe devolver el comando sellado");
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed_goal)));
        step_rec(&td, &mut host, &mut driver); // tick 8
        assert_eq!(host.view(root).goal, "brand new goal");
        assert!(
            host.view(root)
                .memory
                .iter()
                .any(|(k, t)| k == "system"
                    && t.starts_with("[/graph set-goal] Root goal rewritten.")),
            "nota `system` de set-goal: {:?}",
            host.view(root).memory
        );

        // Atributos reservados del framework intactos tras la cirugía.
        assert_eq!(
            host.agent_state(root),
            Some(AgentState::Done),
            "state no se toca"
        );
        assert_eq!(
            host.graph().get(root, v.steps),
            Some(Value::Int(2)),
            "`steps` no se toca"
        );
        assert_eq!(
            host.graph().get(root, v.max_steps),
            Some(Value::Int(9)),
            "`max_steps` no se toca"
        );
        assert_eq!(
            host.graph().get(root, v.pending),
            Some(Value::Int(0)),
            "`pending` no se toca"
        );

        // Hitos: `cmd:/graph-mutate` en los ticks en que el **sellado** muta
        // de verdad (los slash crudos solo solicitaban) y ninguno para
        // `inspect` (read-only).
        let mutate_ticks = |dir: &Path| -> Vec<u64> {
            pack::PackSnapshotStore::new(dir)
                .entries()
                .iter()
                .filter(|m| m.tag == "cmd:/graph-mutate")
                .map(|m| m.tick)
                .collect()
        };
        assert_eq!(
            mutate_ticks(&snap_dir),
            vec![6, 7, 8],
            "un hito por mutación"
        );

        host.push(OnyxEvent::Ingress(IngressEvent::Command(
            "/graph inspect mem".into(),
        )));
        step_rec(&td, &mut host, &mut driver); // tick 9
        assert!(
            host.view(root)
                .memory
                .iter()
                .any(|(k, t)| k == "system" && t.starts_with("[/graph inspect] root memories:")),
            "inspect debe anotar el reporte: {:?}",
            host.view(root).memory
        );
        assert_eq!(
            mutate_ticks(&snap_dir),
            vec![6, 7, 8],
            "inspect no emite hito `cmd:/graph-mutate`"
        );

        // Turno 3: las siguientes memorias siguen secuencias > máximo histórico.
        host.push(OnyxEvent::Ingress(IngressEvent::Command("again".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver); // ticks 10..12
        }
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        let mut seqs: Vec<i64> = host
            .graph()
            .related(root, v.rel_memory)
            .iter()
            .filter_map(|m| match host.graph().get(*m, v.mem_seq) {
                Some(Value::Int(s)) => Some(s),
                _ => None,
            })
            .collect();
        seqs.sort_unstable();
        assert_eq!(
            seqs,
            vec![3, 4, 5, 6, 7, 8],
            "`mem_seq` estrictamente monótono (los droppeados 1..=2 no se reutilizan)"
        );
        assert_eq!(
            host.graph().get(root, v.mem_count),
            Some(Value::Int(8)),
            "`mem_count` monótono tras drop-mem"
        );

        // Reversibilidad (0 I/O, solo RAM): 1 tick antes del drop, la memoria
        // `user` ("more") aún está; en el tick del drop, no.
        let before = td.preview_graph(5).expect("preview del tick 5 (pre-drop)");
        let after = td.preview_graph(6).expect("preview del tick 6 (post-drop)");
        let check_more = |bytes: &[u8]| -> bool {
            let mut g = AgentGraph::new();
            g.import(bytes).expect("import del preview");
            let pv = Vocab::resolve(&mut g);
            g.related(root, pv.rel_memory)
                .iter()
                .any(|m| matches!(g.get(*m, pv.mem_text), Some(Value::Text(t)) if t == "more"))
        };
        assert!(
            check_more(&before.export()),
            "el preview del tick 5 debe mostrar la memoria droppeada"
        );
        assert!(
            !check_more(&after.export()),
            "el preview del tick 6 ya no la muestra"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-07` fix de auditoría (TEST-07.4b, spec §10): flujo E2E de
    /// bifurcación — `scrub_to(tick_pasado)` (auto-congela) → `/graph
    /// drop-mem` → `apply_session_action` **confirma automáticamente** la
    /// bifurcación en `tick_pasado` (fork del pack + restore ring-first); el
    /// drop se aplica sobre **ese estado** (no sobre el futuro) y el cursor
    /// sigue al nuevo presente congelado.
    #[test]
    fn graph_surgery_branches_from_past_cursor_e2e() {
        use onyx_soul_agents::{GraphView, Value};

        let dir =
            std::env::temp_dir().join(format!("openonyx-graph-branch-e2e-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let cfg = AgentConfig {
            default_max_steps: 8,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let snap_dir = dir.join("snaps");
        let shared = SharedPackStore::new(&snap_dir, None);
        // Hitos en cada tick (`periodic`) para que el pack tenga futuro
        // bifurcable más allá del tick pasado.
        let opts = SessionOptions {
            snapshot_dir: Some(snap_dir.clone()),
            save_step_snapshots: true,
            snapshot_every: Some(1),
            ..SessionOptions::default()
        };
        let spawner = CommandSpawnerSystem::new(false)
            .with_max_steps(8)
            .with_tools(tools.clone());
        // Mismo host que la sesión real: el store es ring-RAM-first
        // (`TimeDebugSnapshotStore`) sobre el pack compartido (restore sin I/O).
        let td = TimeDebugState::new(None);
        let td_store = TimeDebugSnapshotStore::new(Some(shared.clone()), td.ring_arc());
        let (mut host, ws_vocab) = build_host_with_shared_store(
            1,
            cfg.clone(),
            &opts,
            Some(Box::new(spawner)),
            None,
            Some(shared.clone()),
            Some(td_store),
        )
        .unwrap();
        let v = host.vocab();

        let headless = HeadlessDriver::new();
        let handle = headless.handle();
        let mut driver = RecordingBridge::new(v, |req: &AgentView| {
            let r = match req.request {
                1 => "ok",
                2 => "more-done",
                3 => "again-done",
                _ => return None,
            };
            Some(Reply::done(req.agent, req.request, r))
        })
        .wrapping(headless);
        fn step_rec<R: Responder>(
            td: &TimeDebugState,
            host: &mut AgentHost,
            driver: &mut RecordingBridge<R>,
        ) {
            use onyx_soul_agents::Graph as _;
            host.step(driver);
            td.record_tick(host.ticks() - 1, &host.graph().export());
        }

        // Turno 1 (ticks 0..2), turno 2 (3..5), turno 3 (6..8): root `Done`
        // "again-done". En el tick 5 la memoria es `["say:ok","user:more"]`;
        // el futuro (tick 8) añade además "user:again".
        host.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver);
        }
        host.push(OnyxEvent::Ingress(IngressEvent::Command("more".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver);
        }
        host.push(OnyxEvent::Ingress(IngressEvent::Command("again".into())));
        for _ in 0..3 {
            step_rec(&td, &mut host, &mut driver);
        }
        let root = host.agents()[0];
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(host.ticks(), 9, "3 turnos = 9 ticks");

        let mut orig_entries_before: Vec<(u64, String)> = PackSnapshotStore::new(&snap_dir)
            .entries()
            .iter()
            .map(|m| (m.tick, m.tag.clone()))
            .collect();
        orig_entries_before.sort_unstable();
        assert!(
            orig_entries_before.iter().any(|(t, _)| *t == 8),
            "el pack debe tener futuro (tick 8) para bifurcar: {orig_entries_before:?}"
        );

        // Scrub al pasado (fin del turno 2) → auto-congelación.
        td.scrub_to(5).unwrap();
        assert!(td.is_frozen());
        assert!(td.cursor() < td.present());

        let ctx = det_session_ctx(
            &dir,
            &cfg,
            &ws_vocab,
            &tools,
            Some(td.clone()),
            Some(shared.clone()),
        );

        // `/graph drop-mem 2` (drop de "user:more") **sobre el pasado**: la
        // bifurcación se confirma automáticamente en el tick 5.
        let sealed = session::apply_session_action(
            &mut host,
            command::SessionAction::GraphDropMem { start: 2, end: 2 },
            &ctx,
            0,
        )
        .expect("la mutación debe devolver el comando sellado");
        assert!(
            sealed.starts_with(time_debug::DET_GRAPH_CMD_PREFIX),
            "{sealed}"
        );
        let notes = ctx.pending_notes.drain();
        assert!(
            notes
                .iter()
                .any(|n| n.contains("[time-branch] Branched from tick 5")),
            "bifurcación confirmada automáticamente en el tick pasado: {notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("Branched snapshots into")),
            "fork del pack de snapshots: {notes:?}"
        );
        assert!(
            notes
                .iter()
                .any(|n| n.contains("Applied (sealed, 0 LLM tokens)")),
            "la mutación quedó sellada: {notes:?}"
        );

        // El host restaurado al estado del tick 5: la memoria del turno 3
        // ("user:again") ya no existe (el futuro quedó preservado, no vivo).
        assert_eq!(host.ticks(), 6, "el reloj vuelve a cursor+1");
        let view = host.view(root);
        assert!(
            !view.memory.iter().any(|(_, t)| t == "again"),
            "el estado restaurado no incluye el futuro (turno 3): {:?}",
            view.memory
        );
        assert!(
            view.memory.iter().any(|(_, t)| t == "more"),
            "el estado del tick 5 SÍ tiene `user:more` (pendiente de drop): {:?}",
            view.memory
        );

        // El sellado se reinyecta: el drop se aplica sobre **ese** estado,
        // no sobre el futuro.
        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed)));
        step_rec(&td, &mut host, &mut driver); // nuevo tick 6 (línea bifurcada)
        let view = host.view(root);
        assert!(
            !view.memory.iter().any(|(_, t)| t == "more"),
            "`user:more` fue droppeado: {:?}",
            view.memory
        );
        assert!(
            view.memory.iter().any(|(k, t)| k == "say" && t == "ok"),
            "`say:ok` (del tick 5) permanece: {:?}",
            view.memory
        );
        assert!(
            !view.memory.iter().any(|(_, t)| t == "again"),
            "el drop se aplicó en el estado del tick 5, no en el futuro: {:?}",
            view.memory
        );
        assert!(
            view.memory.iter().any(|(k, t)| k == "system"
                && t.contains("Dropped 1 memory node(s) with mem_seq in [2..=2]")),
            "nota exacta del drop: {:?}",
            view.memory
        );
        assert_eq!(
            host.graph().get(root, v.mem_count),
            Some(Value::Int(4)),
            "mem_count del estado tick 5 (2) + volcado `say` (3) + nota (4)"
        );

        // El cursor sigue al nuevo presente, sin descongelar.
        assert!(td.is_frozen(), "sigue congelado (0 descongelaciones)");
        assert_eq!(td.present(), 6, "presente de la nueva línea");
        assert_eq!(td.cursor(), 6, "el cursor sigue al nuevo presente");

        // El pack bifurcó: la línea activa es el fork (con la nueva
        // mutación en el tick 6) y la línea original queda intacta.
        // (No re-computar `default_fork_dir` aquí: la heurística anti-
        // colisión vería el fork recién creado.)
        let fork_dir = shared.current_dir();
        assert_ne!(
            fork_dir, snap_dir,
            "la línea activa no es la línea original"
        );
        assert!(
            fork_dir.to_string_lossy().contains("snaps.fork-t5"),
            "el directorio del fork es determinista: {fork_dir:?}"
        );
        let mut orig_entries_after: Vec<(u64, String)> = PackSnapshotStore::new(&snap_dir)
            .entries()
            .iter()
            .map(|m| (m.tick, m.tag.clone()))
            .collect();
        orig_entries_after.sort_unstable();
        assert_eq!(
            orig_entries_after, orig_entries_before,
            "la línea original se preserva intacta (el futuro no se toca)"
        );
        let fork_mut = PackSnapshotStore::new(&fork_dir)
            .entries()
            .iter()
            .filter(|m| m.tag == "cmd:/graph-mutate")
            .map(|m| m.tick)
            .collect::<Vec<_>>();
        assert_eq!(
            fork_mut,
            vec![6],
            "hito de la mutación en la línea bifurcada"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// `SDD-07` Fase 2 (TEST-07.5): primitivas 0-tokens —
    /// `/step [n]` avanza `n` ticks deterministas **sin** invocar al LLM
    /// (clamp 1..=64, exige frozen y no descongela); `/step-llm` reactiva el
    /// root `Done`→`Idle` sellado en-tick (0 I/O) y permite **exactamente 1
    /// turno LLM** (el gate `try_acquire_llm_turn` re-congela al consumirlo);
    /// gate de concurrencia: mutaciones bloqueadas con nota accionable si
    /// hay LLM en vuelo, tool calls pendientes o aprobaciones; permitidas al
    /// settling.
    #[test]
    fn det_step_step_llm_and_mutation_gate() {
        use onyx_soul_agents::{Graph, GraphView, Value, pending_approvals, pending_tool_calls};

        let dir = std::env::temp_dir().join(format!("openonyx-det-step-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = AgentConfig {
            default_max_steps: 8,
            default_timeout_ticks: 64,
            ..AgentConfig::default()
        };
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);

        // --- Host A: `/step` (0 LLM) y `/step-llm` (1 turno exacto) -----------
        let llm_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (mut host, ws_vocab) = build_host(
            1,
            cfg.clone(),
            None,
            Some(Box::new(CommandSpawnerSystem::new(false).with_max_steps(8))),
        )
        .unwrap();
        let v = host.vocab();
        let llm_ref = Arc::clone(&llm_calls);
        let headless = HeadlessDriver::new();
        let handle = headless.handle();
        let mut driver = RecordingBridge::new(host.vocab(), move |req: &AgentView| {
            let r = match req.request {
                1 => "ok",
                2 => "llm answer",
                _ => return None,
            };
            llm_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Some(Reply::done(req.agent, req.request, r))
        })
        .wrapping(headless);

        let td = TimeDebugState::new(None);
        host.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        for _ in 0..3 {
            host.step(&mut driver);
            td.record_tick(host.ticks() - 1, &host.graph().export());
        }
        let root = host.agents()[0];
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(llm_calls.load(std::sync::atomic::Ordering::Acquire), 1);

        td.set_present(host.ticks() - 1);
        td.freeze();
        let ctx = det_session_ctx(&dir, &cfg, &ws_vocab, &tools, Some(td.clone()), None);

        // Sin congelación: `/step` se rechaza con nota accionable.
        let td_unfrozen = TimeDebugState::new(None);
        td_unfrozen.set_present(host.ticks() - 1);
        let ctx_unfrozen = det_session_ctx(&dir, &cfg, &ws_vocab, &tools, Some(td_unfrozen), None);
        let r = session::apply_session_action(
            &mut host,
            command::SessionAction::Step(1),
            &ctx_unfrozen,
            0,
        );
        assert!(r.is_none(), "/step sin congelación no avanza: {r:?}");
        let notes = ctx_unfrozen.pending_notes.drain();
        assert!(notes.iter().any(|n| n.contains("Not frozen")), "{notes:?}");

        // `/step 3`: +3 ticks exactos, 0 LLM, sigue congelado.
        let t0 = host.ticks();
        let r = session::apply_session_action(&mut host, command::SessionAction::Step(3), &ctx, 0);
        assert!(r.is_none(), "/step no reinyecta nada: {r:?}");
        assert_eq!(host.ticks(), t0 + 3, "Step(3) avanza exactamente 3 ticks");
        assert_eq!(
            llm_calls.load(std::sync::atomic::Ordering::Acquire),
            1,
            "0 LLM en /step"
        );
        assert!(td.is_frozen(), "/step no descongela");
        assert_eq!(
            td.present(),
            t0 + 3 - 1,
            "present avanza con los ticks registrados"
        );
        let notes = ctx.pending_notes.drain();
        assert!(
            notes
                .iter()
                .any(|n| n.contains("Advanced 3 deterministic tick(s)")),
            "nota accionable de /step: {notes:?}"
        );

        // Clamps: Step(0) → 1 tick; Step(1000) → 64.
        let t1 = host.ticks();
        session::apply_session_action(&mut host, command::SessionAction::Step(0), &ctx, 0);
        assert_eq!(host.ticks(), t1 + 1, "Step(0) se clampa a 1");
        let t2 = host.ticks();
        session::apply_session_action(&mut host, command::SessionAction::Step(1000), &ctx, 0);
        assert_eq!(host.ticks(), t2 + 64, "Step(1000) se clampa a 64");
        assert_eq!(
            llm_calls.load(std::sync::atomic::Ordering::Acquire),
            1,
            "0 LLM en los clamps"
        );

        // `/step-llm`: reactiva el root `Done`→`Idle` sellado (en-tick, 0 I/O).
        // El usuario sigue la frontera (scrub al presente + re-congelación):
        // sin esto la mutación bifurcaría desde el cursor antiguo.
        td.scrub_to(td.present()).unwrap();
        td.freeze();
        let sealed =
            session::apply_session_action(&mut host, command::SessionAction::StepLlm, &ctx, 0)
                .expect("StepLlm debe devolver el comando sellado");
        assert_eq!(sealed, time_debug::DET_STEP_LLM_CMD_PREFIX);
        let notes = ctx.pending_notes.drain();
        assert!(
            notes.iter().any(|n| n.contains("Granted 1 LLM turn")),
            "{notes:?}"
        );

        handle.push_event(OnyxEvent::Ingress(IngressEvent::Command(sealed)));
        host.step(&mut driver); // intercept: Done → Idle, max_steps += max_steps_per_turn
        assert_eq!(host.agent_state(root), Some(AgentState::Idle));
        let steps_now = match host.graph().get(root, v.steps) {
            Some(Value::Int(n)) => n,
            other => panic!("steps = {other:?}"),
        };
        assert_eq!(
            host.graph().get(root, v.max_steps),
            Some(Value::Int(steps_now + 8)),
            "max_steps += max_steps_per_turn (8) en la reactivación"
        );
        host.step(&mut driver); // Thinking → request 2 (el único despacho LLM)
        host.step(&mut driver); // reply → Done "llm answer"
        assert_eq!(host.agent_state(root), Some(AgentState::Done));
        assert_eq!(host.result(root).as_deref(), Some("llm answer"));
        assert_eq!(
            llm_calls.load(std::sync::atomic::Ordering::Acquire),
            2,
            "exactamente 1 turno LLM tras /step-llm"
        );
        // El gate `try_acquire_llm_turn` (live: `DynamicLlmDriver::present`)
        // permite el único turno concedido y re-congela al consumirlo.
        assert!(
            td.try_acquire_llm_turn(),
            "el turno concedido debe despacharse"
        );
        assert!(
            !td.try_acquire_llm_turn(),
            "consumido → re-congelado (0 turnos más)"
        );
        assert!(td.is_frozen());

        // --- Gate de concurrencia (host C: settling → permitido; luego cada
        //     causa de bloqueo, con nota accionable) ---------------------------
        let llm_c = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (mut host_c, _ws_c) = build_host(
            1,
            cfg.clone(),
            None,
            Some(Box::new(CommandSpawnerSystem::new(false).with_max_steps(8))),
        )
        .unwrap();
        let v_c = host_c.vocab();
        let llm_ref_c = Arc::clone(&llm_c);
        let mut driver_c = RecordingBridge::new(host_c.vocab(), move |req: &AgentView| {
            if req.name == "worker" || req.name == "approver" {
                Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "fs_write",
                    r#"{"path":"x.txt","content":"x"}"#,
                ))
            } else {
                llm_ref_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Some(Reply::done(req.agent, req.request, "ok"))
            }
        });
        host_c.push(OnyxEvent::Ingress(IngressEvent::Command("hola".into())));
        for _ in 0..3 {
            host_c.step(&mut driver_c);
        }
        let root_c = host_c.agents()[0];
        assert_eq!(host_c.agent_state(root_c), Some(AgentState::Done));

        let td_c = TimeDebugState::new(None);
        td_c.set_present(host_c.ticks() - 1);
        td_c.freeze();
        let ctx_c = det_session_ctx(&dir, &cfg, &_ws_c, &tools, Some(td_c), None);

        // Settled (0 en vuelo, 0 tools, 0 aprobaciones) → mutación permitida.
        let sealed_c = session::apply_session_action(
            &mut host_c,
            command::SessionAction::DetShell {
                command: "echo ok".into(),
            },
            &ctx_c,
            0,
        )
        .expect("settled → DetShell permitido");
        assert!(
            sealed_c.starts_with(time_debug::DET_SHELL_CMD_PREFIX),
            "{sealed_c}"
        );

        // LLM en vuelo → bloqueado con nota accionable.
        let r = session::apply_session_action(
            &mut host_c,
            command::SessionAction::DetShell {
                command: "echo x".into(),
            },
            &ctx_c,
            1,
        );
        assert!(r.is_none(), "con LLM en vuelo no se muta: {r:?}");
        let notes = ctx_c.pending_notes.drain();
        assert!(
            notes.iter().any(|n| n.contains("vuelo")),
            "nota accionable con la causa: {notes:?}"
        );

        // Tool call pendiente (`Acting`) → bloqueado.
        host_c.spawn(
            &onyx_soul_agents::AgentSpec::new("worker", "run a tool")
                .with_tools(["fs_write"].iter().copied()),
        );
        for _ in 0..4 {
            if pending_tool_calls(host_c.graph(), &v_c).is_empty() {
                host_c.step(&mut driver_c);
            } else {
                break;
            }
        }
        assert!(
            !pending_tool_calls(host_c.graph(), &v_c).is_empty(),
            "el worker debe quedar con tool call pendiente"
        );
        let r = session::apply_session_action(
            &mut host_c,
            command::SessionAction::DetShell {
                command: "echo x".into(),
            },
            &ctx_c,
            0,
        );
        assert!(r.is_none(), "con tool call pendiente no se muta: {r:?}");
        let notes = ctx_c.pending_notes.drain();
        assert!(
            notes.iter().any(|n| n.contains("tool")),
            "nota accionable con la causa: {notes:?}"
        );

        // Aprobación pendiente (`WaitingApproval`) → bloqueado.
        host_c.spawn(
            &onyx_soul_agents::AgentSpec::new("approver", "needs approval")
                .with_tools(["fs_write"].iter().copied())
                .with_approval_tools(["fs_write"].iter().copied()),
        );
        for _ in 0..4 {
            if pending_approvals(host_c.graph(), &v_c).is_empty() {
                host_c.step(&mut driver_c);
            } else {
                break;
            }
        }
        assert!(
            !pending_approvals(host_c.graph(), &v_c).is_empty(),
            "el approver debe quedar en WaitingApproval"
        );
        let r = session::apply_session_action(
            &mut host_c,
            command::SessionAction::DetShell {
                command: "echo x".into(),
            },
            &ctx_c,
            0,
        );
        assert!(r.is_none(), "con aprobación pendiente no se muta: {r:?}");
        let notes = ctx_c.pending_notes.drain();
        assert!(
            notes.iter().any(|n| n.contains("aprobación")),
            "nota accionable con la causa: {notes:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn harness_slash_command_switches_modes_validates_and_shows_phase() {
        use onyx_soul_agents::GraphView;

        let dir = env::temp_dir().join(format!(
            "openonyx_harness_cmd_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut policy = WorkspacePolicy::new(&dir).unwrap();
        policy.sandbox.mode = SandboxMode::Off;
        let tools = WorkspaceTools::new(policy);
        let spawner = CommandSpawnerSystem::new(true).with_tools(tools);
        let (mut host, _ws_vocab) =
            session::build_host(1, AgentConfig::default(), None, Some(Box::new(spawner))).unwrap();
        let harness_attr = host.vocab().harness;
        let phase_attr = host.vocab().phase;
        let pending_attr = host.vocab().pending;
        let spec = make_spec("fix it", true, &[]).with_extra(
            harness_attr,
            onyx_soul_agents::Value::Text("classic".into()),
        );
        host.spawn(&spec);
        let mut driver = HeadlessDriver::new();
        host.step(&mut driver);
        let id = host.agents()[0];

        let send = |host: &mut AgentHost, driver: &mut HeadlessDriver, cmd: &str| {
            host.push(OnyxEvent::Ingress(IngressEvent::Command(cmd.into())));
            host.step(driver);
        };
        let last_system_note = |host: &AgentHost, id: onyx_soul_agents::ConceptId| -> String {
            host.view(id)
                .memory
                .into_iter()
                .rev()
                .find(|(k, _)| k == "system")
                .map(|(_, t)| t)
                .unwrap_or_default()
        };

        send(&mut host, &mut driver, "/harness");
        assert!(
            last_system_note(&host, id).contains("Current harness: classic"),
            "{}",
            last_system_note(&host, id)
        );

        send(&mut host, &mut driver, "/harness turbo");
        let note = last_system_note(&host, id);
        assert!(note.contains("turbo"), "{note}");
        assert!(
            note.contains("guided") && note.contains("classic") && note.contains("free"),
            "{note}"
        );
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("classic".into()))
        );

        // Free with sandbox off is rejected and mode stays classic.
        send(&mut host, &mut driver, "/harness free");
        let note = last_system_note(&host, id);
        assert!(note.contains("free") && note.contains("off"), "{note}");
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("classic".into()))
        );

        // The in-flight request keeps classic; the switch is queued for the next boundary.
        send(&mut host, &mut driver, "/harness guided");
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("classic".into()))
        );
        assert_eq!(
            host.graph().get(id, host.vocab().harness_pending),
            Some(onyx_soul_agents::Value::Text("guided".into()))
        );
        let note = last_system_note(&host, id);
        assert!(note.contains("Applies at the next turn boundary"), "{note}");
        // Complete the current (classic) turn -> pending guided applies at the boundary.
        let request = match host.graph().get(id, pending_attr) {
            Some(onyx_soul_agents::Value::Int(n)) => u64::try_from(n).unwrap(),
            other => panic!("pending request expected, got {other:?}"),
        };
        host.push(Reply::done(id, request, "done").to_event());
        host.step(&mut driver);
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("guided".into()))
        );
        assert_eq!(
            host.graph().get(id, phase_attr),
            Some(onyx_soul_agents::Value::Text("localise".into()))
        );
        send(&mut host, &mut driver, "/harness");
        let note = last_system_note(&host, id);
        assert!(
            note.contains("guided") && note.contains("localise"),
            "{note}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn free_harness_requires_build_mode_and_rejects_plan_transitions() {
        use onyx_soul_agents::GraphView;
        use onyx_workspace::WorkspaceModeHandle;

        let dir = env::temp_dir().join(format!(
            "openonyx_harness_plan_gate_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut policy = WorkspacePolicy::new(&dir).unwrap();
        policy.sandbox.mode = SandboxMode::WorkspaceWrite;
        let tools = WorkspaceTools::new(policy);
        let mode_handle = WorkspaceModeHandle::new(WorkspaceMode::Build);
        let spawner = CommandSpawnerSystem::new(true)
            .with_tools(tools)
            .with_mode_handle(mode_handle.clone());
        let (mut host, _ws_vocab) =
            session::build_host(1, AgentConfig::default(), None, Some(Box::new(spawner))).unwrap();
        let harness_attr = host.vocab().harness;
        let pending_attr = host.vocab().pending;
        let spec = make_spec("fix it", true, &[]).with_extra(
            harness_attr,
            onyx_soul_agents::Value::Text("classic".into()),
        );
        host.spawn(&spec);
        let mut driver = HeadlessDriver::new();
        host.step(&mut driver);
        let id = host.agents()[0];
        // Finish the first turn so the agent is Done and switches apply immediately.
        let request = match host.graph().get(id, pending_attr) {
            Some(onyx_soul_agents::Value::Int(n)) => u64::try_from(n).unwrap(),
            other => panic!("pending request expected, got {other:?}"),
        };
        host.push(Reply::done(id, request, "done").to_event());
        host.step(&mut driver);

        let send = |host: &mut AgentHost, driver: &mut HeadlessDriver, cmd: &str| {
            host.push(OnyxEvent::Ingress(IngressEvent::Command(cmd.into())));
            host.step(driver);
        };
        let last_system_note = |host: &AgentHost, id: onyx_soul_agents::ConceptId| -> String {
            host.view(id)
                .memory
                .into_iter()
                .rev()
                .find(|(k, _)| k == "system")
                .map(|(_, t)| t)
                .unwrap_or_default()
        };

        send(&mut host, &mut driver, "/mode plan");
        assert_eq!(mode_handle.get(), WorkspaceMode::Plan);
        send(&mut host, &mut driver, "/harness free");
        let note = last_system_note(&host, id);
        assert!(
            note.contains("free") && note.contains("PLAN") && note.contains("shell_exec"),
            "{note}"
        );
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("classic".into()))
        );
        assert_eq!(mode_handle.get(), WorkspaceMode::Plan);

        send(&mut host, &mut driver, "/mode build");
        assert_eq!(mode_handle.get(), WorkspaceMode::Build);
        send(&mut host, &mut driver, "/harness free");
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("free".into()))
        );
        send(&mut host, &mut driver, "/mode plan");
        let note = last_system_note(&host, id);
        assert!(
            note.contains("Rejected")
                && note.contains("free")
                && note.contains("PLAN")
                && note.contains("shell_exec"),
            "{note}"
        );
        assert_eq!(mode_handle.get(), WorkspaceMode::Build);
        send(&mut host, &mut driver, "/harness classic");
        assert_eq!(
            host.graph().get(id, harness_attr),
            Some(onyx_soul_agents::Value::Text("classic".into()))
        );
        send(&mut host, &mut driver, "/mode plan");
        assert_eq!(mode_handle.get(), WorkspaceMode::Plan);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn guided_validate_without_rules_reports_skipped_not_pass() {
        let dir = env::temp_dir().join(format!(
            "openonyx_guided_verify_skip_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let tools = WorkspaceTools::new(policy);
        let (mut host, ws_vocab) =
            session::build_host(1, AgentConfig::default(), None, None).unwrap();
        let harness_attr = host.vocab().harness;
        let phase_attr = host.vocab().phase;
        let spec = make_spec("fix it", true, &[])
            .with_extra(harness_attr, onyx_soul_agents::Value::Text("guided".into()))
            .with_extra(phase_attr, onyx_soul_agents::Value::Text("validate".into()));
        host.spawn(&spec);
        let mut driver = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode(WorkspaceMode::Build)
            .with_workspace_vocab(ws_vocab);
        let mut done = false;
        for _ in 0..12 {
            host.step(&mut driver);
            let id = host.agents()[0];
            if host.agent_state(id) == Some(AgentState::Done) {
                done = true;
                break;
            }
        }
        assert!(done, "guided validate without rules must finish Done");
        let id = host.agents()[0];
        let result = host.result(id).unwrap_or_default();
        assert!(result.contains("[verify: SKIPPED]"), "{result}");
        assert!(!result.contains("[verify: PASS]"), "{result}");
        let mem = host.view(id).memory;
        assert!(
            !mem.iter().any(|(_, t)| t.contains("[verify: PASS]")),
            "no-rule verify must never claim PASS: {mem:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn guided_validate_runs_verify_and_failure_returns_to_repair() {
        use onyx_soul_agents::GraphView;

        let dir = env::temp_dir().join(format!(
            "openonyx_guided_verify_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut policy = WorkspacePolicy::new(&dir).unwrap();
        policy = policy.with_verify(onyx_workspace::VerifyConfig {
            on_edit: false,
            max_secs: 10,
            rules: vec![onyx_workspace::VerifyRule {
                glob: "**/*".to_string(),
                command: "exit 1".to_string(),
                max_secs: Some(5),
            }],
        });
        let tools = WorkspaceTools::new(policy);
        let (mut host, ws_vocab) =
            session::build_host(1, AgentConfig::default(), None, None).unwrap();
        let harness_attr = host.vocab().harness;
        let phase_attr = host.vocab().phase;
        let spec = make_spec("fix it", true, &[])
            .with_extra(harness_attr, onyx_soul_agents::Value::Text("guided".into()))
            .with_extra(phase_attr, onyx_soul_agents::Value::Text("validate".into()));
        host.spawn(&spec);
        let mut driver = WorkspaceToolBridge::new(host.vocab(), tools)
            .with_mode(WorkspaceMode::Build)
            .with_workspace_vocab(ws_vocab);
        let mut returned_to_repair = false;
        for _ in 0..12 {
            host.step(&mut driver);
            let Some(id) = host.agents().first().copied() else {
                continue;
            };
            if host.graph().get(id, phase_attr)
                == Some(onyx_soul_agents::Value::Text("repair".into()))
            {
                returned_to_repair = true;
                break;
            }
        }
        assert!(returned_to_repair, "validate failure must return to repair");
        let id = host.agents()[0];
        let mem = host.view(id).memory;
        assert!(
            mem.iter()
                .any(|(k, t)| k == "tool_error" && t.contains("[verify: FAIL]")),
            "failure output must be in memory: {mem:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

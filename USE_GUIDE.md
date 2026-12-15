# openOnyx User Guide

> 🇪🇸 **[Lee esta guía en Español (España)](GUIA_DE_USO.md)** · 📚 **[Full Technical Manual](docs/manual/index-en.md)**

A practical quick-start and daily-workflow guide to installing, configuring, and running **openOnyx (`openonyx`)**—covering the terminal UI (TUI), LLM providers, mode-based security and OS sandboxing, time-travel with `TimeFreeze`, isolated Git worktree subagents, AST navigation (`onyx-scent`), local service orchestration (`sprout.toml`), MCP servers, and the Web UI.

---

## 1. Installation & Quick Start

Install the `openonyx` binary (published on crates.io; requires Rust ≥ 1.85 and Git on `PATH`):

```sh
# Install globally into ~/.cargo/bin
cargo install open-onyx

# Or, from the OnYX repository root, build in release mode
cargo build --release -p open-onyx
```

Verify your installation and workspace health:

```sh
openonyx --version
openonyx --help
openonyx doctor
```

> **Note:** If `openonyx` is not on your `PATH`, replace `openonyx` with `cargo run --release -p open-onyx --` (or run `./target/release/openonyx` on Linux/macOS and `.\target\release\openonyx.exe` on Windows).

### Your First Interactive Session

Start with `--auto-save` so snapshots and deterministic transcripts are automatically recorded:

**Linux / macOS (`bash`/`zsh`):**
```sh
export GEMINI_API_KEY="your-api-key"
openonyx chat --auto-save
```

**Windows (`PowerShell`):**
```powershell
$env:GEMINI_API_KEY = "your-api-key"
openonyx chat --auto-save
```

With `--auto-save` (or `ONYX_AUTO_SAVE=1`), openOnyx stores `snapshots.onyxpack` and the `*.tr` deterministic transcript together under `.onyx/vault/<YYYYMMDD-HHMMSS>_<model>[_<branch>]/` (git-ignored).

---

## 2. LLM Providers, Local Models & Profiles

`openonyx` supports three native backends via `--provider <gemini|openai|anthropic>`:

| Provider | `--provider` | Default Model | API Key Env Var | Custom Base URL |
| --- | --- | --- | --- | --- |
| Google Gemini | `gemini` *(headless default)* | `gemini-4-hydrogen` | `GEMINI_API_KEY` | `--api-base` / `GEMINI_API_BASE` |
| OpenAI & compatible | `openai` | `gpt-4o` | `OPENAI_API_KEY` | `--api-base` / `OPENAI_API_BASE` / `OPENAI_BASE_URL` |
| Anthropic | `anthropic` | `claude-sonnet-4-5` | `ANTHROPIC_API_KEY` | `--api-base` / `ANTHROPIC_API_BASE` |

You can also set `ONYX_API_KEY` as a shared fallback key, as well as `ONYX_PROVIDER`, `ONYX_MODEL`, and `ONYX_EFFORT` (`low`, `medium`, `high`).

> **Zero-config startup:** interactive `openonyx chat` and `openonyx serve` start in the `unconfigured` state (0 network calls) when there is no provider, no available `[[llm_profiles]]` profile and no credentials; configure them in place via `/llm` (TUI) or the Web modal, with the API key kept only in RAM. Headless `run`/`bench` still default to Gemini and require a resolved provider.

### Common Provider Examples

```sh
# Gemini with high reasoning effort
openonyx chat --provider gemini --model gemini-2.5-pro --effort high --auto-save

# Anthropic with an explicit extended-thinking token budget (0 or 1024..=60000)
openonyx chat --provider anthropic --model claude-sonnet-4-5 --thinking-budget 8192 --auto-save

# OpenRouter or another OpenAI-compatible HTTPS endpoint
openonyx chat --provider openai --api-base https://openrouter.ai/api/v1 --model anthropic/claude-sonnet-4 --allow-custom-auth-host --auto-save

# Local models (Ollama, vLLM, LM Studio): no API key needed on localhost/127.0.0.1
openonyx chat --provider openai --api-base http://localhost:11434/v1 --model qwen2.5-coder:14b --effort low --auto-save
```

> **Credential safety:** `--api-base` only allows `http://` on loopback addresses (`localhost`, `127.0.0.1`, `[::1]`). To send API keys to a non-official remote HTTPS host, explicitly pass `--allow-custom-auth-host` (or set `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`).

### Reusable LLM Profiles (`[[llm_profiles]]`)

Define named profiles in `.onyx/config.toml` (or `~/.onyx/config.toml`) to switch providers or models on the fly inside the TUI:

```toml
[[llm_profiles]]
id = "gemini-pro"
provider = "gemini"
model = "gemini-2.5-pro"
effort = "high"

[[llm_profiles]]
id = "local-qwen"
provider = "openai"
model = "qwen2.5-coder:14b"
api_base = "http://localhost:11434/v1"
effort = "low"
```

Supported `[[llm_profiles]]` fields: `id`, `provider`, `model`, `effort`, `api_base`, `api_key_env`. Inside a session, switch with `/profile <id>`, `/provider <gemini|openai|anthropic>`, `/model <name>`, or `/effort <auto|low|medium|high>`.

> **Remote non-official host opt-in:** the `allow_custom_auth_host` for sending your API key to a non-official HTTPS endpoint **is not declared in `config.toml`** (anti-exfiltration design: the parser rejects it as an unknown key). It is always passed at startup, via `--allow-custom-auth-host` or `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`.

---

## 3. Using the Terminal UI (`openonyx chat`)

The TUI organizes conversations, agents, services, plans, and snapshots into five dedicated views.

### Main Views (`F1`–`F5`)

| Key | View / Equivalent Command | Purpose |
| --- | --- | --- |
| `F1` | `Chat` (`/view chat`) | Conversation stream, live SSE preview, approval diffs, and `Live Plan` side panel (`>= 100` columns). |
| `F2` | `Agents` (`/view agents`) | Active agent tree, synchronous subagents, and background `[bg]` worktree jobs. |
| `F3` | `Sprout` (`/view sprout`) | Live status and recent log lines for services defined in `sprout.toml`. |
| `F4` | `Plan & Diff` (`/view plan`) | Structured checklist (`plan_update`) and pending change summary. |
| `F5` | `Timeline` (`/view timeline`) | Tick history, `.onyxpack` milestones, and time-travel branches. |

### Essential Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Tab` | Cycle workspace mode: `BUILD` ↔ `PLAN` ↔ `EXPLORE`. |
| `Ctrl+K` | Open the Command Palette. |
| `/` (at prompt start) | Autocomplete slash commands. |
| `@` (in prompt) | Autocomplete workspace file paths to reference in context. |
| `y` / `n` | Approve or deny a pending mutating tool call (`WaitingApproval`). |
| `Ctrl+T` | Toggle `TimeFreeze` (freeze the turn loop before invoking the LLM). |
| `Alt+←` / `Alt+→` | Step backward or forward across the snapshot timeline. |
| `Ctrl+C` | Cancel the active turn or exit cleanly. |

### Most Useful Slash Commands

| Command | Description |
| --- | --- |
| `/mode [plan\|build\|explore]` | Show or switch the active workspace mode. |
| `/new [goal]` | Start a fresh conversation (optionally with a new root goal). |
| `/compact [instruction]` | Compact conversation memory with an optional directive; the `[session_summary]` uses the five-section checkpoint template (`goal`, `decisions`, `done`, `pending`, `files`). |
| `/undo` | Undo the latest mutation and restore the previous Git checkpoint. |
| `/rewind [tick]` | Rewind to a specific tick (also available interactively in `F5`). |
| `/fork [dir]` | Fork the session from the current tick into another snapshot directory. |
| `/profile [id]` · `/provider <p>` · `/model <m>` · `/effort <e>` | Switch LLM profile, provider, model, or effort mid-session. |
| `/services` · `/service <id>` | Inspect `sprout.toml` service statuses or logs. |
| `/spawn [--driver <id>] <goal>` · `/subagents` · `/merge <id>` · `/discard <id>` | Launch, inspect, 3-way merge, or discard async worktree subagents. |
| `/trust [add\|list\|check\|revoke]` | Manage Workspace Trust for the current directory. |
| `/cancel` / `/stop` | Cancel the active turn (add `--all` to also cancel child agents). |

---

## 4. Security: Modes, Workspace Trust, Permissions & Sandbox

### Workspace Modes (`Tab` or `/mode`)

| Mode | Read & AST Tools | Mutating Tools (`fs_write`, `fs_edit`, `fs_batch_edit`, `fs_delete`, `shell_exec`, `service_*`, `mcp__*`) |
| --- | --- | --- |
| `PLAN` | Allowed without prompt | Automatically blocked (ideal for safe architecture review and planning). |
| `EXPLORE` | Allowed without prompt | Automatically blocked (focused on deep codebase exploration). |
| `BUILD` | Allowed without prompt | Allowed with interactive approval (`WaitingApproval`) or `.onyx/config.toml` rules. |

### Workspace Trust & `.onyx/config.toml`

Before running untrusted project configurations or shell commands, openOnyx checks `~/.onyx/trusted_workspaces.toml`:

```sh
# Manage trusted workspaces from the CLI
openonyx trust add
openonyx trust list
openonyx trust check
openonyx trust revoke

# Or trust the current directory in memory for a single run
openonyx chat --trust-workspace
```

In `.onyx/config.toml`, you can configure fine-grained governance:

- `[permissions]`: `allow`, `ask`, and `deny` rules for tools and shell commands (for instance, allowing `cargo test` while denying destructive commands). Use `--ignore-deny` only if you intentionally want to bypass `deny` rules.
- `[impact]`: risk thresholds when modifying shared symbols.
- `[verify]`: verification commands to validate changes.
- **Read-Only Control Plane:** files inside `.onyx/` are protected from agent write tools so the agent cannot alter its own security policies.

### OS Sandbox

By default, `shell_exec` runs under `--sandbox workspace-write` and `--sandbox-net offline`:

- `--sandbox <off|workspace-write|strict-container>`
- `--sandbox-net <offline|localhost|unrestricted>`
- `--auto-approve`: skips interactive approvals in `BUILD` (`deny` rules still apply, and if the sandbox was `off`, it automatically upgrades to `workspace-write` + `offline`). On **Windows**, `workspace-write` does not isolate the filesystem at kernel level (badge `[SANDBOX:env+job (no-FS)]`): `openonyx` **refuses to start** on that combination unless you pass `--allow-unconfined-auto-approve` (explicitly accepting the risk) or use `--sandbox strict-container` with `docker`/`podman` in `PATH` (`openonyx doctor` tells you).

---

## 5. Time-Travel, Snapshots & `TimeFreeze` Debugger

openOnyx tracks execution as a deterministic graph paired with Git checkpoints and `ONYXTR2` transcripts.

### Inspecting, Rewinding & Replaying from the CLI

```sh
# List stored milestones in a vault session directory
openonyx inspect .onyx/vault/20261125-100000_gpt-4o --list

# Preview orphaned effects and Git rollback without modifying disk
openonyx rewind .onyx/vault/20261125-100000_gpt-4o 12 --dry-run

# Rewind to tick 12 and open the TUI in a safe sibling fork (keeps original intact)
openonyx rewind .onyx/vault/20261125-100000_gpt-4o 12 --interactive --fork-dir my-fork

# Resume the latest milestone from a vault session
openonyx chat --resume 20261125-100000_gpt-4o

# Deterministically replay a recorded transcript with 0 real LLM calls
openonyx replay .onyx/vault/20261125-100000_gpt-4o/session.tr --snapshot-dir replay_check
```

> To truncate the source snapshot store in place instead of creating a sibling fork, pass `--truncate-future` explicitly.

### Live Temporal Debugging (`TimeFreeze`)

Press **`Ctrl+T`** (or type `/time`) to freeze the session. While frozen, no LLM calls are made and you can inspect or steer state deterministically with zero token cost:

| Command | Action |
| --- | --- |
| `! <command>` | Run a sealed shell command and record its output into the trace. |
| `/read <path> [start..end]` | Read specific 1-based line ranges deterministically into memory. |
| `/inject <text>` | Inject a verified user message without triggering an LLM turn. |
| `/step [n]` | Advance `n` deterministic ticks with 0 LLM calls (`1..=64`). |
| `/step-llm` | Authorize exactly one LLM turn and remain frozen afterward. |
| `/go` (or `/unfreeze`) | Unfreeze the session and resume normal execution. |
| `/graph inspect [agent\|mem\|ws]` | Inspect internal graph nodes and state. |
| `/graph drop-mem <seq\|a..b>` | Remove memory entries by `mem_seq` range. |
| `/graph edit-mem <seq> <text>` | Rewrite a memory entry's text before the next LLM turn. |
| `/graph set-goal <text>` | Update the root agent's goal on the fly. |

---

## 6. Subagents, Scent, Sprout, MCP & Web UI

### Subagents in Isolated Git Worktrees

- **Synchronous (`spawn_agent`):** delegates a scoped subtask to a child agent; with `isolated: true`, the child operates inside its own Git worktree (`onyx/sub/agent-*`), keeping the root working tree untouched until merged.
- **Asynchronous (`/spawn` or `spawn_subagent`):** launches background jobs on `onyx/sub/<job_id>` branches (default limit `--max-subagents 3` or `ONYX_MAX_SUBAGENTS`). Check status with `/subagents`, apply a 3-way merge without moving `HEAD` via `/merge <job_id>`, or clean up with `/discard <job_id>`.
- **External Drivers (`[[external_drivers]]`):** delegate an isolated worktree job to an external CLI harness (such as `--driver opencode`) configured in `.onyx/config.toml` under strict environment and worktree isolation.

### Semantic AST Navigation with Scent 2.0

To save tokens on large codebases, openOnyx uses AST-powered navigation (`Rust`, `Python`, `Java`, `TypeScript`, `JavaScript`, `Go`, and `C/C++`) backed by `.onyx/scent.idx`:

1. `scent_outline`: compact `@TOON v1` symbol signatures and 1-based line ranges.
2. `scent_impact` and `scent_references`: call-impact diffusion and cross-reference resolution before refactoring.
3. Bounded `fs_read` (`start_line`/`end_line`) to read only the relevant slice.

### Local Service & Container Orchestration (`sprout.toml`)

Define local processes and containers in `sprout.toml` (at the workspace root; format and examples in [manual chapter 05](docs/manual/05-tools-scent-sprout-and-skills.md)) with `depends_on` ordering and real readiness probes (`ready_port`, `ready_log`, `ready_cmd`). Monitor them in `F3 Sprout`, via `/services` and `/service <id>`, or through `service_start`, `service_stop`, `service_status`, `service_logs`, and `service_exec`.

### MCP Servers (`[mcp.servers.<name>]`)

Configure external Model Context Protocol servers under `[mcp.servers.<name>]` in `.onyx/config.toml`. On startup, openOnyx discovers their tools dynamically as `mcp__<server>__<tool>`, gating them behind approvals in `BUILD` and blocking them in `PLAN`/`EXPLORE`.

### Headless Automation (`run`), Benchmarking (`bench`) & Web PWA (`serve`)

- **Headless CI / scripts (`run`):**
  ```sh
  openonyx run "Run onyx-core tests and fix any failure" --auto-approve --auto-save
  ```
- **Multi-model benchmarking from an identical snapshot (`bench`):**
  ```sh
  openonyx bench --snapshot-dir .onyx/vault/<session> --tick 12 \
    --models "gemini:gemini-2.5-pro,openai:gpt-4o,replay:base=run.tr" \
    --verify "cargo test --workspace" --out bench_report.json --auto-approve
  ```
- **Web UI & HTTP/SSE server (`serve`):**
  ```sh
  # Loopback only (auto-generates an API key if omitted)
  openonyx serve

  # Network-exposed or behind a TLS reverse proxy (requires --api-key >= 16 chars)
  openonyx serve --bind 0.0.0.0:8787 --api-key "secure-api-key-at-least-16-chars" --behind-tls
  ```

---

## 7. Diagnostics & Troubleshooting

| Symptom | Recommended Fix |
| --- | --- |
| Unsure about missing API keys, Git, or vault artifacts | Run `openonyx doctor` (supports `--workspace`, `--snapshot-dir`, and `--transcript`). |
| Provider hangs during SSE streaming | Tune `--llm-timeout-connect` (default `30s`) and `--llm-timeout-read` (default `120s`), or `ONYX_LLM_TIMEOUT_CONNECT_SECS` / `ONYX_LLM_TIMEOUT_READ_SECS`. |
| A command fails because sandbox networking is disabled | Pass `--sandbox-net localhost` (for local services) or `--sandbox-net unrestricted` when required. |
| Too many approval prompts | Switch between `PLAN` and `BUILD`, add `allow` rules in `.onyx/config.toml`, or use `--auto-approve` in controlled environments. |
| Need to roll back an unwanted change | Run `/undo` inside the TUI, or preview with `openonyx rewind <dir> <tick> --dry-run` and reopen with `--interactive --fork-dir <new>`. |

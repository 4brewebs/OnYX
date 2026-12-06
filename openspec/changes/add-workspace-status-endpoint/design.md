# Design: add-workspace-status-endpoint

## Context

See proposal.md. Ground truth at add4345 (`SDD-workspace-panel.md` v3 §3): pure-`std` server (`open-onyx/src/web.rs:1-12`); `WebHub` holds `workspace_root: Option<PathBuf>` and `policy: Option<WorkspacePolicy>` (`:654-655`); `HubState` + `state_cv` (`:553-566`); authenticated `match (method, path)` at `:2739`; POST CSRF guard (Fetch Metadata, then `Origin` FIX-94, then JSON content type FIX-42) at `:2536-2598`; `check_auth` `:3707`; `parse_query_param` `:3800`; `write_json_error` `:3835`; `hardening_headers` `:3856-3885` (`Cache-Control: no-store`); `fill_os_random` `:366` / `:393`. Policy helpers: `is_secret_like_rel_path` (`onyx-workspace/src/policy.rs:735`), `evaluate_permission` (`:1113`), `is_ignored` (`:1213`); `resolve_existing` (`:1238`) **allows** in-root symlinks, so it is not reused. Evidence [E] for the git commands: `/workspace/lince-eval/workspace-panel-evidence/git-experiments.{sh,out}` (git 2.47.3).

## Goals / Non-Goals

**Goals:** exact contract of SDD §5.1.1; zero git in request threads; one panel git process at a time. **Non-Goals:** triggers other than Initial/Fresh (next change), diff, SSE, tick view.

## Decisions

### Rust contract (names binding; private helpers free) — SDD U1/U2

```rust
// open-onyx/src/workspace_view.rs
pub struct GitRunner { root: PathBuf /* + timeout/caps */ }
impl GitRunner { pub fn run(&self, args: &[&str]) -> Result<GitOutput, GitFailure>; }
pub enum GitFailure { Missing, Timeout, OutputCap, Exit { code: i32, stderr: String } }
pub enum WsView { Live, Tick { tick: u64, resolved_tick: u64, approx: bool, base: String, tree: String } }
pub struct WsFile { pub path: String, pub status: WsStatus, pub kind: WsKind, pub size: Option<u64>, pub added: Option<u64>, pub removed: Option<u64> }
pub enum WsStatus { Added, Modified, Deleted, TypeChanged }
pub enum WsKind { Text, Binary, Symlink, TooLarge }
pub struct StatusResult { pub available: bool, pub reason: Option<&'static str>, pub base: &'static str, pub head_oid: Option<String>, pub files: Vec<WsFile>, pub total: u64, pub truncated: bool, pub hidden: u64, pub digest: [u8; 32] }
pub fn compute_status(runner: &GitRunner, policy: Option<&WorkspacePolicy>, view: &WsView) -> StatusResult;

pub enum WsCause { Initial, Tool, Tick, Rewind, Fresh }   // Tool/Tick/Rewind wired by add-workspace-refresh-triggers
pub struct WorkspaceWatch { /* Mutex<WatchState>, Condvar, git Mutex<()> shared with handlers */ }
impl WorkspaceWatch {
    pub fn trigger(&self, cause: WsCause, session_tick: u64); // never blocks on I/O
    pub fn current(&self) -> Option<Arc<LiveSnapshot>>;     // boot, rev, StatusResult, response JSON
    pub fn fresh(&self, wait: Duration) -> Option<Arc<LiveSnapshot>>;
}
```

The watcher's compute function is injectable (`Box<dyn Fn(&WsView) -> StatusResult + Send>`) and the clock too (`Fn() -> Instant`), so unit tests count calls without git.

### Live algorithm (watcher thread; SDD §5.1.2), `current_dir = workspace_root`

1. `git rev-parse --is-inside-work-tree` — spawn error → `git_missing`; output ≠ `true` → `not_git`.
2. `git rev-parse --verify --quiet HEAD^{commit}` — ok → base `HEAD`; else base `empty-tree`, id from `git hash-object -t tree --stdin` with empty stdin (never hard-coded: SHA-256 repos differ).
3. `git diff --raw --numstat -z --no-renames --no-ext-diff --no-textconv --relative <base> --` (may be split into `--name-status` + `--numstat` if parsing proves fragile; output contract unchanged). `--relative` fixes the subdirectory case (R-1).
4. `git ls-files --others --exclude-standard -z --`.
5. Per candidate: visibility filters, `lstat`, classify; untracked text → bounded line count.
6. Sort byte-wise, truncate to `MAX_WS_FILES`, digest, build JSON.

### Field rules (SDD §5.1.1)

- `fp` (live) = first 16 hex of `blake3(status | kind | size | mtime_ns | added | removed)` (`mtime_ns` from `lstat`; for `deleted`, status and counts only).
- Digest = blake3 over `(available, reason, base, head oid, hidden, truncated, total, and per file: path, status, kind, added, removed, lstat size, lstat mtime ns)`. Changed digest → `rev += 1`.
- `size`: `lstat` size, `null` for `deleted`. `added`/`removed`: numstat; untracked counted from the confined read; `null` for `binary`/`symlink`/`too_large`.
- Binary: numstat `-\t-`; untracked: NUL byte or invalid UTF-8 in the first 8 KiB.

### Confinement (SDD §5.5)

`symlink_metadata` of every component under root before reading; any symlink component → not read (`kind:"symlink"`); `file_type().is_file()` only; read ≤ `MAX_WS_FILE_BYTES`. Hidden = `is_secret_like_rel_path`, `policy.is_ignored(root.join(p))`, `evaluate_permission("fs_read", {"path":p}) == Deny`, non-UTF-8.

### Hardened runner (SDD §5.6)

`Command::new("git")`, `env_clear()`, then `PATH`, `HOME` (copied), `LANG=C`, `LC_ALL=C`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` (Windows `NUL` [S]), `GIT_PAGER=cat`, `GIT_NO_LAZY_FETCH=1`. Global args `-c core.fsmonitor=false -c core.untrackedCache=false -c diff.external= -c color.ui=false`. `stdin` null. Paths after `--`. Timeout `WS_GIT_TIMEOUT_MS` via reader threads + `try_wait` every 10 ms; stdout cap `WS_GIT_MAX_OUTPUT`, stderr cap 16 KiB → kill → `git_error`.

### Constants (SDD §5.8, `const` in `workspace_view.rs`)

`MAX_WS_FILES = 2000`, `MAX_WS_FILE_BYTES = 256 * 1024`, `MAX_WS_DIFF_BYTES = 64 * 1024`, `MAX_WS_DIFF_LINES = 2000`, `MAX_WS_LINE_CHARS = 2000`, `WS_GIT_TIMEOUT_MS = 5000`, `WS_GIT_MAX_OUTPUT = 1024 * 1024`, `WS_FRESH_WAIT_MS = 6000`, `WS_TICK_MIN_INTERVAL_MS = 1000`, `WS_HISTORY_CAP = 128`, `WS_TICK_CACHE = 8`, `WS_REDACTION_MARK = "██ redacted"`.

### Fetch Metadata guard (SDD §5.7, D-6)

After `check_auth` succeeds and before the `match`, only when `req.path.starts_with("/api/v1/workspace/")`. Extract a private fn from the POST guard (`web.rs:2536-2598`) used by both; the JSON content-type rule stays POST-only.

### Concurrency

One `Mutex<()>` for panel git, shared by the watcher and request handlers. The watcher blocks on it; request handlers (diff, tick view) use `try_lock` → 503. Thread name `onyx-ws-watch`; it exits when `hub.quit` is set; `Drop for WebDriver` and the shutdown watcher notify its `Condvar` (same pattern as `web.rs:1488-1503`).

## Risks / Trade-offs

- [Without automatic triggers the cached result goes stale] → acceptable for this change in isolation; `add-workspace-refresh-triggers` closes it. Clients may use `fresh=1`.
- [`HOME` needed by some git builds, `NUL` on Windows] [S] → settled by the Windows job of `release.yml`.
- [Very large repos > 5 s] → `git_error (timeout)`; documented limitation L-9.

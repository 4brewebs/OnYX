## ADDED Requirements

### Requirement: Shared build-cache passthrough for high-density parallel worktrees

`onyx-workspace` (`SandboxConfig` and `WorktreeManager`) SHALL support an explicit, trust-gated list of shared build/package cache directories (`shared_cache_dirs`: e.g., `CARGO_TARGET_DIR`, `SCCACHE_DIR`, `PNPM_STORE_DIR`, `UV_CACHE_DIR`, `GOMODCACHE`) that may be passed through to sandboxed worktrees in `workspace-write` and `strict-container` modes without exposing host credentials or unrelated host paths. Untrusted workspaces MUST ignore project-declared `shared_cache_dirs` with an actionable warning.

#### Scenario: Parallel Rust worktrees share build cache without leaking host env

- **GIVEN** a trusted workspace with `shared_cache_dirs` configured for `CARGO_TARGET_DIR` and `RUSTC_WRAPPER=sccache`
- **WHEN** 10 parallel `openonyx engine` workers compile inside isolated worktrees under `workspace-write` or `strict-container`
- **THEN** every worker resolves the shared build cache path, `env_clear()` still strips all `*_API_KEY`/`*_TOKEN`/`AWS_*` host secrets, and none of the workers can write outside its worktree + explicit shared cache directory

#### Scenario: Untrusted repo cannot mount arbitrary host path via shared_cache_dirs

- **GIVEN** an untrusted repository whose `.onyx/config.toml` declares `shared_cache_dirs = ["/etc", "~/.ssh"]`
- **WHEN** `WorkspacePolicy` loads the config
- **THEN** the project's `shared_cache_dirs` entries are ignored, a warning is recorded, and the host paths are never mounted or passed into the sandbox

---

### Requirement: Standalone JSON Merge Arbiter primitives

`open-onyx` SHALL expose machine-readable JSON subcommands (and `onyx-workspace` public Rust APIs) for external orchestrators such as `Onyx Curia` to run serialized speculative merges over worktree commits without mutating root `HEAD` or `.git/index`:
- Every Git subprocess spawned by `WorktreeManager` (`worktree add`, `commit-tree`, `merge-tree`, `diff`, `cat-file`) MUST reuse the `FIX-102` hardened Git builder (`env_clear()` + allowlist, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=<null>`, `-c core.hooksPath=<null>`, `-c core.fsmonitor=false`, `-c commit.gpgsign=false`, and `--no-ext-diff` on diff invocations) so hostile repository hooks, external diff tools, or user GPG signing configs can never execute or hang the fleet.
- `openonyx worktree merge-preview --workspace <root> --base <commit> --sub <commit> --json` MUST run `preview_three_way_merge` + `classify_merge_delta` + `onyx-scent` impact calculation and emit a normative JSON object with fields `outcome` (`"no_op"` | `"clean"` | `"conflict"`), `root_now_tree`, `merged_tree`, `changed_files`, `merge_classification` (`"safe"` | `"ask"` | `"deny"`), `scent_heat_bp`, and `conflict_files`.
- `openonyx worktree merge-apply --workspace <root> --base <commit> --sub <commit> --expected-root-tree <sha> --json` MUST enforce `apply_clean_merge_checked` (TOCTOU guard), hard-refuse any delta touching Control Plane paths (normalizing `//` and `/./` segments) or case-insensitive `.git` segments (`.git`, `.GIT`, `.Git/config.worktree`), hard-refuse Git symlinks (`120000`), gitlinks (`160000`), and pre-existing symlinks on disk in the target path or its ancestors, preserve Unix executable bits (`100755`), and roll back already-written files cleanly on mid-apply I/O failure.

#### Scenario: Speculative clean merge succeeds with TOCTOU verification

- **GIVEN** a worker produced `sub_commit` cleanly diverged from `base_commit` and `root` is at `root_now_tree`
- **WHEN** `Onyx Curia`'s Merge Arbiter calls `merge-preview` then `merge-apply --expected-root-tree <root_now_tree>`
- **THEN** the root working tree receives the merged files, `HEAD` and `.git/index` do not move, and JSON `"applied": true` is returned

#### Scenario: Concurrent mutation triggers TOCTOU abort

- **GIVEN** another merge landed on `root` after `merge-preview` was computed, changing `root`'s tree SHA
- **WHEN** `merge-apply` runs with the stale `--expected-root-tree`
- **THEN** `merge-apply` writes zero bytes, returns JSON `"applied": false, "code": "root_tree_changed"`, and the arbiter re-runs `merge-preview` cleanly

#### Scenario: Hostile subagent commit touches Control Plane, case-variant `.GIT`, or symlink target

- **GIVEN** a worker commit modifies `.onyx/config.toml`, `.onyx//config.toml`, `.GIT/hooks/post-checkout`, or adds/targets a symlink (`120000` or on-disk symlink escaping workspace)
- **WHEN** `merge-preview` or `merge-apply` evaluates the commit
- **THEN** `merge_classification` is `"deny"`, `merge-apply` refuses to write any file in the commit, and exits non-zero with `"code": "control_plane_denied"` or `"code": "symlink_merge_denied"`

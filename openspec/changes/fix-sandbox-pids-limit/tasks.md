# Tasks

## 1. Red tests first (Forja may land these)

- [ ] 1.1 Add `shell_exec_default_config_works_with_many_user_tasks` (deterministic: run the test body under `unshare --user --map-current-user`, create ≥ 1100 sleeping threads in the same namespace uid, then run `shell_exec "true"` with the default config in `off` and in `workspace-write`; `#[ignore = "BUG: FIX-100 …"]` until group 2 lands) in `onyx-workspace/tests/vps_audit.rs`; verify it fails today with `Cannot fork` / `Creating new namespace failed`.
- [ ] 1.2 Note in the test file that `hostile_tools::shell_timeout_kills_child_and_returns_quickly` and `vps_audit::workspace_write_sandbox_does_not_leak_web_or_provider_keys` are host-load-dependent reproductions of the same bug; verify with `cargo test -p onyx-workspace --test vps_audit -- --ignored`.

## 2. Limit values (pure)

- [ ] 2.1 Implement `job_task_limit` and `shared_task_limit` (design §5) and change `SandboxConfig::default` to use `job_task_limit(None, available_parallelism().ok())`; verify unit tests `job_limit_uses_32_per_core_with_1024_floor`, `job_limit_falls_back_to_1024_without_parallelism`, `explicit_max_pids_wins`, `shared_limit_is_uid_tasks_plus_margin_capped_at_hard`, `shared_margin_falls_back_to_2048`.

## 3. Mechanisms

- [ ] 3.1 Stop inheriting `RLIMIT_NPROC` into the bwrap process; apply it inside the namespace with `prlimit --nproc=N:N --`; keep `RLIMIT_AS` inherited; verify `bwrap_job_sees_max_pids_in_proc_self_limits` and `bwrap_job_hits_eagain_above_limit` (create N+50 threads).
- [ ] 3.2 Add cgroup v2 detection (writable own cgroup with `pids` controller) and the per-job cgroup with the shell wrapper; verify `cgroup_mechanism_selected_only_when_writable` against a temp directory standing in for the cgroup root, and `job_cgroup_removed_after_exit`.
- [ ] 3.3 Use the shared-counter fallback in `off`, Linux without bwrap and macOS; verify `off_mode_limit_is_uid_tasks_plus_margin` and that test 1.1 passes without `#[ignore]`.
- [ ] 3.4 Route Sprout (`sprout.rs:1444`, `:1516`, `:2103`) and `[verify]` through the same selection; verify `verify_command_runs_with_default_limits_on_busy_host` (same namespace technique as 1.1).
- [ ] 3.5 Update the FIX-39 test (`vps_audit.rs:113-120`) so it no longer needs `PIDS = 30_011` to dodge the bug, keeping its "limit is applied" assertion; verify it passes.

## 4. Doctor, badge, docs

- [ ] 4.1 Expose the active mechanism and print it in `openonyx doctor` (check line for `cgroup`/`userns`, warning for `uid+margin`/`none`) and in the sandbox badge; verify `doctor_reports_process_limit_mechanism`.
- [ ] 4.2 Update `docs/manual/03-modos-permisos-y-sandbox.md` and `03-modes-permissions-and-sandbox.md` (`:79`): unit = tasks (processes + threads), new default formula, mechanisms and their scope, the `off`-mode caveat; verify `mdbook build docs`.
- [ ] 4.3 Add a CHANGELOG `[Unreleased]` entry marked as a config-semantics change; verify the entry names FIX-100.

## 5. Verify

- [ ] 5.1 Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`; verify all pass on a host where the user owns more than 1000 tasks.

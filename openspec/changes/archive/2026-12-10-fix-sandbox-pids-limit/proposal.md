# Proposal: fix-sandbox-pids-limit (FIX-100)

**Owner:** Lince (server/sandbox). **Release:** 0.2.1. **Source:** `SDD-fixes.md` FIX-100 and §7.15 (decision approved by Lucas on 2026-12-06; `nproc` rule confirmed at 10:39 Europe/Madrid).

## Why

With the default config on Linux, `shell_exec`, `[verify]` commands and Sprout services fail with `sh: Cannot fork` or `bwrap: Creating new namespace failed` on any host where the user already owns more than 128 tasks. `max_pids = 128` is applied as `RLIMIT_NPROC`, which counts every task (processes and threads) of the real user, not of the job. Measured on the dev box: 13 of the 15 failures of `cargo test --workspace` are this bug, and even an isolated counter needs ~1000 because `cargo test --workspace` peaks at 223–255 tasks.

## What Changes

- `max_pids` is a limit on the **job's tasks (processes + threads)**, applied through the first available mechanism, in this order:
  1. cgroup v2 `pids.max` on a per-job child cgroup (only when the current cgroup is delegated and writable);
  2. `RLIMIT_NPROC` applied **inside a new user namespace** (counter starts near zero); with bwrap, set inside the namespace, never inherited from outside;
  3. last resort, shared counter: `RLIMIT_NPROC = min(hard, current tasks of the uid + margin)`.
- **New default:** `max_pids_job = max(1024, 32 × nproc)` with `nproc = std::thread::available_parallelism()`; when that call fails, `1024`. Mechanism 3 margin = `max(2048, 64 × nproc)`, or `2048` on failure. An explicit `max_pids` in `config.toml` wins for mechanisms 1 and 2.
- `openonyx doctor` and the sandbox badge state the active mechanism (`cgroup`, `userns`, `uid+margin`, `none`) and whether the limit is per job or per user.
- `strict-container` (`--pids-limit`) and Windows (job object) are unchanged.
- Docs: manual chapter 03 (ES/EN) stops showing `max_pids = 128` as the default and explains the unit and scope.
- **BREAKING (config semantics):** the default changes from 128 to `max(1024, 32 × nproc)`; an explicit value keeps working.

Out of scope: `max_memory_mb` (measured: 4096 MiB does not break node/npm/cargo here; unchanged), an `unshare` wrapper for `--sandbox off` (left open, see design), FIX-35.

## Capabilities

### New Capabilities

### Modified Capabilities
- `sandbox-process-limits`: default value, unit and mechanism of `max_pids` change.
- `cli-doctor`: reports the active process-limit mechanism.

## Impact

- Code: `onyx-workspace/src/sandbox.rs` (`SandboxConfig::default` `:324-325`, `apply_resource_limits` `:1947-1965`, bwrap runner `:1494-1549`, call sites `:1315`, `:1338`, `:1350`, `:1367`, `:1596`), `onyx-workspace/src/sprout.rs` (`:1444`, `:1516`, `:2103`, same limits), `open-onyx/src/ops.rs` (doctor), sandbox badge, `docs/manual/03-*.md:79`, tests `onyx-workspace/tests/vps_audit.rs:113-120` (`PIDS = 30_011` workaround).
- Dependencies: none. **Blocks:** every `add-workspace-*` change (D-10: the panel demo fails with `Cannot fork` until this lands) and the 0.2.1 tag.
- No new crates. No new `unsafe`: mechanism 1 is file writes under `/sys/fs/cgroup`; mechanism 2 uses `unshare`/`prlimit` (util-linux) or bwrap's own user namespace; mechanism 3 reuses the existing `pre_exec` + `setrlimit` path (existing `unsafe`, FIX-47 territory, not extended).

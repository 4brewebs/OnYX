# Design: fix-sandbox-pids-limit

## Context

See proposal.md (Why). Facts at add4345: `SandboxConfig::default` sets `max_pids: Some(128)` (`onyx-workspace/src/sandbox.rs:325`). `apply_resource_limits` (`:1947-1965`) registers a `pre_exec` that calls `rlimits::set_limit(RLIMIT_NPROC, pids)` (soft = `min(target, hard)`, `:1914-1938`). It is called for mode `off` (`:1315`), Linux without bwrap (`:1338`), macOS without sandbox-exec (`:1350`), the remaining path (`:1367`), the **bwrap runner** (`:1549`, comment `:1548`: the rlimits are inherited by the sandboxed shell) and the sandbox-exec runner (`:1596`). Sprout uses the same limits (`sprout.rs:1444`, `:1516`, `:2103`). `strict-container` uses `--pids-limit` (`:1431-1432`); Windows uses a job object (`:1791-1794`). The FIX-39 test avoids the defect with `PIDS = 30_011` (`onyx-workspace/tests/vps_audit.rs:113-120`).

Measurements (dev box, kernel 6.12, 8 cores; `/workspace/lince-eval/fix-100-evidence/`): `cargo test --workspace` 223–255 tasks, `cargo build -j32` 181, node/npm/git ≤ 13. Inside `unshare --user --map-current-user`, `RLIMIT_NPROC=L` allows L−1 tasks regardless of 600+ tasks outside; inside bwrap with `prlimit` applied inside, L−2. cgroup v2 exists but is not delegated (not writable) on this box.

## Goals / Non-Goals

**Goals:** `shell_exec "true"` succeeds with the default config on a busy host in every mode; the limit stays real where the counter is isolated; doctor and badge are honest about scope.

**Non-Goals:** changing `max_memory_mb`; `strict-container`/Windows; FIX-35 (accept loop under `TasksMax`).

## Decisions

1. **Mechanism ladder (DECIDED, architects; approved by Lucas 2026-12-06):** cgroup v2 `pids.max` > `RLIMIT_NPROC` inside a new userns > `RLIMIT_NPROC` = uid tasks + margin. Rejected: raising the number blindly (the symptom returns on the next busier host) and applying nothing.
2. **Values (DECIDED):** job mechanisms `max(1024, 32 × nproc)`; fallback margin `max(2048, 64 × nproc)`; `nproc = std::thread::available_parallelism().get()`; on error the floors (1024 / 2048) are the defaults (Lucas, 2026-12-06 10:39 Europe/Madrid). Explicit `max_pids` wins for 1 and 2. Rationale: max legitimate peak 255 → ×4; `cargo build` grows ≈ 6 tasks per job, `32 × nproc` ≈ 5× that.
3. **Where:** `workspace-write` + bwrap → 1 if writable, else 2. `off`, Linux without bwrap, macOS → 3 plus a doctor warning. `strict-container` and Windows unchanged.
4. **No new `unsafe`:**
   - Mechanism 2 with bwrap: prefix the inner command with `prlimit --nproc=N:N --` (util-linux, visible through `--ro-bind / /`) and **stop** calling `apply_resource_limits` for `RLIMIT_NPROC` on the bwrap process (keep `RLIMIT_AS`). If `prlimit` is not found, run without a task limit and report `none` in doctor. `ulimit -u` is not an option (`/bin/sh` is dash).
   - Mechanism 1: create `<own cgroup>/onyx-job-<id>`, write `pids.max`, and enter it from the child via the shell wrapper `sh -c 'echo $$ > "$1/cgroup.procs" && shift && exec "$@"' sh <cgdir> <cmd…>`, never from `pre_exec`. Remove the job cgroup after the job exits. Detect writability once per process (cache the result).
   - Mechanism 3 keeps the existing `pre_exec` + `setrlimit` code path with a new value; it counts uid tasks by scanning `/proc/*/status` (`Uid:` and `Threads:`) at spawn time (~1.7 ms with ~750 tasks).
5. A **pure function** computes the value: `fn job_task_limit(explicit: Option<u32>, nproc: Option<NonZeroUsize>) -> u32` and `fn shared_task_limit(uid_tasks: u64, hard: u64, nproc: Option<NonZeroUsize>) -> u64`, unit-tested with tables.
6. A `ProcessLimitMechanism { Cgroup, Userns, UidMargin, None }` value is exposed for doctor and the badge.

## Risks / Trade-offs

- [Mechanism 3 is a user limit, not a job limit] → doctor/badge say so; docs explain it; it only stops fork bombs.
- [Race between counting and setting in mechanism 3] → margin ≥ 2048 absorbs the measured ±130/+400 baseline noise.
- [`prlimit` missing in minimal images] → limit off with a doctor line; no failure.
- [cgroup delegation untested here] → mechanism 1 only verified by unit tests with a fake cgroup root path; real delegation must be checked on a systemd VPS (`Delegate=yes`).
- [Not verified] macOS, Windows, systemd VPS, `npm ci` with install scripts, big-repo `git gc`.

## Open Questions

- An `unshare --user --map-current-user prlimit …` wrapper for `off` mode would give a per-job limit there too; it changes the uid view and `setuid` inside the job. Effects not evaluated; **not** part of this change (can be a follow-up FIX-104+).

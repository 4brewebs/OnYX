# 07. Workspace "On disk" in the Web PWA

> 🇪🇸 **[Leer este capítulo en Español](07-espacio-de-trabajo-en-disco.md)**

When you run **`openonyx serve`**, the embedded PWA provides a read-only **Workspace · On disk** view so you can inspect every file the agent created, modified, or deleted against Git without leaving the browser and without running repository-controlled programs.

---

## 1. Three coordinated surfaces (ADE-style)

The **On disk** view combines three lightweight surfaces powered by `/workspace-panel.js` (vanilla JS, zero `innerHTML`, under the same strict CSP + Trusted Types policy as `/`):

1. **Inline chat blocks (`#ws-current-slot` and `.tick-disk`)**:
   - One live `<details class="ws-block ws-current">` in a fixed slot between the message history and the live activity card.
   - Historical `<details class="ws-block tick-disk">` blocks anchored after the matching transcript entry (`anchor_tick`) whenever the server reports entries in `history[]`.
   - Always **collapsed by default**: closed blocks issue zero HTTP requests; opening fetches lazily and closing destroys the body and all diff nodes from the DOM.
2. **ADE-style sidebar panel (`#panel-workspace`, `On disk`)**:
   - Lives inside the collapsible sidebar (and mobile `<dialog>` drawer under `60rem`), right below **Live Plan**, persisted in `onyx.ui.v1` (closed by default).
   - Its header badge (`Clean`, `4 files (+18 −3)`, `Unavailable`) updates live from `event: workspace` without extra HTTP calls.
   - When both the sidebar/drawer and the panel are open, changed files are grouped into two collapsible Git sections:
     - **`Tracked`**: files tracked or staged in Git, using non-colour-alone cues (letter + tone + section + `aria-label`):
       - **Green** (`A` / `M` / `D` *staged*): added or staged in the index (`git add`).
       - **Red** (`M` / `D` / `T` *unstaged*): tracked modifications, deletions, or type changes not yet staged.
     - **`Untracked`**: new untracked files rendered in **neutral / white** (`U`).
   - Inside each section, files appear in a **real nested folder tree from the workspace root** (showing only touched files) with VS Code / Zed-style *compact folders* (single-child directory chains collapse to `open-onyx/src`; branching directories nest cleanly), pure-CSS folder boxes, and vertical indent guides. Each leaf is a single-line button showing only the filename and `+N −M` counts.
3. **Modal diff inspector (`#ws-diff-dialog`)**:
   - Clicking any leaf file in the sidebar tree — or the **Inspect** button in an inline chat diff — opens a wide native `<dialog closedby="any">` showing the Git state badge, filename, full workspace-relative path, counts, **`← Prev` / `Next →`** navigation (in visual tree order), and a spacious scrollable diff.
   - Closing (`✕`, `Esc`, or backdrop click) aborts in-flight requests, empties its DOM body, and restores focus to the triggering control.

> [!NOTE]
> **Subagent views** (`focused.is_root === false`) hide both inline workspace blocks and the sidebar **On disk** panel, because subagents operate in isolated worktrees while this view reflects the root workspace on disk.

---

## 2. HTTP endpoints and SSE event

All routes inherit `openonyx serve` authentication (`HttpOnly` session cookie or `Authorization: Bearer`) and enforce the Fetch Metadata / `Origin` CSRF guard (cross-site cookie requests are rejected with `403`).

| Resource | Description |
| --- | --- |
| `GET /api/v1/workspace/status` | Returns the cached live status (`schema: "onyx.web.workspace.v1"`, `boot`, `rev`, `view`, `view_id`, `available`, `reason`, `base`, `files[]`, `total`, `truncated`, `hidden`, `limits`). Never includes file contents or diff text. |
| `GET /api/v1/workspace/status?fresh=1` | Triggers an immediate recompute (waits up to `6 s`; returns the latest cached snapshot on timeout). |
| `GET /api/v1/workspace/status?tick=N` | Reconstructs the approximate past-tick view at tick `N` from the first recorded checkpoint with `tick > N` (`view.kind: "tick"`, `resolved_tick`, `approx`, `source: "checkpoint"`, 8-entry LRU cache, `size: null`). Returns the live view when `N >= present` with no later checkpoint, `no_checkpoint` in the past without one, `tick_unavailable` without a time debugger, and `400 bad_tick` for non-unsigned values. |
| `GET /api/v1/workspace/diff?path=P&rev=R` | Returns the unified diff for one changed file in revision `R` (`diff` starts at the first `@@`, with `diff --git`/`index`/`---`/`+++` headers stripped), plus `redacted` and `truncated` flags. Answers `400` on invalid params, `404` when not in the changeset, `409` when `rev` is stale, and `503` (`Retry-After: 1`) when the panel's git lock is busy. Passing `&tick=N` (instead of `rev`) serves the historical checkpoint diff for tick `N`. |
| `event: workspace` (on `/api/v1/events`) | SSE event carrying no paths or contents (`boot`, `rev`, `available`, `reason`, `summary`, `history[]` with `anchor_tick`). Emitted on connect, after root writing tool calls, after `/rewind` / `/undo`, and rate-limited to at most once per second on tick changes. **Zero polling** (`setInterval`). |
| `GET /api/v1/state` (`last_run`) | Additive `last_run` field on `onyx.web.state.v1` (`null` or `{ run_id, source, is_test, state, command, exit_code, tick, excerpt }`), derived purely from root-agent memory: `[verify: PASS|FAIL|BLOCKED]` markers, `shell_exec` matching trusted `[[verify.rules]]`, or generic last `shell_exec` (`is_test: false`) when no trusted rule exists. Automatically follows `/rewind` and frozen *TimeFreeze* scrubbing with 0 I/O and scrubs secrets in `excerpt` as `██ redacted`. |
| `GET /workspace-panel.js` | Public embedded static asset (`application/javascript; charset=utf-8`), loaded via static `<script defer>` before `/app.js`. |

Each `files[]` item contains: `path`, `status` (`added` | `modified` | `deleted` | `type_changed`), `kind` (`text` | `binary` | `symlink` | `too_large`), `size`, `added`, `removed`, `fp` (16-hex `blake3` fingerprint), `untracked` (`bool`), and `staged` (`bool`).

---

## 3. Security, redaction, and limits

- **Hardened read-only git**: panel git commands run with `env_clear()`, `GIT_OPTIONAL_LOCKS=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` (`NUL` on Windows), and `-c core.fsmonitor=false -c core.untrackedCache=false -c diff.external= -c color.ui=false`. Repository hooks/filters never execute and `.git/index` is never modified.
- **Hidden sensitive paths**: secret-like paths (`.env*`, private keys, etc.), policy-ignored paths, `fs_read`-denied paths, and non-UTF-8 paths are omitted from `files[]` and counted only in `hidden`.
- **Server-side secret redaction**: every diff line is scrubbed on the server via `scrub_secrets`. Detected secrets become `██ redacted` (`redacted: true`), rendered with the plain-text banner `Secrets redacted in this view` and `<span class="ws-redacted" aria-label="redacted">`.
- **Safe non-regular handling**: symlinks are reported as `symlink` without reading their target; FIFOs/sockets are never opened.
- **Large files**: **untracked** files above `256 KiB` are classified `too_large` without full disk reads. **Tracked** modified text files above `256 KiB` still report real `numstat` counts and bounded `git diff` hunks.

| Constant | Value |
| --- | --- |
| `MAX_WS_FILES` | `2000` listed files per status |
| `MAX_WS_FILE_BYTES` | `256 KiB` (untracked read cap) |
| `MAX_WS_DIFF_BYTES` | `64 KiB` per diff |
| `MAX_WS_DIFF_LINES` | `2000` lines per diff |
| `MAX_WS_LINE_CHARS` | `2000` chars per line (cut with `… (line truncated)`) |
| `WS_GIT_TIMEOUT_MS` | `5000 ms` per panel `git` process |
| `WS_FRESH_WAIT_MS` | `6000 ms` max wait for `?fresh=1` |
| `WS_HISTORY_CAP` | `128` in-memory history entries |
| Client diff LRU cache | `16` diffs (cleared on `boot` or agent switch) |

---

## 4. Known limitations and planned work

- **No filesystem watcher (L-1)**: external edits outside the agent show up on the next session tick or when you click **Refresh** (`?fresh=1`); an idle session does not tick.
- **Long commands and external services (L-2, L-3)**: changes from a long `shell_exec` appear when it finishes; Sprout service writes appear on the next tick or **Refresh**.
- **`HEAD` base (L-4)**: committing inside the repo empties the diff against `HEAD`. *(A `base=session` comparison is planned for a future release.)*
- **In-memory history (L-7)**: `history[]` lives in RAM inside `openonyx serve`; restarting generates a new `boot` and resets block history.
- **Git timeout (L-9)**: a `git` call exceeding `5 s` is killed and the view reports `available: false` (`git_error`).
- **Browser find (L-11)**: `Ctrl+F` searches only open blocks and open diffs (closed blocks keep no body in the DOM).
- **Planned (not yet merged on `develop`)**: `base=session` comparison.

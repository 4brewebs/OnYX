# 07. Workspace "On disk", Glass-Box Graph & LLM Setup (Web PWA)

> 🇪🇸 **[Leer este capítulo en Español](07-espacio-de-trabajo-en-disco.md)**

When you run **`openonyx serve`**, the embedded PWA provides three surfaces built for full visibility and zero credential leaks:

1. **Workspace · On disk**: a read-only view to inspect every file the agent created, modified, or deleted against Git without leaving the browser and without running repository-controlled programs.
2. **Glass-Box Graph (`/graph`)**: an isolated, deterministic visual observer of the live and historical agent EAV graph with **Lanes** (default), **List**, and **Classic** modes.
3. **Centralized LLM Setup Manager (`/llm` and `#llm-modal`)**: zero-config startup (`unconfigured`, with no implicit Gemini fallback) and session configuration with RAM-only keys.

---

## 1. Workspace · On disk: three coordinated surfaces (ADE-style)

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

## 2. Workspace HTTP endpoints and SSE event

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

## 3. Security, redaction, and constants

- **Hardened read-only git**: panel git commands run with `env_clear()`, `GIT_OPTIONAL_LOCKS=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` (`NUL` on Windows), `GIT_LITERAL_PATHSPECS=1` and `-c core.fsmonitor=false -c core.untrackedCache=false -c color.ui=false`; every `diff` invocation also adds `--no-ext-diff --no-textconv`. Requested paths reject pathspec-magic prefixes (`:`, `!`, `^`), globs and control characters. Repository hooks/filters never execute and `.git/index` is never modified. If `git` is missing from `PATH`, `openonyx doctor` warns `Workspace panel needs git`.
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
| Server past-tick LRU cache | `8` views (`WS_TICK_CACHE`) |

---

## 4. Known limitations of Workspace · On disk (L-1 through L-12)

- **L-1 — No filesystem watcher**: external edits outside the agent show up on the next session tick or when you click **Refresh** (`?fresh=1`); an idle session does not tick.
- **L-2 — Long `shell_exec` commands**: changes from a long-running `shell_exec` appear when the command finishes.
- **L-3 — Sprout services**: writes from Sprout-managed services appear on the next tick or on **Refresh**.
- **L-4 — `HEAD` base and agent commits**: committing inside the repo (`git commit`) empties the diff against `HEAD`. *(`base=session` is planned for `0.2.2`.)*
- **L-5 — Approximate past ticks**: historical `?tick=N` views reconstruct state from the first recorded checkpoint with `tick > N`; if non-file effects (such as `shell_exec`) ran in between, the response flags `approx: true`.
- **L-6 — Unreferenced checkpoints**: Git tree checkpoints carry no Git ref (`refs/*`), so `git gc` may prune older unreferenced trees.
- **L-7 — In-memory block history**: `history[]` lives only in RAM inside `openonyx serve`; restarting generates a new `boot` and clears block history.
- **L-8 — `/compact` and `last_run`**: running `/compact` may drop root-agent memory entries used to derive `last_run`.
- **L-9 — Git timeout (> 5 s)**: if a panel `git` call exceeds `5 s`, it is killed and the view reports `available: false` (`reason: "git_error"`).
- **L-10 — Redacted secrets**: any secret detected in diffs or `last_run.excerpt` is replaced server-side with `██ redacted`.
- **L-11 — Browser find (`Ctrl+F`)**: `Ctrl+F` only searches inside currently open blocks and diffs (closed blocks keep no body in the DOM).
- **L-12 — Announcement delay**: live status announcements (`aria-live` / announce queue) can lag by up to ~`1.2 s` due to debouncing and coalescing.

---

## 5. Glass-Box Graph viewer (`/graph`)

The **Glass-Box Graph** viewer is an isolated, read-only PWA surface for inspecting the live and historical agent EAV graph, opened from **`Graph ↗`** in the top bar. Its embedded assets (`/graph.html`, `/graph.css`, `/graph-layout.js`, `/graph-classic.js`, `/graph.js`) run under the same strict CSP + Trusted Types policy with zero cross-imports with the chat PWA.

> [!NOTE]
> This section documents the **`/graph` web viewer** in `open-onyx`. For the internal `WorldGraph` soul architecture (`onyx-soul`), see [`docs/world-graph.md`](https://github.com/4brewebs/OnYX/blob/main/docs/world-graph.md).

### 5.1 Three view modes and semantic zoom

The toolbar exposes a three-mode switcher mounting exclusively into `#gb-stage` (persisted in `onyx.ui.v1` under `graphView`):

1. **`Lanes` (default)**: a 2D DAW-style `role="grid"` timeline (**zero `<svg>`** inside `#gb-grid`) with rows per `(lane, agent)` ordered root first, a compressed ordinal tick axis with gap/milestone/`now` markers, run grouping (`K = 5` uniform consecutive calls/`say` collapsed into stacked-tab cells, breaking on attention states and milestones), and a collapsible 4-category **Concept Shelf** with a single active filter.
   - **Three-level semantic zoom** (`onyx.graph.v1.zoom`): `Z1` (`3.25rem`, overview), `Z2` (`7.5rem`, default), and `Z3` (`12rem`, detailed), controlled via zoom buttons, `Ctrl`/`Cmd`+wheel, or 2-pointer pinch while preserving the horizontal scroll anchor.
   - **Live render budget**: on large frames (up to 2,000 concepts / 660 columns), Lanes mounts a horizontal render window keeping live DOM nodes `<= 2500`, while preserving true `aria-colcount` / `aria-colindex` and window-aware `End` / `Ctrl+Home` keyboard jumps.
2. **`List`**: a native chronological `<section>` / `<ol>` view with a `±80` row render window suited for linear reading and screen readers.
3. **`Classic`**: the 3-column SVG diagram (Workspace·Files / Agents / Memory + Tools) served from `/graph-classic.js`, with pointer pan/zoom and directed Bézier edges.

### 5.2 Shared Inspector, neighbors, and Time-Travel

- **Signature-gated shared Inspector**: selecting any node in Lanes, List, or Classic opens the shared Inspector (`22rem` desktop aside `>= 48rem`; `<dialog id="gb-insp-sheet">` on mobile), issuing abortable parallel `GET /api/v1/graph/concept/{id}` (and paired Call/Result) fetches, performing 0 DOM mutations across unchanged SSE frames, and showing an honest stale-selection notice if the node is absent from the current frame.
- **Neighbors (`#gb-neighbors`)**: lists distance-1 relations capped at 8 items with `"Show N more"` expansion and cross-view jumps.
- **Time-Travel scrubber & sealed mutations**: vault milestones (`GET /api/v1/graph/milestones` and `event: milestones`) let you inspect any historical tick via `GET /api/v1/graph/tick/{n}` in a temporary graph (0 live-host mutations). **`Rewind`** and **`Fork`** always require confirmation via native `<dialog id="gb-confirm">` and go through `POST /api/v1/command` (`/rewind N` and `/fork onyx-graph-tN`).

### 5.3 Additive topology fields and hardened SSE stream

Under `onyx.graph.topology.v1`, every `GraphNodeSummary` preserves all legacy fields (`kind`, `lane`, `label`, `state`, `badges`, `edges`) and adds:

- On memory nodes: `mem_kind` (`call` | `observe` | `say` | `denied` | `tool_error` | `user` | `system` | `other`), `mem_seq`, `mem_tick`, `mem_tool` (first scrubbed token `<= 64` chars on `call`), and `mem_agent` (`agent.has_memory` owner).
- On agent nodes: `is_root` (`bool`).

The `GET /api/v1/graph/events` SSE stream:
- Emits `retry: 3000` once at stream start and strictly stays within the `{topology, ping, milestones}` event allowlist.
- Enforces an RAII cap of **4 concurrent `/graph` tabs**: the 5th receives `429 Too Many Requests` with `Retry-After: 3` and JSON `{"error":"too_many_subscribers","message":...,"retry_after":3}`.
- Uses a `45 s` one-shot client liveness timer (**0 `setInterval`**), jittered exponential reconnect backoff (`1..30 s ±20%`), a 401 auth probe, a 3-fast-fail tab cap, and `requestAnimationFrame` burst coalescing.

### 5.4 Known limitations of Glass-Box Graph (L-11, L-13, L-14)

- **L-11 — `Ctrl+F` searches mounted items only**: in Lanes and List, `Ctrl+F` only matches rows/cells currently inside the active render window and expanded runs.
- **L-13 — Identical-frame skip (R-G6 caveat)**: `publish_live_graph` skips byte-identical frames at the same tick without bumping `version` or waking SSE subscribers.
- **L-14 — Up to 15 s delay for `event: milestones`**: while the graph is idle with no new ticks, vault milestone changes are detected on the SSE stream's periodic `ping` cadence, which can take up to **15 s**.

---

## 6. Centralized LLM Setup Manager (TUI & Web PWA)

Both `openonyx serve` and `openonyx chat` can launch **with no provider, profile, or API key configured** (there is no implicit Gemini default; headless `run` and `bench` still require a resolved LLM target):

- **`unconfigured` startup state**: until configured, turns return an actionable notice with **0 sockets and 0 network traffic**. In the PWA, `#llm-unconfigured-banner` appears and `#llm-modal` opens once automatically; in the TUI, the local `/llm` overlay opens automatically (also reachable via `/llm`, `/setup`, or `"LLM setup (/llm)"` in `Ctrl+K`).
- **Out-of-band session configuration**: the PWA submits changes to `POST /api/v1/llm/config` (authenticated and CSRF-guarded, completely outside `POST /api/v1/command`) with actions `configure`, `select_profile`, `save_profile`, `delete_profile`, and read-only `list_models`. Provider and key settings never enter ticks, snapshots, or `ONYXTR2` transcripts. `GET /api/v1/state` exposes `llm_presets` and the non-secret `llm_remembered` target for selector pre-fill.
- **Provider presets and model catalog**: choose **OpenRouter** (`https://openrouter.ai/api/v1`, `OPENROUTER_API_KEY`), **OpenCode Go** (subscription; `https://opencode.ai/inference/go/openai/v1`, Console personal `oc_sk_...` key in `OPENCODE_API_KEY`, `x-opencode-session` header), **OpenCode Console** pay-as-you-go, **Ollama** (`http://127.0.0.1:11434/v1`, no key), or any custom OpenAI-compatible endpoint. Use **Fetch models** in the PWA or **Ctrl+L** in the TUI to load the provider's model catalog (OpenCode Go lists `/inference/go/v1/models` and filters image/embedding assets). Known official hosts (`openrouter.ai`, `opencode.ai`) do not need `--allow-custom-auth-host`; arbitrary remote hosts still require explicit opt-in.
- **Remembered non-secret selection**: the last target (`profile_id`, provider, model, effort, normalized `api_base`, env-var hint) is stored in `~/.onyx/llm_state.json` (`ONYX_LLM_STATE_PATH` overrides the path). API keys are never stored; if the key is RAM-only, the next session restores the selection and asks for the key again. `chat`/`serve` restore a usable remembered target before profile/env auto-detection and re-validate its endpoint. Environment detection also recognizes `OPENROUTER_API_KEY` and `OPENCODE_API_KEY` presets.
- **Strictly RAM-only keys**: API keys entered in the form live solely in active process RAM (`LlmKeySource::SessionMemory`), never appear in `GET /api/v1/state` (which exposes only `llm_configured`, `llm_api_base`, `llm_has_key`, profiles metadata and the non-secret remembered target), are never written to disk, and are cleared when the session or overlay closes. Switching provider/preset clears any typed key so it cannot be sent to the wrong endpoint.
- **Optional non-secret profile persistence**: saving a profile from the PWA or TUI atomically writes **non-secret metadata only** (`id`, `provider`, `model`, `effort`, `api_base`, `api_key_env`) to the user's global `~/.onyx/config.toml` — `api_key` is never persisted and repository `.onyx/config.toml` is never modified.
- **Subscriptions vs. API keys**: OAuth logins for consumer subscription plans (Google One AI Pro, Grok, etc.) are not drop-in third-party API credentials. Use the provider's API-key console (Google AI Studio, OpenAI, OpenRouter, OpenCode Console personal API key) or a supported gateway; subscription OAuth is generally limited to the vendor's first-party clients and subject to its terms/entitlements.

---

[← 06. CLI Reference & Troubleshooting](06-cli-reference-and-troubleshooting.md) · [English Index](index-en.md)

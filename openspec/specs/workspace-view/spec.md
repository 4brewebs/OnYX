# workspace-view Specification

## Purpose
Read-only view, for the web UI of `openonyx serve`, of which workspace files differ from git and how, served without file content leaks, secret paths or execution of repository-controlled git programs.

## Requirements

### Requirement: Authenticated workspace endpoints

The system SHALL serve every `GET /api/v1/workspace/*` route only to requests authenticated by Bearer token or session cookie, with the same rules as other authenticated routes; any other method SHALL get 404.

#### Scenario: No credentials

- **WHEN** a client requests `GET /api/v1/workspace/status` without credentials
- **THEN** the server answers 401

#### Scenario: Invalid Bearer with a valid cookie

- **WHEN** a client sends an invalid Bearer token together with a valid session cookie
- **THEN** the server answers 401 and does not fall back to the cookie

#### Scenario: Wrong method

- **WHEN** an authenticated client sends `POST /api/v1/workspace/status`
- **THEN** the server answers 404

### Requirement: Fetch Metadata guard on workspace GETs

The system SHALL answer 403 `{"error":"cross-site GET blocked by Sec-Fetch-Site policy"}` to a `GET /api/v1/workspace/*` whose `Sec-Fetch-Site` is not `same-origin` or `none`, unless it carries a valid Bearer and an `Origin` equal to the configured `--cors-origin`.

#### Scenario: Cross-site request with cookie

- **WHEN** a cookie-authenticated request carries `Sec-Fetch-Site: cross-site`
- **THEN** the server answers 403

#### Scenario: Same-origin request

- **WHEN** a cookie-authenticated request carries `Sec-Fetch-Site: same-origin`
- **THEN** the server answers 200

#### Scenario: Foreign Origin without Fetch Metadata

- **WHEN** a cookie-authenticated request has no `Sec-Fetch-Site` and an `Origin` that matches neither the server host nor `--cors-origin`
- **THEN** the server answers 403

#### Scenario: Existing GET routes unchanged

- **WHEN** a cookie-authenticated `GET /api/v1/state` carries `Sec-Fetch-Site: cross-site`
- **THEN** the response is the same as before this change

### Requirement: Live status contract

The system SHALL answer `GET /api/v1/workspace/status` with JSON containing `schema` = `onyx.web.workspace.v1`, `boot`, `rev`, `view` = `{"kind":"live"}`, `view_id` = `live:<boot>:<rev>`, `available`, `reason`, `base`, `files`, `total`, `truncated`, `hidden` and `limits`.

#### Scenario: Added, modified and deleted files

- **GIVEN** a git workspace with one untracked file `notes.txt`, one modified tracked file `stats.py` and one deleted tracked file `old.py`
- **WHEN** a client requests the status with `fresh=1`
- **THEN** `files` lists exactly `notes.txt` (`added`, `untracked: true`, `staged: false`), `old.py` (`deleted`, `untracked: false`) and `stats.py` (`modified`, `untracked: false`) in that order, each with `path`, `status`, `kind`, `size`, `added`, `removed`, `fp`, `untracked` and `staged`, and `total` is 3

#### Scenario: Staged, unstaged tracked and untracked flags

- **GIVEN** a git workspace with a newly staged file (`git add`), a modified tracked file not staged, and an untracked file
- **WHEN** a client requests the status with `fresh=1`
- **THEN** the staged file reports `untracked: false, staged: true`, the unstaged tracked file reports `untracked: false, staged: false`, and the untracked file reports `untracked: true, staged: false`, without modifying `.git/index`

#### Scenario: Limits are reported

- **WHEN** a client requests the status
- **THEN** `limits` is `{"max_files":2000,"max_diff_bytes":65536,"max_diff_lines":2000,"max_line_chars":2000}`

### Requirement: Status never carries file content

The system SHALL NOT include file contents or diff text in the status response.

#### Scenario: Content stays out

- **GIVEN** a modified file containing the line `UNIQUE-CANARY-7731`
- **WHEN** a client requests the status
- **THEN** the response body does not contain `UNIQUE-CANARY-7731`

### Requirement: Boot and revision identity

The system SHALL set `boot` to 16 lowercase hex characters drawn at random once per server process, and SHALL increase `rev` by one only when the computed result differs from the previous one, including edits that keep the same line counts.

#### Scenario: No change, same revision

- **WHEN** a client requests the status with `fresh=1` twice without touching the workspace
- **THEN** both responses have the same `boot` and `rev`

#### Scenario: Same-count second edit

- **GIVEN** `stats.py` is modified with `+1 −1`
- **WHEN** the same line is edited again (still `+1 −1`) and the status is requested with `fresh=1`
- **THEN** `rev` is greater than before and the row's `fp` changed

#### Scenario: Restart

- **WHEN** the server process restarts
- **THEN** `boot` differs from the previous process's `boot`

### Requirement: Cached live view and fresh recompute

The system SHALL serve the live status from the last computed result without running git in the request, recomputing first when no result exists yet; with `fresh=1` it SHALL recompute and wait up to 6 seconds, then return the last result unchanged on timeout.

#### Scenario: First request computes

- **GIVEN** a server that has not computed any workspace result
- **WHEN** a client requests the status without `fresh`
- **THEN** the response reflects the current disk state

#### Scenario: Fresh detects an external edit

- **GIVEN** a cached result and a file edited outside the agent
- **WHEN** a client requests the status with `fresh=1`
- **THEN** the edited file appears in `files`

### Requirement: Diff base

The system SHALL compare the work tree against `HEAD` and report `base: "HEAD"`, or against the empty tree and report `base: "empty-tree"` when the repository has no commit.

#### Scenario: Repository without commits

- **GIVEN** a freshly initialised repository with one untracked file
- **WHEN** a client requests the status with `fresh=1`
- **THEN** `base` is `empty-tree` and the file is listed as `added`

### Requirement: Paths relative to the workspace

The system SHALL list only paths inside the workspace directory, relative to it and `/`-separated, also when the workspace is a subdirectory of a larger repository.

#### Scenario: Subdirectory workspace

- **GIVEN** the workspace is `repo/sub` and files changed in both `repo/sub/a.txt` and `repo/other/b.txt`
- **WHEN** a client requests the status with `fresh=1`
- **THEN** `files` lists `a.txt` only

### Requirement: Unavailable view

The system SHALL return `available: false`, empty `files`, `total: 0` and a `reason` of `git_missing`, `not_git`, `git_error` or `no_workspace` when the view cannot be computed, without any fallback snapshot.

#### Scenario: Not a git repository

- **GIVEN** a workspace directory that is not inside a git work tree
- **WHEN** a client requests the status
- **THEN** `available` is false and `reason` is `not_git`

#### Scenario: git missing

- **GIVEN** no `git` executable on the server's `PATH`
- **WHEN** a client requests the status
- **THEN** `available` is false and `reason` is `git_missing`

#### Scenario: git too slow

- **GIVEN** a `git` that does not finish within 5 seconds
- **WHEN** the status is computed
- **THEN** the git process is killed and `reason` is `git_error`

### Requirement: Sorted and capped file list

The system SHALL sort `files` by `path` byte-wise ascending, list at most 2000 entries, and set `truncated: true` with `total` counting all visible changes when there are more.

#### Scenario: More than 2000 changes

- **GIVEN** 2100 untracked files
- **WHEN** a client requests the status with `fresh=1`
- **THEN** `files` has 2000 entries, `total` is 2100 and `truncated` is true

### Requirement: Hidden paths

The system SHALL omit, and count in `hidden`, paths that look secret, are ignored by OnYX policy, are denied for `fs_read`, or are not valid UTF-8, never sending their names.

#### Scenario: Secret-looking file

- **GIVEN** an untracked `.env` and an untracked `notes.txt`
- **WHEN** a client requests the status with `fresh=1`
- **THEN** `files` lists only `notes.txt`, `hidden` is 1 and the body does not contain `.env`

### Requirement: Safe file classification

The system SHALL classify each listed file as `text`, `binary`, `symlink` or `too_large`, never following a symlink in any path component, never opening non-regular files, and never reading more than 256 KiB of an untracked file from disk. Tracked regular text files larger than 256 KiB SHALL remain `text` with git `numstat` counts and a diff bounded by `MAX_WS_DIFF_BYTES` (64 KiB) and `MAX_WS_DIFF_LINES` (2000 lines).

#### Scenario: Large and binary untracked files

- **GIVEN** an untracked 300 KiB text file and an untracked file with a NUL byte
- **WHEN** a client requests the status with `fresh=1`
- **THEN** the first has `kind: "too_large"`, the second `kind: "binary"`, and both have `added: null` and `removed: null`

#### Scenario: Large tracked text file

- **GIVEN** a tracked 300 KiB source file with one appended line
- **WHEN** a client requests the status with `fresh=1` and then its diff
- **THEN** the file has `kind: "text"`, `added: 1`, `removed: 0`, and the diff contains the appended line bounded by the server diff limits

#### Scenario: Symlinked directory

- **GIVEN** a symlink `link` inside the workspace pointing to a directory outside it that contains a canary file
- **WHEN** a client requests the status with `fresh=1`
- **THEN** no listed path is under `link/` other than `link` itself as `kind: "symlink"`, and the canary is never read

#### Scenario: FIFO

- **GIVEN** an untracked named pipe in the workspace
- **WHEN** a client requests the status with `fresh=1`
- **THEN** the response arrives without blocking

### Requirement: Hardened git for the panel

The system SHALL run the panel's git processes without executing repository-, user- or system-configured programs and without writing the repository's index.

#### Scenario: fsmonitor and external diff canaries

- **GIVEN** a repository whose `.git/config` sets `core.fsmonitor` and `diff.external` to scripts that create canaries
- **WHEN** a client requests the status with `fresh=1`
- **THEN** neither canary exists

#### Scenario: Index untouched

- **WHEN** a client requests the status with `fresh=1`
- **THEN** the modification time of `.git/index` is unchanged

### Requirement: Diff of one changed file

The system SHALL answer `GET /api/v1/workspace/diff?path=P&rev=R` with JSON fields `schema`, `boot`, `rev`, `view`, `view_id`, `path`, `status`, `kind`, `truncated`, `redacted` and `diff`, where `diff` is unified text starting at the first `@@` line with all `diff --git`, `index`, `---` and `+++` headers removed.

#### Scenario: Modified text file

- **GIVEN** `stats.py` changed from lines `a b c` to `a B c d` and the current `rev` is 7
- **WHEN** a client requests `diff?path=stats.py&rev=7`
- **THEN** `diff` is `@@ -1,3 +1,4 @@\n a\n-b\n+B\n c\n+d\n` and `truncated` and `redacted` are false

### Requirement: Revision is required and checked

The system SHALL require the `rev` parameter and SHALL answer 409 `{"schema":"onyx.web.workspace.v1","error":"stale","boot":<current>,"rev":<current>}` when it differs from the current live `rev`.

#### Scenario: Stale revision

- **GIVEN** the current `rev` is 8
- **WHEN** a client requests `diff?path=stats.py&rev=7`
- **THEN** the server answers 409 with `error` `stale`, the current `boot` and `rev` 8

#### Scenario: Missing revision

- **WHEN** a client requests `diff?path=stats.py` without `rev`
- **THEN** the server answers 400

### Requirement: Path pre-validation

The system SHALL answer 400 `{"error":"bad_path"}` when `path` is empty, contains NUL or `\`, starts with `/` or `-`, has an empty, `.` or `..` component, or exceeds 4096 bytes, after percent-decoding.

#### Scenario: Traversal and option-like paths

- **WHEN** a client requests each of `../x`, `a/../b`, `./a`, `/etc/passwd`, `-x`, `--output=/tmp/x`, `%2e%2e%2fsecret` and a double-encoded traversal
- **THEN** every request gets 400 `bad_path`, no canary outside the workspace is returned, and `/tmp/x` is not created

### Requirement: Only members of the change set

The system SHALL answer 404 `{"error":"not_changed"}` when `path` is not exactly one of the `files[].path` of the designated view, and SHALL never read client parameters named `tree` or `sha`.

#### Scenario: Unchanged file

- **GIVEN** `README.md` is tracked and unchanged
- **WHEN** a client requests its diff with the current `rev`
- **THEN** the server answers 404 `not_changed`

### Requirement: Untracked and non-text files

The system SHALL synthesize the diff of an untracked text file as `@@ -0,0 +1,K @@` followed by each line prefixed with `+`, and SHALL return `diff: null` for `binary`, `symlink` and `too_large` files.

#### Scenario: New untracked file

- **GIVEN** an untracked `notes.txt` with the single line `hello`
- **WHEN** a client requests its diff
- **THEN** `diff` is `@@ -0,0 +1,1 @@\n+hello\n`

#### Scenario: Binary file

- **WHEN** a client requests the diff of a changed binary file
- **THEN** `diff` is null and `kind` is `binary`

### Requirement: Bounded diff

The system SHALL cap a diff at 65536 bytes and 2000 lines, cut any line longer than 2000 characters with the suffix `… (line truncated)`, and set `truncated: true` when any cut happened.

#### Scenario: Huge diff

- **GIVEN** a modified file whose diff has 5000 lines and one 10000-character line
- **WHEN** a client requests its diff
- **THEN** the diff has at most 2000 lines and 65536 bytes, the long line ends with `… (line truncated)`, and `truncated` is true

### Requirement: Secrets redacted in diffs

The system SHALL scrub every diff line for secrets on the server and show each detected secret as `██ redacted` (keeping the leading `+`, `-` or space), set `redacted: true` when any substitution happened, and never emit the raw secret or the literal `[REDACTED]` in the panel JSON.

#### Scenario: API key added to a file

- **GIVEN** the agent added the line `key = sk-abcdefghijklmnopqrstuvwxyz` to `config.py`
- **WHEN** a client requests the diff of `config.py`
- **THEN** the line reads `+key = ██ redacted`, `redacted` is true, and the body contains neither `sk-abcdefghijklmnopqrstuvwxyz` nor `[REDACTED]`

#### Scenario: Secret scrubbing elsewhere is unchanged

- **WHEN** tool output containing an API key is shown in the transcript
- **THEN** it still contains `[REDACTED]`, not `██ redacted`

### Requirement: Busy panel git

The system SHALL answer 503 with `Retry-After: 1` and `{"error":"busy"}` when a diff request finds the panel's git already running, instead of waiting.

#### Scenario: Concurrent recomputation

- **GIVEN** a slow `git` holding the panel's git lock
- **WHEN** a client requests a diff
- **THEN** the server answers 503 with `Retry-After: 1`

### Requirement: Refresh after writing tool calls

The system SHALL recompute the live workspace view as soon as possible after a root tool that may write (`fs_write`, `fs_edit`, `shell_exec`, `service_start`, `service_stop`, `service_exec`, `subagent_merge`, or any `mcp__*` tool) has executed, whatever its result.

#### Scenario: fs_write updates the status without fresh

- **GIVEN** a chat SSE client is connected and the status shows no changes
- **WHEN** the agent runs `fs_write` on `notes.txt` and a client requests the status without `fresh` 2 seconds later
- **THEN** `rev` increased and `notes.txt` is listed

#### Scenario: shell_exec that writes a file

- **WHEN** the agent runs `shell_exec` with `touch made.txt`
- **THEN** within 2 seconds the status lists `made.txt` without `fresh`

### Requirement: No refresh for read-only or denied calls

The system SHALL NOT recompute the view because of a read-only tool, a denied call, a policy error, or a tool run in an isolated subagent worktree.

#### Scenario: fs_read and streamed answer

- **GIVEN** a stable status revision
- **WHEN** the agent runs `fs_read` and streams an answer within the same tick
- **THEN** the number of recomputations caused by tools stays the same and `rev` is unchanged

### Requirement: Refresh on session ticks

The system SHALL recompute the view when the session tick advances, at most once per second, merging triggers that arrive inside the one-second window into one run at its end.

#### Scenario: Edit made outside the agent

- **GIVEN** a file edited by the user outside the agent while a chat client is connected
- **WHEN** the user sends a prompt and the session advances a tick
- **THEN** the status lists the edited file without `fresh`

#### Scenario: Burst of ticks

- **WHEN** 10 ticks happen within one second
- **THEN** at most 2 recomputations run for them

### Requirement: Refresh after rewind

The system SHALL recompute the view immediately after the workspace is restored by a rewind or undo.

#### Scenario: Rewind before a write

- **GIVEN** the status lists `notes.txt` written by the agent
- **WHEN** the user rewinds to before that write
- **THEN** within 2 seconds the status no longer lists `notes.txt`, without `fresh`

### Requirement: Serialized recomputation

The system SHALL never run two recomputations at once; a trigger that arrives during a run SHALL cause exactly one more run after it.

#### Scenario: Trigger during a run

- **WHEN** three triggers arrive while a recomputation is running
- **THEN** exactly one more recomputation runs afterwards

### Requirement: No work without viewers

When no chat SSE client is connected, the system SHALL only mark the view as dirty on triggers and SHALL recompute on the next chat SSE connection or the next status request.

#### Scenario: Idle server

- **GIVEN** no chat SSE client and no status request
- **WHEN** the agent runs five `fs_write` calls
- **THEN** no recomputation runs until a client connects or requests the status, and that first request reflects all five writes

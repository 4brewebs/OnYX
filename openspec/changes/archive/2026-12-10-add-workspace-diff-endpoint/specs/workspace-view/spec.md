## ADDED Requirements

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

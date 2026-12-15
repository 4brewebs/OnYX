# chat-workspace-disk Specification

## Purpose
The "On disk" workspace view in the PWA: inline chat blocks per tick, an ADE-style collapsible Git folder tree in the sidebar, and a modal diff inspector — all lazy when closed and safe under strict CSP + Trusted Types.

## Requirements

### Requirement: Current and history blocks in the chat
When the focused view is the root agent or the idle welcome view (i.e. not a subagent view), the chat SHALL show exactly one `<details class="ws-block ws-current">` inside the fixed slot `#ws-current-slot` and one `<details class="ws-block tick-disk">` for each history entry other than the current revision, placed after the last transcript entry whose tick is at or before the entry's `anchor_tick`. Subagent views (`focused.is_root === false`) MUST show no workspace blocks or sidebar workspace panel.

#### Scenario: Blocks after a run with edits
- **GIVEN** a session with two checkpointed ticks and a server that reports `history[]` with two entries
- **WHEN** the chat renders on E (1440x900)
- **THEN** `#messages` children are `[historyContainer, #ws-current-slot, liveSlot]` and `#ws-current-slot` holds one `.ws-current`
- **AND** `.tick-disk` blocks sit inside `historyContainer` after their anchor entries
- _Reference mock: [03-chat-on-disk.png](../../../../../design/add-workspace-chat-block/03-chat-on-disk.png)_

#### Scenario: Slot survives a re-render
- **WHEN** `renderMessages` replaces the history children
- **THEN** the same `#ws-current-slot` node is still attached and its open state is unchanged

### Requirement: Summary is text, never colour alone
Each block summary SHALL read "On disk · " followed by a text headline (for example "3 files changed (+12 −4)"), with decorative glyphs `aria-hidden`, nothing interactive inside the summary, and `--ink-primary` text at >= 4.5:1 in both themes.

#### Scenario: Protanopia
- **WHEN** a capture is taken in protanopia with a block that has failed tests
- **THEN** the headline still states the counts and the "Tests: FAILED" word

### Requirement: Closed means no work
A closed block MUST contain only its `<summary>`, MUST NOT issue any network request, and on close MUST destroy its body, including open diffs. The first request SHALL happen on the `toggle` to open.

#### Scenario: Load with blocks closed
- **GIVEN** CDP `Network.enable`
- **WHEN** the chat loads and 10 `workspace` events arrive
- **THEN** no request to `/api/v1/workspace/*` is made

#### Scenario: Open then close
- **WHEN** the user opens a block, opens a file, then closes the block
- **THEN** the body and the diff nodes are gone from the DOM

#### Scenario: Close while a workspace request is in flight
- **WHEN** the user closes a block or the sidebar while `/api/v1/workspace/status` or a diff fetch is still in flight
- **THEN** the in-flight generation is aborted and invalidated, and no uncaught error or late DOM write occurs

### Requirement: Never forced, never announced on arrival
The block MUST NOT open by itself, MUST NOT change the Panels alert counter, and MUST NOT be announced when it appears. Test outcomes (`last_run`) SHALL be announced as pinned messages only on a live transition, never while scrubbing the time debugger and never after a page reload.

#### Scenario: Scrub and reload
- **GIVEN** a failed run in `last_run`
- **WHEN** the debugger is frozen and the cursor crosses the run and back 30 times, and then the page is reloaded
- **THEN** the allowlisted live regions receive no text

#### Scenario: Live failure
- **WHEN** a live `last_run` changes from passed to failed
- **THEN** one short message like "Tests failed: …, exit 1." is announced, without paths or excerpt

### Requirement: Safe diff rendering with a visible redaction mark
Diff and excerpt lines SHALL be built with element creation and text nodes (sign included), never with markup strings. When the response has `redacted: true` the block SHALL show the plain-text banner "Secrets redacted in this view", and every exact occurrence of the server token `██ redacted` SHALL be wrapped in `<span class="ws-redacted" aria-label="redacted">` whose text is that token. The client MUST NOT try to detect secrets itself.

#### Scenario: Redacted line
- **GIVEN** a diff payload with `redacted: true` and a line `+██ redacted`
- **WHEN** the file is opened
- **THEN** the banner text is present and the line contains one `.ws-redacted` span
- **AND** the accessibility tree name for the span is "redacted" and the raw secret is nowhere in the DOM

#### Scenario: Hostile content
- **GIVEN** a path containing `<img onerror=...>` and U+202E
- **WHEN** the file row is rendered
- **THEN** the path appears as literal text with the control character replaced by a visible `⟦U+202E⟧` marker, and no CSP or Trusted Types violation is logged

#### Scenario: Tab-indented diff line
- **GIVEN** a diff line with leading tab indentation rendered with `white-space: pre`
- **WHEN** the file is opened
- **THEN** the tab is preserved as indentation (no literal `⟦U+0009⟧` marker) while BiDi and other control characters are still escaped

#### Scenario: Forced colors
- **WHEN** forced-colors is active
- **THEN** `.ws-redacted` has a visible `CanvasText` border

### Requirement: Focus and state survive updates
Re-placing blocks SHALL be idempotent, SHALL move a block only when it is misplaced, and MUST keep focus on the previously focused element (or the nearest `<summary>` if it disappeared). Open blocks and open file rows that still exist keep their nodes.

#### Scenario: Event while a file row has focus
- **GIVEN** a block open with focus on a file `<summary>`
- **WHEN** a `workspace` event with a new `rev` arrives
- **THEN** `document.activeElement` is still that row (or its neighbour if the row is gone), and rows whose `rowSig` is unchanged are not replaced

### Requirement: Mobile layout
At 360x740 the summary text SHALL wrap without truncating the headline, `.ws-diff` SHALL scroll horizontally in its own box, `<summary>` and "Refresh" targets SHALL be at least 44x44 px, and the page MUST NOT scroll horizontally.

#### Scenario: Phone
- **GIVEN** M (360x740) with an open block and a wide diff line
- **WHEN** the page is measured
- **THEN** `document.documentElement.scrollWidth <= innerWidth`, targets are >= 44x44, and `.ws-diff` has `scrollWidth > clientWidth`

### Requirement: ADE-style sidebar On disk Git folder tree
The sidebar (`#side-column`, hosted in `#side-host` on desktop and `#panels-drawer` on mobile) SHALL provide a collapsible `<details id="panel-workspace" class="panel side-workspace" data-panel="workspace">` persisted in `onyx.ui.v1`, defaulting to closed. Its badge SHALL display live summary counts without issuing extra HTTP requests; its body SHALL load lazily only when both the panel and its host sidebar/drawer are visible, and SHALL be destroyed on close. When open, changed files SHALL be grouped into collapsible `Tracked` and `Untracked` sections, each rendered as a nested folder tree from the workspace root with VS Code / Zed-style compact folders (`<details class="ws-tree-dir">` with CSS folder boxes `.ws-folder-box`) and single-line leaf buttons (`button.ws-side-row`) showing only the filename, counts, and non-colour-alone Git state cues: green (`--emerald`, `.ws-git--added`) for staged/added tracked files, red (`--crimson`, `.ws-git--unstaged`) for unstaged tracked changes, and neutral/white (`--ink-primary`, `.ws-git--untracked`) for untracked files.

#### Scenario: Tracked and untracked folder tree in sidebar
- **GIVEN** a workspace with `open-onyx/src/main.rs` (staged), `open-onyx/src/ui.rs` (tracked modified unstaged), and `docs/guide.md` (untracked)
- **WHEN** the user opens the sidebar and expands `#panel-workspace`
- **THEN** `Tracked` and `Untracked` sections appear, `open-onyx/src` renders as a folder `<details class="ws-tree-dir">` with a `.ws-folder-box` containing single-line leaves `main.rs` (`.ws-git--added`) and `ui.rs` (`.ws-git--unstaged`), and `docs` contains `guide.md` (`.ws-git--untracked`)
- **AND** closing `#panel-workspace` destroys its `.ws-body`

### Requirement: Modal diff inspector
Clicking any leaf file in the sidebar tree or the `Inspect` button inside an inline chat diff SHALL open a native modal `<dialog id="ws-diff-dialog" closedby="any">` displaying the Git state badge, filename, full workspace-relative path, counts, `← Prev` / `Next →` navigation in visual tree order, and the safe redacted diff view (`Secrets redacted in this view` + `<span class="ws-redacted" aria-label="redacted">`). Closing the modal SHALL abort any in-flight fetch, clear its diff DOM body, and restore focus to the triggering element.

#### Scenario: Inspect file from sidebar tree and close
- **GIVEN** `#panel-workspace` is open with a modified file containing a secret
- **WHEN** the user clicks the file row button and then closes `#ws-diff-dialog`
- **THEN** the modal opens with the redacted diff and zero raw secret text or CSP violations
- **AND** closing the modal empties `#ws-diff-dialog-body`

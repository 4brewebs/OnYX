## ADDED Requirements

### Requirement: 4-Altitude Cross-Platform Desktop Flight Deck (Linux, Windows, macOS)

`Onyx Curia` Desktop (`curia-desktop`) SHALL ship on Linux, Windows, and macOS as a thin, strict-CSP `Tauri 2` + Canvas2D/WebGPU UI over `curia-core`'s typed `CuriaViewModel` / `CuriaCommand` IPC boundary (preserving zero business logic in JS so a future `GPUI` shell can reuse `curia-core` unchanged). The cockpit MUST provide four instant zoom altitudes (`Alt+1`..`Alt+4` or command palette):
- **Altitude 3 (Consultancy Portfolio)**: isolated client/startup cards displaying sprint completion, live `$` spend vs `max_usd` cap, prompt-cache hit rate %, 85/15 worker mix, and exception counts (`Waiting for you`, `⬢ STOP`, `Review`).
- **Altitude 2 (Curia Board & The Plaza)**: Personal/Sprint Kanban + Swimlane DAG alongside a collapsible typed Plaza feed.
- **Altitude 1 (Multi-Harness Hangar)**: live fleet table of `openonyx engine` and external harness workers, worktree branches, isolation badges, and Speculative Merge Queue state.
- **Altitude 0 (On-Demand Glass-Box & TimeFreeze)**: closed by default; opens on demand for any worker/task to display Glass-Box Graph (`Lanes`/`List`/`Classic`), interactive `TimeFreeze` scrubber (`0 tokens`), Timeline Divergence Search, `Scent` AST heat diff, `Fork`/`Rewind`, and Agent SBOM.

The cockpit SHALL remain **silent by default** (`stream_tokens = false`: zero raw token scroll unless the operator explicitly toggles *Stream* on a specific worker) and MUST keep `curia-daemon` running cleanly in the background when the desktop window is closed.

#### Scenario: Operator switches from Consultancy Portfolio directly to a worker's TimeFreeze drawer

- **GIVEN** three active client tenants running 24 combined workers in silent mode
- **WHEN** the operator clicks a `△ HIGH` alert on Client B in Altitude 3 and opens Altitude 0 on worker `AU-09`
- **THEN** the desktop shell loads `AU-09`'s `TimeFreeze` scrubber and `Scent` diff via on-demand RPCs with zero token streaming from the other 23 workers and zero workspace mutation

#### Scenario: Desktop shell refuses arbitrary filesystem or shell calls from UI layer

- **GIVEN** a hostile untrusted script or malformed IPC payload attempts to invoke raw shell or file writes outside `CuriaCommand`
- **WHEN** `curia-desktop` validates the IPC boundary and CSP (`default-src 'self'`, zero `eval`, zero remote scripts)
- **THEN** the request is rejected, zero host processes spawn, and an audit event is recorded

---

### Requirement: Skydive-Inspired Contextual Steering (Keyboard/Text Primary, Voice Opt-In), Visual Overlays, and Instant Physical Interrupt

`Onyx Curia` Desktop SHALL provide real-time operator steering inspired by Skydive **without streaming continuous desktop video to LLMs and without requiring voice or paid audio APIs**:
1. **Universal Text/Keyboard Quick-Steer (Default & 100 % Feature Parity)**: Pressing the steering shortcut (`Ctrl+K` or focusing the Steering Bar) sends the typed operator directive to the active tenant's **Parent Orchestrator** paired strictly with a compact, scrubbed `ViewContext` JSON (`<= 2 KiB`: active altitude, selected tenant/sprint/task IDs, visible DAG neighborhood, active approval/stop alerts). Zero video frames, zero audio API calls, and zero microphone hardware are required.
2. **Strictly Opt-In Voice Input Adapter (Disabled by Default)**: Operators MAY optionally enable a voice input adapter (OS dictation, optional local `whisper.cpp`, or BYO voice endpoint) that transcribes speech into the exact same text steering directive. Disabling voice MUST remove zero cockpit capabilities and incur zero background CPU, memory, or token cost.
3. **Declarative Visual Overlays**: The Parent Orchestrator and Risk/Scent analyzers MAY emit `OverlayHint` annotations (`target_kind`, `target_id`, `severity`, `label`, `pulse`) rendered as visual halos/callouts on DAG nodes, diff hunks, or Sprout previews — always dismissible and always paired with non-colour cues.
4. **Instant Physical Interrupt (`Esc × 2` / Kill Switch)**: Double-tapping `Escape` (or pressing the Cockpit Kill Switch) MUST bypass all active LLM turns, commit the kill state in SQLite, dispatch `EngineCommand::Kill` / `ProcessJob` teardown across the selected scope within **`< 250 ms`**, and preserve sealed worktrees and `.tr.wal` history.

#### Scenario: Operator steers a running sprint by text with voice disabled and zero video overhead

- **GIVEN** voice input is disabled (the default) and the operator is viewing Altitude 2 (Curia Board) on Sprint 4 with task `DB-02` highlighted
- **WHEN** the operator presses `Ctrl+K` and submits *"Pause DB-02, set YOLO up to AU-10, and tell me why Auth spend jumped"*
- **THEN** `curia-core` sends the directive plus a `<= 2 KiB` structured `ViewContext` JSON (0 video bytes, 0 audio API calls) to the Parent Orchestrator, pauses `DB-02` with `⬢ STOP`, applies `YOLO up to here` on `AU-10` (subject to `L4` gates), and highlights the high-cost Auth node with an `OverlayHint`

#### Scenario: Double-Escape halts runaway workers under 250 ms

- **GIVEN** 12 parallel workers are running shell/test commands across two tenants
- **WHEN** the operator double-taps `Escape` and confirms the scoped or global Kill Switch
- **THEN** all targeted `ProcessJob` process trees terminate within 250 ms, zero orphan child processes survive, and sealed worktrees plus `.tr.wal` history remain intact

---

### Requirement: Severe-Protanomaly Accessibility and Reduced Motion Across All Views

Every state, risk tier, DAG edge type, overlay, and budget gauge across `curia-desktop`, `curia-ios`, `curia-android`, and watch companions MUST pair colour with a distinct **shape + glyph + text** (`○ LOW / OK`, `◇ MED / ATTENTION`, `△ HIGH / ESCALATION`, `⬢ CRIT / STOP`) at WCAG AA contrast (`>= 4.5:1` text, `>= 3:1` borders and focus rings). All clients MUST honour `prefers-reduced-motion` (disabling pulse/zoom animations), `forced-colors`, and full keyboard navigation (`Tab`, arrow keys on DAG/Kanban, `Enter` to open task panel, `Escape` to back out).

#### Scenario: Protanopia emulation preserves full distinguishability of STOP, YOLO, Review, and Waiting states

- **GIVEN** `curia-desktop` is rendered under protanopia/achromatopsia colour-vision deficiency and `prefers-reduced-motion: reduce`
- **WHEN** Altitude 2 displays `proposed`, `blocked`, `doing`, `waiting_for_you`, `review`, `done`, `YOLO`, and `⬢ STOP` cards simultaneously
- **THEN** every card remains unambiguously distinguishable by shape, border pattern (dashed vs solid), glyph, and label text with WCAG AA contrast and zero continuous animations

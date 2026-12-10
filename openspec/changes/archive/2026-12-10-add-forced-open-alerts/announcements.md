# Forced-open announcement texts

Normative for the requirement «Announcement texts» in `openspec/changes/add-forced-open-alerts/specs/forced-open/spec.md`.

Each trigger produces the stated effect and, when a text is given, announces that English literal once per deduplication key (placeholders `{tool}`, `{id}`, `{job_id}`, `{cursor}`, `{pct}`, `{n}` and `msg` stand for the live values). Announcements go to the live region in the Region column. Plan and Services MUST NOT be forced open: an active plan is not an error, and there is no `services_summary`. The Services `summary` does update its status text ("none" or "N lines"), which on desktop is visible without opening the panel.

| Trigger (real data) | Panel or element | Effect | Announcement (region) | Deduplication key |
|---|---|---|---|---|
| New `s.pending_approval` | `#approval-dock` (conditionally visible) | visible, as today. If `#panels-drawer` is open, `#drawer-approval-note` is unhidden | "Approval required: {tool} requested by agent #{id} — {impact}." (`#sr-status`, already present in `app.js:1499`) | `request:agent_id:tool` (already exists) |
| Click on `#drawer-approval-btn` | — | `panelsDrawer.close()`, then `dom.approveBtn.focus()`. This is a direct response to the user's gesture | — | — |
| A job in `s.subagents` becomes `status === 'failed'` | `#subagents-card` | `open = true` is forced; `#panels-alerts` increments by 1 | "Background subagent #{job_id} failed." (`#sr-status`) | `job_id:failed` |
| `time_debug.frozen` goes from false to true | `#time-debug-bar` | opens (existing logic, `tdbUserClosed` is respected); `#freeze-chip` visible | "Time frozen at tick {cursor}." (`#sr-status`) | `frozen:{cursor}` |
| `showTdbError(msg)` | `#time-debug-bar` | if closed, it opens; the error is visible for 8 s | `msg` (`#sr-status`) | text and time (the region is cleared first, then `announce`) |
| `s.untrusted` becomes true | `#trust-pill` (conditionally visible) | visible | "Workspace untrusted: project rules and services are blocked." (`#sr-status`) | `untrusted:1` |
| `context_fill_pct` crosses 80 upwards | `#ctx-chip` (conditionally visible) | visible | "Context window at {pct}%." (`#sr-status`) | `ctx80`; re-armed when the value falls below 75 |
| `reportError(msg)` | `#composer-status` (conditionally visible) | visible for 8 s | `msg` (`#sr-status`) | — |
| SSE has not reached `open` after 30 s of retries, or `offline` | `#conn-pill` | text "Offline" or "Reconnecting" | "Connection lost — retrying." (`#sr-alert`, once per drop) | `conn-down:{n}` |
| SSE returns to `open` after that announcement | `#conn-pill` | "Live" | "Connection restored." (`#sr-status`) | — |

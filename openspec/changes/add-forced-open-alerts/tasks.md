## 1. Markup and style

- [ ] 1.1 `open-onyx/web/index.html`: add `#panels-alerts` inside `#panels-btn` and `#drawer-approval-note` in the drawer.
- [ ] 1.2 `open-onyx/web/styles.css`: `.alert-count` with text-based style and a border (no colour-only cue).

## 2. Logic

- [ ] 2.1 `open-onyx/web/app.js`: on `status === 'failed'` set `#subagents-card.open = true`, increment the counter, announce "Background subagent #N failed." keyed by `job_id:failed`.
- [ ] 2.2 `open-onyx/web/app.js`: on freeze, open `#time-debug-bar` unless `tdbUserClosed`, announce "Time frozen at tick N." keyed by `frozen:{cursor}`.
- [ ] 2.3 `open-onyx/web/app.js`: opening a panel clears its alert and recomputes the counter text ("· 1 alert", "· 2 alerts").
- [ ] 2.4 `open-onyx/web/app.js`: keep approvals unfolded; announce "Approval required: {tool} requested by agent #{id} — {impact}." once per key.

## 3. Tests (Chrome headless)

- [ ] 3.1 Level C: T5 (S3 failed job; freeze; reload after each) and T9 (S2 approval, drawer closed and open) on E and M (360x740).

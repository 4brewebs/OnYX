Design mocks: [01](../../../design/add-collapsible-side-panels/01-escritorio-plegado.png), [06](../../../design/add-mobile-panels-drawer/06-movil-drawer.png).

## Decisions

- A forced open sets `details.open = true` or removes `hidden`, never calls `focus()`: guide `html` ("move focus … in direct response to a user action … rather than for background or live-region updates").
- It does not open the sidebar or the drawer: guide `content-first-noise-reduction` ("don't open popovers the user didn't ask for"). The counter `#panels-alerts` is text and is part of the accessible name of `#panels-btn` ("Panels · 1 alert").
- Deduplication keys: `request:agent_id:tool`, `job_id:failed`, `frozen:{cursor}`; same pattern as `lastAnnouncedApprovalKey` (`app.js:1396`).
- Announcement texts are those of `openspec/changes/add-forced-open-alerts/announcements.md`. Plan and Services are never forced open: an active plan is not an error, and there is no `services_summary`. The Services `summary` does update its status text ("none" or "N lines"), which on desktop is visible without opening the panel.

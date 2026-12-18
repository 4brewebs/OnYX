# List keyboard model

Normative for the requirement «List movement keys» in `openspec/changes/add-graph-list-view/specs/graph-list/spec.md`.

The list is a **single Tab stop**, with roving `tabindex` among the `<button>` and run `<summary>` elements that pass `checkVisibility()`. Grid movement keys are not mixed in (that view is not in the DOM).
On entry, focus goes to the `selectedKey` item or, if none, to the last item of the first lane (the most recent).

| Key | Action | No destination |
| :--- | :--- | :--- |
| `↑` / `↓` | previous or next visible item, in DOM order (runs are flattened: a closed `<summary>` counts as one item; its members do not) | `preventDefault` is not called (native scroll) |
| `Home` / `End` | first or last visible item | — |
| `PageUp` / `PageDown` | one viewport up or down, to the nearest item | — |
| `Enter` / `Space` | native `click`: the button selects (Inspector); the `<summary>` opens or closes the run (native) and updates `expandedRuns` | — |
| `←` | if focus is on a member of an open run, moves to that run's `<summary>` | `preventDefault` is not called |
| `→` | if focus is on a closed `<summary>`, opens it and focuses the first member | same |
| `Escape` | if inside an open run, closes it and focuses the `<summary>`; otherwise clears the selection | — |

- After a move: `focus()` and `scrollIntoView({block:'nearest', inline:'nearest'})`.
- Geometry is read on every key press and is not cached ("Do not cache these rects globally").
- Keys with a modifier, and keys that come from an `input`, `select` or `input[type=range]`, MUST NOT be intercepted.
- No single-letter shortcuts.
- If the destination is outside the render window, it is mounted first (synchronous, < 16 ms) and then focused.

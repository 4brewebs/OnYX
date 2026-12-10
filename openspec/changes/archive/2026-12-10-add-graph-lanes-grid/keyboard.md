# Grid keyboard model

Normative for the requirement «Grid keyboard model» in `openspec/changes/add-graph-lanes-grid/specs/graph-lanes/spec.md`.

The grid is a **single Tab stop**. One cell has `tabindex="0"` and the rest `-1`.
On entry, focus goes to the last focused cell or, if none, to the last cell of the first lane (the most recent).

| Key | Action | No destination |
|---|---|---|
| `→` / `←` | next or previous cell **in the same row** (column order) | `preventDefault` is not called (native scroll) |
| `↑` / `↓` | cell in the adjacent row with **horizontal overlap**, otherwise the nearest per `spatial-navigation` (edges, overlap first, then `gap + 2·offset`) | same |
| `Home` / `End` | first or last cell of the row | — |
| `Ctrl+Home` / `Ctrl+End` | first or last cell of the whole grid | — |
| `PageUp` / `PageDown` | cell in the same row one viewport width back or forward | — |
| `Enter` / `Space` | native button `click`: selects (Inspector) or toggles the group | — |
| `Escape` | if inside an expanded group, collapses it and focuses the group cell; otherwise clears the selection | — |

- **Geometry:** `getBoundingClientRect()` is read **on every key press** and is not cached ("Do not cache these rects globally").
- **Candidates:** the `.gb-node` buttons that pass `checkVisibility()`.
- After a move: `focus()` and `scrollIntoView({block:'nearest', inline:'nearest'})`.
- Keys with a modifier (except `Ctrl+Home`/`Ctrl+End`), and keys that come from an `input`, `select` or `input[type=range]`, MUST NOT be intercepted.
- **No single-letter shortcuts.**
- **Render window:** if the destination is outside the window, first render the window that contains it (synchronous, < 16 ms) and then focus it. Focus is **never** lost by unmounting cells: the focused cell and the selected cell **always** render, even when they are outside the window.

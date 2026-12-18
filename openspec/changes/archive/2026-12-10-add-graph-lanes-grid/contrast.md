# Graph contrast pairs

Normative for the requirement «Contrast, motion and security» in `openspec/changes/add-graph-lanes-grid/specs/graph-lanes/spec.md`.

Pairs marked required SHALL meet the stated minimum in both themes listed, when a test reads the computed tokens and applies the WCAG contrast formula. Pairs marked forbidden MUST NOT be used for the role in the first column.

| Text or border token | Background | Theme | Required minimum | Verdict |
|---|---|---|---|---|
| `--gb-card-ink` (cell text) | `--gb-card` | light / dark | 4.5:1 | required (measured 17.87:1 / 15.53:1) |
| `--gb-ink-2` (row and column headers) | `--gb-surface` | light / dark | 4.5:1 | required (measured 8.14:1 / 8.79:1) |
| `--gb-ink-3` (cell border, a control boundary) | `--gb-surface` | light / dark | 3:1 | required (measured 5.20:1 / 4.81:1) |
| `--gb-ink-3` used as **text** | `--gb-card` dark (`#18161c`) | dark | — | forbidden (measured 4.49:1). "⋯ +N ticks" SHALL use `--gb-ink-2` |
| `--gb-accent` (selection outline) | `--gb-surface` | light / dark | 3:1 | required (measured 5.64:1 / 11.55:1) |
| `--gb-edge-memory` `#4f6ef7` as text | `--gb-surface` | light | — | forbidden for text (measured 4.21:1). No longer used (there are no edges) |
| `--gb-border` as a cell boundary | (surface) | light | — | forbidden as a boundary (measured 1.32:1). Use `--gb-ink-3` |

State text SHALL always use `--gb-card-ink`, with a `*-soft` fill only as reinforcement. Hue tokens (`--gb-crimson`, `--gb-amber`, `--gb-emerald`) MAY paint the soft background; they MUST NOT be the only cue: the signal is shape plus text.

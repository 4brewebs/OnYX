# Graph announcement texts

Normative for the requirement «Targeted announcements» in `openspec/changes/add-graph-lanes-grid/specs/graph-lanes/spec.md`.

`#gb-sr-status` is the only live region of the graph page. Texts are the English literals in the Text column (`{tool}`, `{t}`, `{n}`, `N` and `12` stand for the tool name, tick, milestone tick, error count and member count).

| Event | Text | Deduplication |
|---|---|---|
| Connection lost for more than 30 s | "Graph stream lost — retrying." | once per drop |
| Connection restored after that announcement | "Graph stream restored." | — |
| New pending approval (an agent with `approval_pending` that did not have it before) | "Agent #3 waiting for approval: {tool}." | `agent:pending` |
| New `error` cell | "Tool error: {tool} at tick {t}." | `key`. At most 1 every 2 s; if there are more, "N new tool errors." (illustrated as "3 new tool errors.") |
| Enter historical mode | "Viewing milestone t{n}." | — |
| Back to live | "Back to live, tick {t}." | — |
| Rewind or fork accepted | "Command queued: /rewind N." | — |
| The timeline was rebuilt by a rewind | "Timeline changed: rewound to t{n}." | `rebuild:{tick}` |
| Expand or collapse a group | "Expanded: 12 tool calls." / "Collapsed." | — |

- Normal tick advance and new `ok` cells are **never** announced.
- The header MUST NOT be `aria-live`.
- When a modal `<dialog>` is open, the announcement is written to that dialog's `[data-sr]` instead of `#gb-sr-status`.
- On a view change the viewer announces "Lanes view" / "List view" / "Classic view", once per change.

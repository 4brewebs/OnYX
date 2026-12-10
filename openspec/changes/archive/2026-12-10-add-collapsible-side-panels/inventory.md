# Control inventory

Inventory of chat-screen controls at `add4345`, with the 0.2.1 reachability class. A test walks every remaining row on E (1440x900) and M (360x740): each control SHALL stay reachable with at most two activations from the initial state and SHALL perform its action.

**Class legend**

- **V**: always visible (0 activations from the initial state).
- **VC**: visible only in a given state; when that state is present, the control is on screen.
- **S**: inside the Session popover. Reach by activating `#session-btn`, then the item (two activations).
- **C**: inside the Chat actions popover. Reach by opening that popover, then the item (two activations).
- **P**: inside Panels (sidebar on a wide screen, drawer on a narrow one), as a closed `<details>`. On E, open `#panels-btn` then the panel (two activations). On M, open `#panels-btn` then the panel (two activations).
- **D**: folded inline with `<details>` or `hidden`.
- **M**: existing modal dialog, unchanged. Reach from its current trigger.
- **Removed**: not a control in 0.2.1.

Numbered rows are 1–37 (37 controls). Sub-rows 15a–15c and 22a–22c belong to their parent and are walked with it. Row 16 is removed in 0.2.1.

| # | Selector or name | How to reach | Class 0.2.1 | Notes |
|---|---|---|---|---|
| 1 | `#brand-orbit-btn` + `#brand-logo` | Always visible. | **V** | Pause control for an animation that can last more than 5 s (WCAG 2.2.2). Must remain reachable while it spins. |
| 2 | `h1.brand-title` | Always visible. | **V** | Identity. Occupies one line. |
| 3 | `#conn-pill` | Always visible. | **V** | Without SSE nothing updates. The user must know whether the data is live. |
| 4 | `#llm-config-btn` (opens `#llm-modal`) | Open `#session-btn`, then this item. | **S** | Configuration. The label (profile/model) is shown inside the popover. |
| 5 | `#mode-btn` PLAN/BUILD | Always visible (moved to the composer). | **V** | Changes what the next send does, so it is part of the composer. |
| 6 | `#sandbox-pill` | Open `#session-btn`, then this item. | **S** | Informative and stable during the session. |
| 7 | `#trust-pill` (opens `#trust-dialog`) | Visible only when `s.untrusted`. | **VC** | Security state: project rules are blocked. Already appears only if `s.untrusted`. |
| 8 | `#agents-btn` (opens `#agent-dialog`) | Open `#session-btn`, then this item. | **S** | Secondary selector. The count `sub:N · bg:N` goes in the item text. |
| 9 | `#tick-pill` (opens or closes `#time-debug-bar`) | Open `#session-btn`, then this item. When TimeFreeze is on (`frozen` or `cursor < present`), the chip "⏸ t{cursor}/{present}" is also visible as **VC**. | **S** + **VC** | The live tick is noise in the bar. The freeze chip is the conditional path. |
| 10 | `#vault-pill` | Open `#session-btn`, then this item. | **S** | Session information. |
| 11 | `.ctx-meter` (`#ctx-bar-fill`, `#ctx-label`) | Open `#session-btn`, then this item. When `context_fill_pct ≥ 80`, the chip "ctx 86%" is also visible as **VC**. | **S** + **VC** | Only matters near the limit. |
| 12 | `#open-graph-btn` (link to `/graph`) | Open `#session-btn`, then this item. | **S** | Navigation. Keeps its new-tab or same-window logic. |
| 13 | `#theme-btn` | Open `#session-btn`, then this item. | **S** | Preference. |
| 14 | `#logout-btn` | Open `#session-btn`, then this item (last, after a separator). | **S** | Goes at the end of the popover. |
| 15 | `#time-debug-bar` | Folded with `hidden`, controlled from outside. Opens from the Session tick item, or automatically on freeze. | **D** (`hidden`, controlled from outside) | Already folds. Automatic open on freeze is kept. |
| 15a | `#tdb-bench` + copy | Inside `#time-debug-bar`, as a closed `<details>` "Bench command". | **D** `<details>` "Bench command" | Secondary, inside the bar. |
| 15b | `.tdb-nongoal` | Inside `#time-debug-bar`, as a closed `<details>` "What is not rewound". | **D** `<details>` "What is not rewound" | Fine print: it is folded. |
| 15c | `#tdb-revert-warn`, `#tdb-error` | Conditionally visible inside the bar; they force the bar open. | **VC** inside the bar | Warnings. |
| 16 | `nav.mobile-tabs` (Chat/Plan/Services) | **Removed** in 0.2.1. Replaced by Panels in the drawer. Not required as a reachable control. | **Removed** | Had defects: no accessible state and a fixed 3-column grid. Seeing Plan or Services on mobile moves to the drawer. |
| 17 | `#sr-status` | Always present for assistive technology. | **V** (AT) | Single polite announcement channel (FIX-51). `#sr-alert` is added with it. |
| 18 | `#agent-banner`: emblem, `#agent-busy-progress`, `#agent-banner-name`, `#agent-banner-goal` (opens `#goal-dialog`) | Always visible, one line. | **V** (one line) | Chat header: who is working and with what goal. |
| 19 | `#stop-btn` | Visible only when there are active agents (already the case). | **VC** | Safety control. |
| 20 | `#trace-mode-btn` | Open Chat actions, then this item. | **C** | Display preference. The text ("Trace: Compact/Full") is kept. |
| 21 | `#quick-undo-btn`, `#quick-compact-btn`, `#quick-fork-btn` | Open Chat actions, then each item. | **C** | Shortcuts for `/undo`, `/compact` and `/fork`, which also exist as commands. |
| 22 | `#messages` (history + `liveSlot`) | Always visible. | **V** | The chat. |
| 22a | Tool cards `details.tool-card` | Inside `#messages`. Closed in Compact, open in Full or when there is an error. Pattern unchanged. | **D** (pattern unchanged) | Already complies. Only the CSS marker is adjusted. |
| 22b | Live card `.trace-live-card` | Visible in `#messages` when busy. | **V** | Chat activity. Thought is shown only in Full mode (already the case). |
| 22c | Welcome card | Visible in `#messages` when empty. | **V** | Empty state. |
| 23 | `#approval-dock` (tool, agent, impact, args, diff, Approve/Deny) | Visible when an approval is pending; always expanded. Nothing inside it is folded. | **VC**, always expanded | An approval. |
| 24 | `#queue-bar` + `#queue-clear-btn` | Visible as composer state when the queue has items. | **VC** (composer) | Composer state. |
| 25 | `#composer-status` | Visible when the composer has an error. | **VC** (composer) | Composer errors. |
| 26 | `#autocomplete` | Visible as part of the composer when suggestions are shown. | **VC** (composer) | Part of the composer. |
| 27 | `#composer-form`: `#driver-select`, `#prompt-input`, `#send-btn` | Always visible. `#driver-select` is `hidden` if only `native` exists. | **V** | The composer. |
| 28 | `.side-plan` (`#plan-badge`, `#plan-body`) | On E, open `#panels-btn` then the Plan `<details>` in the sidebar (two activations). On M, open `#panels-btn`, then Plan (two activations). | **P** | Secondary, consulted on demand. |
| 29 | `.side-services` (Start all / Stop, `#services-body`) | Same path as Plan, via the Services panel. | **P** | Same as Plan. |
| 30 | `#subagents-card` | Same path as Plan, via the Subagents panel, and only when there are jobs. Forced open if a job fails. | **P** (only if there are jobs) | Same as Plan. |
| 31 | `.side-telemetry` (`#cost-badge`, `#tel-*`) | Same path as Plan, via the Telemetry panel. | **P** | Secondary. |
| 32 | `#login-dialog` | Existing modal (`showModal()`, `closedby="none"`). | **M** | Correct. Fallback for `closedby` already exists and does not change. |
| 33 | `#agent-dialog` | Existing modal, opened from `#agents-btn` (Session). On close, return focus as in `add-session-popover`. | **M** | Unchanged pattern. |
| 34 | `#llm-modal` | Existing modal, opened from `#llm-config-btn` (Session). Focus return as above. | **M** | Unchanged pattern. |
| 35 | `#trust-dialog` | Existing modal, opened from `#trust-pill` (visible when untrusted). | **M** | Unchanged pattern. |
| 36 | `#goal-dialog` | Existing modal, opened from `#agent-banner-goal` (always visible). | **M** | Unchanged pattern. |
| 37 | `#edit-mem-dialog` | Existing modal, opened from its current trigger (`openEditMemDialog`). | **M** | Unchanged pattern. |

Existing dialogs (32–37) use `<dialog>` with `showModal()`. They already have the `closedby` fallback and do not change.

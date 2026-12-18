## 1. Chat Styles (`open-onyx/web/styles.css`)

- [x] 1.1 `open-onyx/web/styles.css`: preserve all color tokens (`--bg-*`, `--ink-*`, `--accent*`, `--emerald*`, `--amber*`, `--crimson*`, `.btn-approve`) and `/logo.jpg` emblem untouched; make `.brand-orbit-btn` (`42px`/`34px`) and `.agent-emblem-wrap` (`26px`) borderless circular clips (`border: 0; padding: 0; overflow: hidden`) with `scale: 1.38` on `#brand-logo` / `.agent-emblem` so the orbital ring fills the perimeter without black padding, and add centered reading measure (`max-inline-size: 52rem`) on `#messages`, `#approval-dock`, and `#composer-form` when `data-sidebar="closed"` on wide screens (`>= 60rem`).
- [x] 1.2 `open-onyx/web/styles.css`: make `.msg-assistant` frameless (`border: 0`, transparent background, `box-shadow: none`, editorial line-height) and refine `.msg-user`, `.tool-card`, and `details.ws-block` with subtle surface depth and 1 px specular top edge.
- [x] 1.3 `open-onyx/web/styles.css`: flatten `.impact-banner` inside `.approval-card` to a left-accent indicator (`border: 0; border-inline-start: 3px solid ...`) and soften `.diff-viewer` border while keeping all fields expanded.
- [x] 1.4 `open-onyx/web/styles.css`: apply subtle top ambient radial glow, frosted glass `backdrop-filter: blur(...)` on `.topbar`, `.menu-popover`, and `.composer-wrap`, `tabular-nums` on telemetry/tick/percentage elements, and `@starting-style` / `allow-discrete` entry transitions inside `@media (prefers-reduced-motion: no-preference)`.

## 2. Graph Styles (`open-onyx/web/graph.css`)

- [x] 2.1 `open-onyx/web/graph.css`: preserve all `--gb-*` color tokens and all 7 protanopia-safe state border geometries/glyphs/labels; soften non-semantic row/header structural hairlines, add dot-grid canvas background to `.gb-scroller`, apply `tabular-nums` to tick headers and telemetry tables, add soft selection halo on `[aria-selected="true"] > .gb-node`, and gate `.gb-sheet` `@starting-style` transition with `prefers-reduced-motion: no-preference`.

## 3. Verification (Chrome headless & Rust suite)

- [x] 3.1 Level H and Level C tests in `open-onyx/tests/web_browser.rs`: verify palette tokens and `/logo.jpg` emblem unchanged, WCAG contrast (`>= 4.5:1` text, `>= 3:1` borders/focus), centered reading column (`<= 52rem`) and frameless `.msg-assistant` on E (`1440x900`), zero horizontal overflow and unclipped composer placeholder on M (`360x740`), zero CSP/Trusted Types errors, `tabular-nums`, empty `getAnimations({subtree:true})` under `prefers-reduced-motion: reduce`, and all 7 graph states legible under protanopia and `forced-colors: active`.
- [x] 3.2 Run the repository verify commands:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked`

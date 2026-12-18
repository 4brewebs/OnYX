Design mocks: [05](../../../design/add-graph-view-switcher/05-grafo-antes-despues.png).

## Scope preserved from v0.2.0 (`add4345`)

- Canvas `#gb-svg > #gb-world` with `role="img"` and today's `aria-label` (`graph.html:34-36`).
- Desktop: 3 fixed columns "Workspace · Files", "Agents", "Memory · Tools" (`layoutDesktop`, `graph.js:126-167`, `DESKTOP_LANES`, `CARD_W = 340`).
- Mobile (`max-width: 767px`, the v0.2.0 breakpoint, not changed to 60rem): vertical flow Agents, Memory by turns, Files/Tools (`layoutMobile`, `:169-…`).
- Memories grouped by `mem_seq` (`groupTurns`), "turn N" labels, "tools" block; edges with arrow (`edgeGeometry`); neighbour highlight (`is-hot`/`is-dim`); drag pan, wheel/pinch zoom, `#gb-zoom-hud`, single initial `fit`.

## Moved to shared chrome (fewer changes than duplicating)

- Inspector: one, shared, no repaint per frame. A card click sets the shared selection; Classic does not call `renderInspector()` in its loop (`graph.js:56-68` does today).
- Scrubber, Rewind/Fork (`#gb-confirm`), SSE and reconnect. Header is not `aria-live` (announcements via `#gb-sr-status`).

## Why a static script, not lazy injection

(The tag, route and embed are owned by `serve-graph-classic-asset`; this is the rationale the front relies on.)

CSP has `require-trusted-types-for 'script'` (`web.rs:88`) and `add4345` has no `trustedTypes.createPolicy`. Assigning `script.src` at runtime is a Trusted Types sink and no policy is added in 0.2.1. Mount the DOM lazily, not the script. Guide `security` §3.3.

## Accessibility note

Classic is a pointer-first canvas with its own `tabindex="0"` focus target. It keeps its v0.2.0 behaviour; the accessible path is Lanes/List. Nothing in Classic may rely on colour alone beyond what v0.2.0 had; new text (turn labels) stays as is.

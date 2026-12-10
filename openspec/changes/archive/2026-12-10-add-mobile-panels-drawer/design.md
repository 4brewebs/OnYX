Design mocks: [06](../../../design/add-mobile-panels-drawer/06-movil-drawer.png), [06b](../../../design/add-mobile-panels-drawer/06b-movil-plegado.png).

## Decisions

- **Pattern.** A drawer is always a `<dialog>` opened with `showModal()`, `autofocus` on the close button, native inertness (guide `navigation-drawer`; `dialog`, `light-dismiss-a-dialog`). `closedby="any"` with the fallback already in `app.js:185-201`.
- **Moving the aside.** `appendChild` is enough because the aside is not in the top layer (guide `persistent-top-layer-ui`: `moveBefore()` only for open top-layer elements). The drawer is closed before the move.
- **Breakpoint.** `matchMedia('(min-width: 60rem)')` `change` event. No `resize` listener, no polling.
- **Button semantics.** Narrow: `aria-haspopup="dialog"`, no `aria-expanded`. Wide: disclosure with `aria-expanded` (see `add-collapsible-side-panels`).
- **Scroll lock and size.** `dvh`/`dvw` sizing; background scroll blocked while open (guide `prevent-page-scroll-under-modal-dialog`). Container queries inside panels (guides `size-aware-styling`, `responsive-design`).
- **Alerts while open.** The drawer's `[data-sr]` receives announcements (guide `accessibility`: do not write into inert DOM).

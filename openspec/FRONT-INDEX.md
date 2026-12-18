# FRONT-INDEX — PWA 0.2.1 (Vitral)

Fecha: 2026-12-06. Base de código leída: `add4345`. Fuentes: SDD-P rev 4 y SDD-G rev 5 (documentos de diseño de Vitral, no incluidos en el repo; todo lo normativo está en los cambios de `openspec/changes/`). Formato: OpenSpec `@fission-ai/openspec@2.3.0` (`openspec/config.yaml`, sin `project.md`). Todo va a la rama `develop`. Nadie toca código: estos cambios se evalúan y se avisa.

Validación: `npx -y @fission-ai/openspec@2.3.0 validate --all --strict` en la raíz del repo, sin colisión de capabilities.

Regla de dependencias: la línea `Depends on` de cada `proposal.md` es la fuente de verdad; esta tabla la copia. Si alguna vez no coinciden, manda la proposal.

Mocks y capturas: `design/README.md` (índice). Cada cambio con mock tiene su carpeta `design/<id>/` con PNG y `ASSETS.md`; los mocks compartidos viven en el cambio principal y los demás enlazan.

## 1. Tabla de cambios (23)

| # | Cambio (id) | Capability | Reemplaza el esqueleto de Lince | Mock propio | Depende (front) | Depende (servidor, ids de Lince) |
| -: | :-- | :-- | :-- | :-- | :-- | :-- |
| 1 | `add-front-test-fixtures` | `front-test-fixtures` | (transversal) | — | — | `add-front-browser-tests-chrome` |
| 2 | `add-ui-state-storage` | `ui-state` | `collapsible-panels` | — | — | — |
| 3 | `add-announce-queue` | `announcements` | `collapsible-panels` | — | — | — |
| 4 | `add-collapsible-side-panels` | `side-panels` | `collapsible-panels` | 01, 02 | 2, 3 | — |
| 5 | `add-session-popover` | `session-menu` | `collapsible-panels` | — | 3, 4 | — |
| 6 | `add-mobile-panels-drawer` | `panels-drawer` | `collapsible-panels` | 06, 06b | 3, 4 | — |
| 7 | `add-topbar-conditional-chips` | `topbar-chips` | `collapsible-panels` | — | 3, 4, 5 | — |
| 8 | `add-chat-actions-menu` | `chat-actions` | `collapsible-panels` | — | 5 | — |
| 9 | `add-forced-open-alerts` | `forced-open` | `collapsible-panels` | — | 3, 4, 6, 7 | — |
| 10 | `update-chat-watchdog-timeout` | `chat-connection` | `collapsible-panels` | — | 3 | — (ping de 5 s ya existe) |
| 11 | `add-workspace-chat-block` | `chat-workspace-disk` | `workspace-chat-block` | 03 | 1, 3, 4 | `serve-workspace-panel-asset`, `add-workspace-status-endpoint` (crea `workspace-view`), `add-workspace-diff-endpoint`, `add-workspace-sse-event`, `add-workspace-refresh-triggers`, `add-workspace-tick-view`, `add-last-run-state` |
| 12 | `add-graph-layout-model` | `graph-model` | `graph-lanes` | — | 1 | `serve-graph-layout-asset`, `add-graph-topology-fields` (R-G1..R-G5) |
| 13 | `add-graph-lanes-grid` | `graph-lanes` | `graph-lanes` | 04, 07, 08 | 1, 2, 12 | `add-graph-topology-fields`, `harden-graph-sse-stream` (R-G10), `add-workspace-sse-event` |
| 14 | `add-graph-run-grouping` | `graph-grouping` | `graph-lanes` | — | 12, 13 | `add-graph-topology-fields` (R-G1..R-G3) |
| 15 | `add-graph-inspector-shared` | `graph-inspector` | `graph-lanes` | — | 12, 13 | — |
| 16 | `add-graph-zoom-levels` | `graph-zoom` | `graph-lanes` | — | 13, 14 | — |
| 17 | `add-graph-list-view` | `graph-list` | `graph-list-view` | 09 | 12, 13, 14, 15 | `add-graph-topology-fields` |
| 18 | `add-graph-classic-module` | `graph-classic` | `graph-classic-mode` | — | 1, 13, 15 | `serve-graph-classic-asset` |
| 19 | `add-graph-view-switcher` | `graph-views` | `graph-list-view` + `graph-classic-mode` (parte del conmutador) | 05 | 2, 13, 15, 16, 17, 18 | — |
| 20 | `add-graph-inspector-neighbors` | `graph-neighbors` | `graph-lanes` | — | 12, 15 | `add-graph-topology-fields` (aristas, baseline `graph-topology`) |
| 21 | `update-graph-sse-reconnect` | `graph-stream-client` | `graph-lanes` | — | 12, 15 | `harden-graph-sse-stream` (R-G6, R-G7, R-G8, R-G10), `add-graph-topology-fields` (R-G9) |
| 22 | `add-graph-live-render-budget` | `graph-performance` | `graph-lanes` | — | 12, 13, 21 | `add-graph-topology-fields` (R-G9) |
| 23 | `polish-pwa-visual-design` | `visual-polish` | — (capa estética sobre 0.2.1) | 01, 02, 04, 06b, 08 (actualizados) | 4, 5, 7, 8, 13 | — |

Las rutas, la constante MIME (`application/javascript; charset=utf-8`), el `include_str!`, las listas de rutas de `web.rs`, las etiquetas `<script>` estáticas y sus tests no están en ningún cambio de Vitral: los entregan `serve-graph-classic-asset`, `serve-graph-layout-asset` y `serve-workspace-panel-asset`, que crean los stubs que mis cambios rellenan.

## 2. Mapa de esqueletos de Lince → ids de este índice

| Esqueleto de Lince | Se sustituye por |
| :-- | :-- |
| `collapsible-panels` | 2, 3, 4, 5, 6, 7, 8, 9, 10 |
| `graph-lanes` | 12, 13, 14, 15, 16, 20, 21, 22 |
| `graph-list-view` | 17 y la mitad del conmutador (19) |
| `graph-classic-mode` | 18 y la otra mitad del conmutador (19) |
| `workspace-chat-block` | 11 |
| (nuevo, no existía como esqueleto) | 1 `add-front-test-fixtures` |

## 3. Orden de implementación recomendado

Orden de Lince (`README-staging.md`), solo lo que toca al front: 1–3 (correcciones del servidor) → 4 `add-workspace-status-endpoint` → 5 `add-workspace-refresh-triggers` → 6 `add-workspace-sse-event` → 7 `add-workspace-diff-endpoint` → 8 `add-workspace-tick-view` → 9 `add-last-run-state` → 10 `add-graph-topology-fields` → 11 `harden-graph-sse-stream` → 12–14 `serve-*-asset` → 15 `add-front-browser-tests-chrome` → 16 documentación (al final).

Orden del front (cada tanda puede empezar cuando su servidor esté fusionado):

1. Tanda 0 (sin servidor nuevo): `add-front-test-fixtures` (necesita 15 de Lince), `add-ui-state-storage`, `add-announce-queue` → `update-chat-watchdog-timeout`.
2. Tanda 1 (paneles): `add-collapsible-side-panels` → `add-session-popover`, `add-mobile-panels-drawer` → `add-chat-actions-menu`, `add-topbar-conditional-chips` → `add-forced-open-alerts`.
3. Tanda 2 (grafo, tras 10, 11 y 13 de Lince): `add-graph-layout-model` → `add-graph-lanes-grid` → `add-graph-run-grouping`, `add-graph-inspector-shared` → `add-graph-zoom-levels`, `add-graph-list-view`, `add-graph-classic-module` (tras 12) → `add-graph-view-switcher` → `add-graph-inspector-neighbors`, `update-graph-sse-reconnect` → `add-graph-live-render-budget`.
4. Tanda 3 (workspace, tras 4–9 y 14 de Lince): `add-workspace-chat-block`.
5. Pulido visual (tras Tandas 1–2): `polish-pwa-visual-design`.
6. Documentación 0.2.1 (Lince 16) cierra todo.

## 4. Grafo de dependencias

Leyenda: `A --> B` = A debe estar antes que B. Los ids de Lince van entre `[...]`.

```
[add-front-browser-tests-chrome] --> add-front-test-fixtures --> (todos los cambios con UI)

add-ui-state-storage --> add-collapsible-side-panels --> add-session-popover --> add-topbar-conditional-chips --> add-forced-open-alerts
add-announce-queue   --> add-collapsible-side-panels
add-collapsible-side-panels --> add-mobile-panels-drawer --> add-forced-open-alerts
add-session-popover --> add-chat-actions-menu
add-announce-queue --> add-session-popover, add-mobile-panels-drawer, add-topbar-conditional-chips, add-forced-open-alerts, update-chat-watchdog-timeout

[add-graph-topology-fields] --> add-graph-layout-model, add-graph-lanes-grid, add-graph-run-grouping, add-graph-list-view, add-graph-inspector-neighbors, add-graph-live-render-budget
[serve-graph-layout-asset]  --> add-graph-layout-model --> add-graph-lanes-grid --> add-graph-run-grouping --> add-graph-zoom-levels
add-graph-layout-model, add-graph-lanes-grid --> add-graph-inspector-shared --> add-graph-list-view, add-graph-classic-module, add-graph-inspector-neighbors, update-graph-sse-reconnect
[serve-graph-classic-asset] --> add-graph-classic-module
add-graph-list-view, add-graph-classic-module, add-graph-zoom-levels --> add-graph-view-switcher (también necesita add-ui-state-storage)
[harden-graph-sse-stream]   --> update-graph-sse-reconnect --> add-graph-live-render-budget
(update-graph-sse-reconnect NO depende de [add-workspace-sse-event]: ese cambio solo comprueba también R-G10)

[serve-workspace-panel-asset] --> add-workspace-chat-block
[add-workspace-status-endpoint] (capability workspace-view) --> [add-workspace-refresh-triggers] --> [add-workspace-sse-event] --> add-workspace-chat-block
[add-workspace-status-endpoint] --> [add-workspace-diff-endpoint] --> [add-workspace-tick-view] --> add-workspace-chat-block
[add-last-run-state] --> add-workspace-chat-block
add-announce-queue, add-collapsible-side-panels --> add-workspace-chat-block
add-collapsible-side-panels, add-session-popover, add-topbar-conditional-chips, add-chat-actions-menu, add-graph-lanes-grid --> polish-pwa-visual-design
```

## 5. Dudas de formato y solapamientos

- `config.yaml` (OpenSpec 2.x) en vez de `project.md` heredado; Lince conserva ambos con `config.yaml` como autoridad.
- `add-front-test-fixtures` se renombró desde `add-front-chrome-headless-tests` para no duplicar `add-front-browser-tests-chrome`: Lince es dueño del arnés (Chrome, CDP, nivel H y C, regla de omisión, CI); el front solo pone fixtures, escenarios, perfiles y comprobaciones comunes.
- `shoot.js` (herramienta del diseñador en `design/_mock-src/pwa-0.2.1/`) usa Node y `puppeteer-core`; queda fuera de la cadena de tests del producto (D-12).
- Capability `graph-stream-client` (cliente) para no chocar con la capability base `graph-stream` del servidor.
- Los `.openspec.yaml` llevan `x-owner: vitral`, `x-release: 0.2.1`, `x-source`, igual que los de Lince.

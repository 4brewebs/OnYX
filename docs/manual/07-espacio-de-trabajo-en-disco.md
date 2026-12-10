# 07. Espacio de Trabajo «On disk» en la Web PWA

> 🇬🇧 **[Read this chapter in English](07-workspace-on-disk.md)**

Cuando ejecutas **`openonyx serve`**, la PWA embebida incluye la vista de solo lectura **Workspace · On disk**, pensada para inspeccionar en tiempo real qué archivos ha creado, modificado o borrado el agente respecto a Git sin salir del navegador y sin ejecutar código controlado por el repositorio.

---

## 1. Tres superficies coordinadas (estilo ADE)

La vista **On disk** combina tres piezas ligeras servidas desde `/workspace-panel.js` (Vanilla JS, 0 `innerHTML`, bajo la misma CSP estricta + Trusted Types que `/`):

1. **Bloque inline en el chat (`#ws-current-slot` y `.tick-disk`)**:
   - Un bloque actual `<details class="ws-block ws-current">` situado en un slot fijo entre el historial de mensajes y la tarjeta de actividad en vivo.
   - Bloques históricos `<details class="ws-block tick-disk">` anclados tras la entrada del transcript correspondiente (`anchor_tick`) cuando el servidor emite revisiones en `history[]`.
   - Empiezan siempre **colapsados**: mientras están cerrados no emiten ninguna petición HTTP; al abrirlos cargan el estado bajo demanda y al cerrarlos destruyen su cuerpo y sus diffs del DOM.
2. **Panel lateral estilo IDE/ADE (`#panel-workspace`, `On disk`)**:
   - Ubicado en la barra lateral de paneles (y en el drawer modal móvil `< 60rem`), debajo de **Live Plan**, con estado abierto/cerrado persistido en `onyx.ui.v1` (cerrado por defecto).
   - Su badge de cabecera (`Clean`, `4 files (+18 −3)`, `Unavailable`) se actualiza en vivo al llegar `event: workspace` sin peticiones adicionales.
   - Al abrir el sidebar y desplegar el panel, agrupa los cambios en dos secciones colapsables:
     - **`Tracked`**: cambios conocidos por Git, distinguiendo con código visual + letra + etiqueta accesible:
       - **Verde** (`A` / `M` / `D` *staged*): añadidos o con cambios en el índice (`git add`).
       - **Rojo** (`M` / `D` / `T` *unstaged*): modificados, borrados o cambiados de tipo sin *stage*.
     - **`Untracked`**: archivos nuevos sin seguimiento, en **blanco / neutro** (`U`).
   - Dentro de cada grupo se construye el **árbol real de carpetas desde la raíz** (solo con los archivos tocados, sin navegar por todo el repo), con *compact folders* estilo VS Code / Zed (las cadenas de carpetas únicas sin archivos intermedios se compactan como `open-onyx/src`; las bifurcaciones se anidan), cajas de carpeta CSS y líneas guía verticales. Cada hoja muestra en una sola línea el nombre del archivo y sus conteos `+N −M`.
3. **Modal inspector de diff (`#ws-diff-dialog`)**:
   - Al pulsar cualquier archivo hoja del árbol lateral —o el botón **Inspect** dentro de un diff inline del chat— se abre un `<dialog closedby="any">` amplio con badge de estado Git, nombre de archivo, ruta completa relativa al workspace, conteos, botones **`← Prev` / `Next →`** (siguiendo el orden visual del árbol) y diff con scroll cómodo.
   - Al cerrarlo (`✕`, `Esc` o clic fuera) aborta peticiones en curso, vacía su DOM y devuelve el foco al elemento que lo abrió.

> [!NOTE]
> Las vistas de **subagente** (`focused.is_root === false`) ocultan tanto los bloques inline como el panel lateral **On disk**, ya que los subagentes trabajan en worktrees aislados y esta vista refleja el workspace raíz en disco.

---

## 2. Endpoints HTTP y evento SSE

Todas las rutas heredan la autenticación de `openonyx serve` (cookie `HttpOnly` o `Authorization: Bearer`) y la guardia CSRF de Fetch Metadata / `Origin` (peticiones `cross-site` con cookie se rechazan con `403`).

| Recurso | Descripción |
| --- | --- |
| `GET /api/v1/workspace/status` | Devuelve el estado en caché (`schema: "onyx.web.workspace.v1"`, `boot`, `rev`, `view`, `view_id`, `available`, `reason`, `base`, `files[]`, `total`, `truncated`, `hidden`, `limits`). Nunca incluye contenido de archivos ni diffs. |
| `GET /api/v1/workspace/status?fresh=1` | Fuerza un recálculo inmediato (espera hasta `6 s`; si expira, devuelve la última instantánea válida). |
| `GET /api/v1/workspace/status?tick=N` | Reconstruye el estado aproximado en el tick pasado `N` a partir del primer checkpoint registrado con `tick > N` (`view.kind: "tick"`, `resolved_tick`, `approx`, `source: "checkpoint"`, caché LRU de 8, `size: null`). Devuelve `live` si `N >= present` sin checkpoint posterior, `no_checkpoint` si no hay checkpoint posterior en el pasado, `tick_unavailable` sin depurador, y `400 bad_tick` si `N` no es entero sin signo. |
| `GET /api/v1/workspace/diff?path=P&rev=R` | Devuelve el diff unificado de un único archivo miembro de la revisión `R` (`diff` empieza en el primer `@@`, sin cabeceras `diff --git`/`index`/`---`/`+++`), `redacted: true|false` y `truncated: true|false`. Devuelve `400` si falta/falla `path` o `rev`, `404` si el archivo no está en el conjunto de cambios, `409` si `rev` quedó obsoleto y `503` (`Retry-After: 1`) si Git del panel está ocupado. Con `&tick=N` (en lugar de `rev`) devuelve el diff histórico del checkpoint resuelto para `N`. |
| `event: workspace` (en `/api/v1/events`) | Evento SSE sin rutas ni contenidos (`boot`, `rev`, `available`, `reason`, `summary`, `history[]` con `anchor_tick`). Se emite al conectar, tras herramientas de escritura del agente raíz, tras `/rewind` / `/undo` y como máximo una vez por segundo en cambios de tick. **Cero polling** (`setInterval`). |
| `GET /api/v1/state` (`last_run`) | Campo aditivo `last_run` en `onyx.web.state.v1` (`null` o `{ run_id, source, is_test, state, command, exit_code, tick, excerpt }`), derivado de la memoria del agente raíz: marcadores `[verify: PASS|FAIL|BLOCKED]`, comandos `shell_exec` declarados en reglas confiadas `[[verify.rules]]`, o último `shell_exec` genérico (`is_test: false`) si no hay reglas. Sigue `/rewind` y el cursor congelado de *TimeFreeze* con 0 I/O y redacta secretos del `excerpt` como `██ redacted`. |
| `GET /workspace-panel.js` | Activo estático público embebido (`application/javascript; charset=utf-8`), cargado con `<script defer>` antes de `/app.js`. |

Cada entrada de `files[]` incluye: `path`, `status` (`added` | `modified` | `deleted` | `type_changed`), `kind` (`text` | `binary` | `symlink` | `too_large`), `size`, `added`, `removed`, `fp` (huella `blake3` de 16 hex), `untracked` (`bool`) y `staged` (`bool`).

---

## 3. Seguridad, redacción y constantes

- **Git endurecido y solo lectura**: el panel ejecuta `git` con entorno limpio (`env_clear()`), `GIT_OPTIONAL_LOCKS=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` (`NUL` en Windows) y `-c core.fsmonitor=false -c core.untrackedCache=false -c diff.external= -c color.ui=false`. Nunca ejecuta hooks/filtros del repo ni escribe `.git/index`.
- **Rutas sensibles ocultadas**: los archivos que parecen secretos (`.env*`, claves privadas, etc.), ignorados por política de OnYX, denegados por `fs_read` o con rutas no UTF-8 nunca aparecen en `files[]`; solo se contabilizan en `hidden`.
- **Redacción obligatoria en servidor**: cada línea de diff pasa por `scrub_secrets` antes de serializarse. Cualquier secreto detectado se sustituye por el token exacto `██ redacted` (`redacted: true`), la UI muestra el banner `Secrets redacted in this view` y envuelve cada marca en `<span class="ws-redacted" aria-label="redacted">`.
- **Sin seguimiento de symlinks ni bloqueo en FIFOs**: los enlaces simbólicos se clasifican como `symlink` sin leer su destino; tuberías/sockets se clasifican sin abrirlos.
- **Archivos grandes**: los archivos **untracked** mayores de `256 KiB` se marcan `too_large` sin leerse de disco. Los archivos **trackeados** modificados mayores de `256 KiB` siguen mostrando conteos `numstat` y diff real mediante `git diff`, acotado a los topes de diff.

| Constante | Valor |
| --- | --- |
| `MAX_WS_FILES` | `2000` archivos listados por estado |
| `MAX_WS_FILE_BYTES` | `256 KiB` (lectura máxima en archivos untracked) |
| `MAX_WS_DIFF_BYTES` | `64 KiB` por diff |
| `MAX_WS_DIFF_LINES` | `2000` líneas por diff |
| `MAX_WS_LINE_CHARS` | `2000` caracteres por línea (truncada con `… (line truncated)`) |
| `WS_GIT_TIMEOUT_MS` | `5000 ms` por comando `git` del panel |
| `WS_FRESH_WAIT_MS` | `6000 ms` de espera máxima en `?fresh=1` |
| `WS_HISTORY_CAP` | `128` entradas de historial en memoria |
| Caché LRU de diffs en cliente | `16` diffs (invalidado al cambiar `boot` o agente) |

---

## 4. Limitaciones conocidas y trabajo planificado

- **Sin watcher de sistema de archivos (L-1)**: las ediciones hechas fuera del agente se reflejan en el siguiente tick de sesión o al pulsar **Refresh** (`?fresh=1`); una sesión inactiva no genera ticks.
- **Comandos largos y servicios externos (L-2, L-3)**: los efectos de un `shell_exec` largo aparecen al terminar el comando; los cambios de servicios Sprout, en el siguiente tick o con **Refresh**.
- **Base `HEAD` (L-4)**: si el agente o el usuario hace `git commit`, el árbol comparado contra `HEAD` queda limpio. *(Una base `base=session` está planificada para una versión posterior.)*
- **Historial en RAM (L-7)**: `history[]` vive en memoria del proceso `openonyx serve`; al reiniciar el servidor se genera un nuevo `boot` y el historial arranca desde cero.
- **Timeout de Git (L-9)**: si `git` tarda más de `5 s`, el proceso se termina y el bloque muestra estado no disponible (`git_error`).
- **Búsqueda del navegador (L-11)**: `Ctrl+F` solo busca dentro de bloques y archivos que estén abiertos (los cerrados no tienen cuerpo en el DOM).
- **Planificado (aún no integrado en `develop`)**: comparación `base=session`.

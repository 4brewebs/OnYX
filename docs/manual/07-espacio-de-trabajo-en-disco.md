# 07. Espacio de Trabajo «On disk», Glass-Box Graph y Gestor LLM (Web PWA)

> 🇬🇧 **[Read this chapter in English](07-workspace-on-disk.md)**

Cuando ejecutas **`openonyx serve`**, la PWA embebida incluye tres capacidades diseñadas para trabajar con visibilidad total y cero fugas:

1. **Workspace · On disk**: vista de solo lectura para inspeccionar en tiempo real qué archivos ha creado, modificado o borrado el agente respecto a Git sin salir del navegador y sin ejecutar código controlado por el repositorio.
2. **Glass-Box Graph (`/graph`)**: observador visual determinista y aislado del grafo EAV del agente en vivo y en el tiempo, con modos **Lanes** (por defecto), **List** y **Classic**.
3. **Gestor centralizado de LLM (`/llm` y modal `#llm-modal`)**: arranque sin configuración previa (`unconfigured`, sin caer por defecto a Gemini) y configuración en sesión con claves solo en RAM.

---

## 1. Workspace · On disk: tres superficies coordinadas (estilo ADE)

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

## 2. Endpoints HTTP y evento SSE de Workspace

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

- **Git endurecido y solo lectura**: el panel ejecuta `git` con entorno limpio (`env_clear()`), `GIT_OPTIONAL_LOCKS=0`, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` (`NUL` en Windows), `GIT_LITERAL_PATHSPECS=1` y `-c core.fsmonitor=false -c core.untrackedCache=false -c color.ui=false`; cada invocación de `diff` añade además `--no-ext-diff --no-textconv`. Las rutas solicitadas rechazan prefijos de pathspec magic (`:`, `!`, `^`), globs y caracteres de control. Nunca ejecuta hooks/filtros del repo ni escribe `.git/index`. Si `git` no está disponible en `PATH`, `openonyx doctor` emite el aviso `Workspace panel needs git`.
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
| Caché LRU de ticks pasados en servidor | `8` vistas (`WS_TICK_CACHE`) |

---

## 4. Limitaciones conocidas de Workspace · On disk (L-1 a L-12)

- **L-1 — Sin watcher de sistema de archivos**: las ediciones hechas fuera del agente se reflejan en el siguiente tick de sesión o al pulsar **Refresh** (`?fresh=1`); una sesión inactiva no genera ticks.
- **L-2 — `shell_exec` de larga duración**: los cambios producidos por un `shell_exec` largo aparecen cuando el comando termina.
- **L-3 — Servicios Sprout**: las escrituras de servicios lanzados con Sprout se ven en el siguiente tick o al pulsar **Refresh**.
- **L-4 — Base `HEAD` y commits del agente**: si el agente o el usuario ejecuta `git commit`, la vista comparada contra `HEAD` queda vacía. *(La base `base=session` está planificada para `0.2.2`.)*
- **L-5 — Tick pasado aproximado**: la vista histórica `?tick=N` reconstruye el árbol desde el primer checkpoint registrado con `tick > N`; si se ejecutaron efectos no ficheros (como `shell_exec`) entre medias, la respuesta marca `approx: true`.
- **L-6 — Checkpoints sin ref Git**: los checkpoints de árbol Git no crean ninguna referencia Git (`refs/*`); una ejecución posterior de `git gc` puede purgar objetos huérfanos antiguos.
- **L-7 — Historial de bloques en RAM**: `history[]` vive solo en la memoria del proceso `openonyx serve`; al reiniciar el servidor cambia `boot` y el historial arranca vacío.
- **L-8 — `/compact` y `last_run`**: compactar la memoria con `/compact` puede eliminar las entradas de memoria del agente raíz a partir de las cuales se deriva `last_run`.
- **L-9 — Timeout de Git (> 5 s)**: si un comando `git` del panel supera `5 s`, el proceso se termina y el bloque muestra error de Git (`available: false`, `reason: "git_error"`).
- **L-10 — Secretos redactados**: cualquier secreto detectado en diffs o en `last_run.excerpt` se sustituye en servidor por el marcador `██ redacted`.
- **L-11 — Búsqueda del navegador (`Ctrl+F`)**: `Ctrl+F` solo busca dentro de bloques y archivos actualmente abiertos (los cerrados no mantienen contenido en el DOM).
- **L-12 — Latencia de anuncios accesibles**: los anuncios de estado en vivo (`aria-live` / cola de anuncios) pueden diferirse hasta ~`1.2 s` por *debounce* y agrupación.

---

## 5. Visor Glass-Box Graph (`/graph`)

El visor **Glass-Box Graph** es una superficie aislada y de solo lectura de la PWA para inspeccionar el grafo EAV en vivo y en ticks históricos, abierta desde **`Graph ↗`** en la barra superior. Sus activos embebidos (`/graph.html`, `/graph.css`, `/graph-layout.js`, `/graph-classic.js`, `/graph.js`) corren bajo la misma CSP estricta + Trusted Types sin imports cruzados con la PWA de chat.

> [!NOTE]
> Este apartado documenta el **visor web `/graph`** de `open-onyx`. Para la arquitectura interna del grafo `WorldGraph` del soul (`onyx-soul`), consulta [`docs/world-graph.md`](https://github.com/4brewebs/OnYX/blob/main/docs/world-graph.md).

### 5.1 Tres modos de vista y zoom semántico

La barra de herramientas ofrece un selector de tres modos exclusivos montados dentro de `#gb-stage` (persistido en `onyx.ui.v1` bajo `graphView`):

1. **`Lanes` (por defecto)**: parrilla 2D estilo DAW (`role="grid"`, **cero `<svg>`** dentro de `#gb-grid`) con filas por `(lane, agent)` (agente raíz primero), eje temporal ordinal comprimido con marcas de huecos, hitos y `now`, agrupación de rachas uniformes (`K = 5` llamadas/`say` consecutivos colapsados en celdas apiladas, rompiendo en estados de atención e hitos), y **Concept Shelf** colapsable de 4 categorías con filtro activo único.
   - **Zoom semántico en 3 niveles** (`onyx.graph.v1.zoom`): `Z1` (`3.25rem`, vista panorámica), `Z2` (`7.5rem`, por defecto) y `Z3` (`12rem`, detalle amplio), controlable desde los botones de zoom, `Ctrl`/`Cmd`+rueda o *pinch* de 2 dedos preservando el ancla horizontal.
   - **Presupuesto de render en vivo**: en frames grandes (hasta 2.000 conceptos / 660 columnas), Lanes aplica una ventana horizontal de render manteniendo el DOM vivo `<= 2500` nodos, conservando `aria-colcount` / `aria-colindex` reales y saltos de teclado `End` / `Ctrl+Home`.
2. **`List`**: lista cronológica nativa (`<section>` / `<ol>`) con ventana de render `±80` filas, ideal para lectura lineal y lectores de pantalla.
3. **`Classic`**: el diagrama SVG de 3 columnas (Workspace·Files / Agents / Memory + Tools) servido en `/graph-classic.js`, con pan/zoom sobre canvas y aristas Bézier dirigidas.

### 5.2 Inspector compartido, vecinos y Time-Travel

- **Inspector compartido con puerta de firma**: al seleccionar cualquier nodo en Lanes, List o Classic se abre el inspector (`22rem` lateral en escritorio `>= 48rem`; `<dialog id="gb-insp-sheet">` en móvil), cargando en paralelo `GET /api/v1/graph/concept/{id}` (y el par Call/Result cuando aplica) con peticiones cancelables, 0 mutaciones DOM ante frames SSE sin cambios y aviso honesto si el nodo ya no existe en el frame actual.
- **Vecinos (`#gb-neighbors`)**: muestra relaciones a distancia 1 con tope de 8 elementos, botón `"Show N more"` y salto directo al vecino en la vista activa.
- **Scrubber temporal y mutaciones selladas**: los hitos del vault (`GET /api/v1/graph/milestones` y `event: milestones`) permiten inspeccionar cualquier tick histórico vía `GET /api/v1/graph/tick/{n}` sobre un grafo temporal (0 mutaciones al host vivo). **`Rewind`** y **`Fork`** siempre piden confirmación mediante `<dialog id="gb-confirm">` y pasan por `POST /api/v1/command` (`/rewind N` y `/fork onyx-graph-tN`).

### 5.3 Campos aditivos de topología y stream SSE endurecido

Bajo el esquema `onyx.graph.topology.v1`, cada `GraphNodeSummary` mantiene todos los campos legados (`kind`, `lane`, `label`, `state`, `badges`, `edges`) y añade campos aditivos para el modelo de carriles:

- En nodos de memoria: `mem_kind` (`call` | `observe` | `say` | `denied` | `tool_error` | `user` | `system` | `other`), `mem_seq`, `mem_tick`, `mem_tool` (primer token saneado `<= 64` caracteres en `call`) y `mem_agent` (propietario `agent.has_memory`).
- En nodos de agente: `is_root` (`bool`).

El stream `GET /api/v1/graph/events`:
- Envía `retry: 3000` una vez al abrir la conexión y solo emite eventos de la lista permitida `{topology, ping, milestones}`.
- Mantiene un tope RAII de **4 pestañas `/graph` concurrentes**: la 5.ª recibe `429 Too Many Requests` con cabecera `Retry-After: 3` y cuerpo JSON `{"error":"too_many_subscribers","message":...,"retry_after":3}`.
- El cliente usa un temporizador *one-shot* de liveness de `45 s` (**0 `setInterval`**), reconexión con *backoff* exponencial + *jitter* (`1..30 s ±20%`), sonda `401` antes de reintentar, tope tras 3 fallos rápidos y agrupación de ráfagas por `requestAnimationFrame`.

### 5.4 Limitaciones conocidas de Glass-Box Graph (L-11, L-13, L-14)

- **L-11 — `Ctrl+F` solo busca en lo montado**: en Lanes y List, `Ctrl+F` solo encuentra texto de las filas/celdas dentro de la ventana de render actual y rachas expandidas.
- **L-13 — Omisión de frames idénticos (R-G6)**: `publish_live_graph` omite republicar frames byte-idénticos en el mismo tick sin incrementar `version` ni despertar suscriptores SSE.
- **L-14 — Retardo de `event: milestones` hasta 15 s**: cuando el grafo está en reposo sin nuevos ticks, la detección de cambios en hitos del vault por el stream SSE se comprueba en la cadencia de `ping` y puede tardar hasta **15 s**.

---

## 6. Gestor centralizado de LLM (TUI y Web PWA)

`openonyx serve` y `openonyx chat` pueden arrancarse **sin proveedor, perfil ni API key configurados** (ya no se asume Gemini por defecto; los modos *headless* `run` y `bench` siguen requiriendo un objetivo LLM resuelto):

- **Estado inicial `unconfigured`**: mientras no haya objetivo configurado, los turnos devuelven un aviso accionable con **0 sockets y 0 tráfico de red**. En la PWA aparece el banner `#llm-unconfigured-banner` y el modal `#llm-modal` se abre una vez automáticamente; en la TUI se abre el overlay `/llm` (también accesible con `/llm`, `/setup` o `"LLM setup (/llm)"` en `Ctrl+K`).
- **Configuración en sesión fuera del grafo**: la PWA envía los cambios mediante `POST /api/v1/llm/config` (autenticado y protegido por CSRF, completamente separado de `POST /api/v1/command`), con acciones `configure`, `select_profile`, `save_profile` y `delete_profile`. Ningún ajuste de proveedor o clave entra en los ticks, snapshots ni transcripciones `ONYXTR2`.
- **Claves estrictamente en RAM**: las API keys introducidas en el formulario viven únicamente en la memoria del proceso activo (`LlmKeySource::SessionMemory`), no aparecen nunca en `GET /api/v1/state` (que solo expone `llm_configured`, `llm_api_base` y `llm_has_key`), no se escriben en disco y se limpian al cerrar la sesión o el overlay.
- **Guardado opcional de perfiles sin secretos**: al guardar un perfil desde la UI o la TUI se escriben de forma atómica **solo metadatos no secretos** (`id`, `provider`, `model`, `effort`, `api_base`, `api_key_env`) en el archivo global del usuario `~/.onyx/config.toml` — nunca se guarda `api_key` y nunca se modifica el `.onyx/config.toml` del repositorio.

---

[← 06. Referencia CLI y Troubleshooting](06-referencia-cli-y-troubleshooting.md) · [Índice](index.md)

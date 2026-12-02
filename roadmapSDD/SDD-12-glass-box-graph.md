# SDD-12: Glass-Box Graph — Observador Visual Lazy del Grafo EAV (`/graph`)

| Campo | Valor |
| --- | --- |
| **ID** | `SDD-12` *(nuevo; preserva intacto `SDD-11` LSP/web-tools/MCP-serve)* |
| **Estado** | **Definitivo — listo para Fase 1** |
| **Alcance de crates** | `open-onyx` (`src/graph_proj.rs` `[NEW]`, `src/web.rs`, `src/session.rs`, `src/main.rs`, `web/`) |
| **Crates intocables** | `onyx-core`, `onyx-soul`, `onyx-soul-agents`, `onyx-scent`, `onyx-workspace` |
| **Dependencias nuevas** | **0** (`Cargo.toml` y `Cargo.lock` intactos; 0 Node/npm/Vite/Svelte; 0 `tokio`) |
| **Rama sugerida** | `feat/sdd-12-glass-box-graph-lazy-viewer` |

---

## 1. Resumen Ejecutivo y Motivación

El diferenciador técnico de `openOnyx` es su arquitectura interna: grafo EAV determinista (`AgentGraph`), *time-travel* no destructivo (`snapshots.onyxpack`, `/rewind`, `/fork`), impacto AST (`onyx-scent`) y subagentes aislados. Hoy ese motor solo es visible en volcados textuales de `openonyx inspect --json`.

Este documento especifica **Glass-Box Graph (`/graph`)**: un observador visual aislado servido bajo el **mismo puerto y sesión autenticada** de `openonyx serve`, que se enciende en caliente al abrir `/graph` y se apaga al cerrarlo.

Restricciones de diseño:

1. **Coste cero en reposo:** mientras no haya suscriptores activos en `/graph`, el servidor no recorre `GraphView`, no serializa nada y no retiene caché de grafo en RAM.
2. **Binario único 100 % Rust:** frontend en **Vanilla JS + SVG + CSS** embebido con `include_bytes!`, CSP estricta y funcionamiento 100 % offline, compatible tanto con escritorio como con PWA instalada en smartphone.
3. **Observación pura y cero endpoints de escritura nuevos:** ver el grafo no muta `AgentGraph`, no consume ticks y no altera `ONYXTR2`. Las acciones explícitas (`/rewind`, `/fork`) reutilizan el túnel existente `POST /api/v1/command`.

---

## 2. Objetivos y No-Objetivos

### Objetivos

* **Proyector puro sobre `&dyn GraphView`:** explotar `query(&[])` (conceptos vivos en orden ascendente) y `props()`/`links()` (nombres de atributo ya ordenados) sin requerir `AttrRegistry` ni referencia mutable al grafo.
* **Suscripción *lazy* con guarda RAII:** seguir la misma disciplina de contadores atómicos existentes en `WebHub` (`sse_clients`, `conn_active`) con tope duro de 4 suscriptores y limpieza automática en `Drop`.
* **Cold-start consistente con `SDD-07`:** usar el mismo patrón que `time_scrub_dirty` (`web.rs:663` + `input_cv` + consumo diferido en `pump_idle`) para entregar la foto inicial en reposo con 0 avances de tick.
* **Topología ligera + detalle cacheado:** emitir ~3–5 KB por tick en SSE y servir `GET /api/v1/graph/concept/{id}` desde la última proyección cacheada en RAM (sanitizada con `scrub_secrets` y acotada a 16 KiB por campo de texto).
* **Layout determinista y responsive (Escritorio + PWA smartphone):** 3 columnas en escritorio, flujo vertical con *bottom sheet* en móvil, navegación adaptativa en `display-mode: standalone` y *Time-Travel Scrubber*.

### No-Objetivos

* No introducir frameworks JS ni *toolchain* Node/Vite.
* No abrir un segundo puerto TCP ni crear nuevos endpoints de escritura HTTP.
* No modificar `onyx-core`, `onyx-soul`, `onyx-soul-agents`, `ONYXTR2` ni el formato `.onyxpack`.
* No permitir edición directa de propiedades EAV desde la interfaz.

---

## 3. Requisitos (`REQ-12.*`)

| ID | Requisito | Criterio de aceptación |
| --- | --- | --- |
| **REQ-12.1** | **Suscripción lazy con guarda RAII** | `WebHub` mantiene `graph_subscribers: AtomicUsize` con tope `MAX_GRAPH_SUBSCRIBERS = 4`. Con valor `0`, `present()` y `pump_idle()` no proyectan ni retienen caché; al caer de `1` a `0`, `Drop` de `GraphSubscriberGuard` limpia `live` y `historical_cache`. |
| **REQ-12.2** | **Cold-start sin fuga de ticks** | Abrir `/graph` con el agente en reposo (`settled`) marca `graph_needs_snapshot` y notifica `input_cv` (mismo patrón que `time_scrub_dirty`); `pump_idle` proyecta y emite la topología actual sin avanzar `host.ticks()`. |
| **REQ-12.3** | **Proyección determinista, pura y acotada** | `graph_proj.rs` solo recibe `&dyn GraphView`, no usa reloj de pared ni `HashMap`, ordena nodos/aristas con `BTreeMap`/`BTreeSet`, aplica presupuesto estructural determinista (`MAX_BADGE_SCAN_CONCEPTS = 2_000`) y ejecuta `scrub_secrets` **antes** de truncar campos `Value::Text` a `16 KiB` en frontera UTF-8. |
| **REQ-12.4** | **Detección exacta de `dedup_stub`** | Se marca el badge `"dedup_stub"` (con `dedup_since_tick: Some(N)`) **únicamente** en nodos de memoria con `agent.mem.kind == "observe"` cuyo `agent.mem.text` contenga el marcador `@TOON v1` `unchanged_since_tick:<N>` inyectado por `fs_read` (`onyx-workspace/src/tools.rs:1010,1034`). |
| **REQ-12.5** | **Topología SSE + Detalle desde caché** | `GET /api/v1/graph/events` emite `event: topology` usando `Arc<str>` fuera del `Mutex`. `GET /api/v1/graph/concept/{id}` sirve el detalle desde la última proyección cacheada (coherente con el último frame SSE, sin tocar el grafo vivo); antes de existir proyección responde `503 Service Unavailable` con `Retry-After: 1`. |
| **REQ-12.6** | **Time-Travel histórico aislado y túnel único** | `GET /api/v1/graph/milestones` lista hitos de `SharedPackStore` + `live_tick`. `GET /api/v1/graph/tick/{n}` y `/concept/{id}?tick={n}` importan el snapshot en un `WorldGraph` temporal (caché de 1 ranura). `/rewind N` y `/fork` reutilizan exclusivamente `POST /api/v1/command` con paridad TUI (ruta inmediata) y respeto a `WebCommandRejection::TimeFrozen` → `409 Conflict`. |
| **REQ-12.7** | **Seguridad, escritorio y PWA móvil** | Todas las rutas `/api/v1/graph/*` exigen autenticación (cookie o `Bearer`); CSP estricta en `/graph`; tope 4 SSE (`429`). Navegación adaptativa: nueva pestaña en escritorio; misma ventana con `← Chat` hacia `/` en PWA `standalone`/móvil (preservando viewport y cookie en iOS), layout vertical bajo 768 px con *bottom sheet*, y cierre de `EventSource` en `pagehide` y `visibilitychange`. |
| **REQ-12.8** | **Invariancia bit a bit e independencia del orden** | (a) Ejecutar la misma sesión con 0 vs. 1 suscriptor activo produce `host.graph().export()` y checksum FNV-1a idénticos. (b) Dos grafos con idénticos `ConceptId` cuyas `props` y `links` se insertan en distinto orden producen JSON idéntico byte a byte. |

---

## 4. Invariantes de Arquitectura y Garantías de Determinismo

### 4.1 Frontera entre observar y actuar

| Acción en `/graph` | Túnel / Ruta | ¿Entra al `EventBus`? | ¿Avanza ticks? | ¿Queda en `ONYXTR2`? |
| --- | --- | --- | --- | --- |
| Abrir/cerrar `/graph`, filtrar, zoom/pan | `GET /api/v1/graph/events` | No | **0** | No |
| Inspeccionar un nodo | `GET /api/v1/graph/concept/{id}` | No | **0** | No |
| Navegar ticks pasados en *scrubber* | `GET /api/v1/graph/tick/{n}` | No | **0** | No |
| Pulsar **Rewind aquí** o **Fork aquí** | `POST /api/v1/command` *(existente)* | Sí | Sí | Sí |

### 4.2 Salvaguardas técnicas

1. **Proyección sin `AttrRegistry`:** `GraphView::query(&[])` devuelve todos los conceptos vivos ordenados por `ConceptId`, y `GraphView::props(id)` / `GraphView::links(id)` exponen los nombres de atributo ya resueltos y ordenados. `graph_proj.rs` no requiere acceso mutable al host ni tablas de `Attr`.
2. **Coste acotado de forma determinista (sin reloj de pared):** en `present()` y `pump_idle()` con `graph_subscribers` mayor que `0`, la complejidad de proyectar es $O(\text{conceptos} \times \text{props})$ (insignificante para cientos de nodos). Para que un grafo masivo nunca penalice el hilo principal sin romper determinismo, `project_graph` aplica dos límites estructurales fijos:
   * Si `total_concepts` supera `MAX_BADGE_SCAN_CONCEPTS` (`2_000`), omite el escaneo textual de badges sobre observaciones y marca `degraded: true` en `GraphTopologySnapshot`.
   * Cada campo `Value::Text` en `GraphConceptDetail` pasa primero por `scrub_secrets` y después se trunca de forma segura por frontera de carácter UTF-8 a `MAX_CONCEPT_TEXT_BYTES` (`16_384` bytes) añadiendo `"… [truncated]"`.
3. **Cero bloqueo de I/O sobre el motor:** `project_graph` se ejecuta fuera de `graph_state.lock()`; el `Mutex` solo se adquiere para reemplazar el `Arc<CachedGraphProjection>`. Cada hilo SSE clona el `Arc<str>`, suelta el `Mutex` y escribe al socket TCP fuera del lock.
4. **Tick real del motor:** `session_tick: Arc<AtomicU64>` actualizado por `run_session` con `host.ticks()` tras cada `step_with` y `apply_session_action`, eliminando desincronizaciones tras `--resume --tick` o `/rewind`.
5. **Paridad de `/rewind` y congelación temporal (`409`):** desde `/graph`, `/rewind N` y `/fork` pasan por `POST /api/v1/command` (heredando autenticación y validación `Sec-Fetch-Site` CSRF). Igual que en TUI (`is_immediate_session_command`), `/rewind` actúa como ruta de escape inmediata sin esperar a la cola de prompts; si el servidor se encuentra bajo congelación temporal (`WebCommandRejection::TimeFrozen`, `web.rs:666-671`), el túnel devuelve `409 Conflict` y `/graph` informa al usuario sin corromper el estado. Si hay una petición LLM en vuelo (`llm_in_flight` mayor que `0`), `run_session` aplica la guardia ya existente emitiendo la nota de sesión correspondiente.

---

## 5. Diseño Detallado del Backend

### 5.1 Nuevo módulo puro: `open-onyx/src/graph_proj.rs` `[NEW]`

```rust
// open-onyx/src/graph_proj.rs — Pure, deterministic read-only projection of `GraphView`
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use onyx_soul_agents::GraphView;
use serde::Serialize;

pub const GRAPH_TOPOLOGY_SCHEMA: &str = "onyx.graph.topology.v1";
pub const MAX_BADGE_SCAN_CONCEPTS: usize = 2_000;
pub const MAX_CONCEPT_TEXT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct GraphTopologySnapshot {
    pub schema: &'static str,
    pub tick: u64,
    pub mode: &'static str, // "live" | "historical"
    pub total_concepts: usize,
    /// True when `total_concepts > MAX_BADGE_SCAN_CONCEPTS` and text badge scanning was skipped.
    pub degraded: bool,
    pub nodes: Vec<GraphNodeSummary>,
    pub edges: Vec<GraphEdgeSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphNodeSummary {
    pub id: u64,
    /// "workspace" | "file" | "agent" | "tool" | "mem_call" | "mem_observe" | "other"
    pub kind: &'static str,
    /// Deterministic columnar lane: 0 (workspace/files), 1 (agents), 2 (memory/tools)
    pub lane: u8,
    /// Single-line secret-scrubbed label (max 64 chars)
    pub label: String,
    pub state: Option<String>,
    pub mem_seq: Option<u64>,
    pub mem_tick: Option<u64>,
    /// Populated when `kind == "mem_observe"` matches `unchanged_since_tick:<N>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup_since_tick: Option<u64>,
    /// Deterministic sorted badges: "dirty", "approval_pending", "requires_approval", "dedup_stub"
    pub badges: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct GraphEdgeSummary {
    pub src: u64,
    pub rel: String,
    pub dst: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphConceptDetail {
    pub id: u64,
    pub tick: u64,
    pub truncated: bool,
    pub props: BTreeMap<String, serde_json::Value>,
    pub links: Vec<GraphEdgeSummary>,
}

pub struct CachedGraphProjection {
    pub tick: u64,
    pub topology_json: Arc<str>,
    /// Pre-scrubbed, 16 KiB-capped detail JSON indexed by ConceptId.
    pub details: BTreeMap<u64, Arc<str>>,
}
```

#### Reglas deterministas de clasificación y extracción de `dedup_stub`

* **Carril `0` (Workspace y archivos):**
  * `"workspace"`: posee claves `ws.llm.*`, `ws.mode`, `ws.plan.*` o `ws.services.*`.
  * `"file"`: posee `ws.file.path`. Añade badge `"dirty"` si `ws.file.dirty == true`.
* **Carril `1` (Agentes):**
  * `"agent"`: posee `agent.name`. `state` toma `agent.state`; añade `"approval_pending"` si `agent.pending_tool` es no vacío.
* **Carril `2` (Memoria y herramientas):**
  * `"tool"`: posee `agent.tool.name`. Añade `"requires_approval"` si es destino de al menos una arista `agent.requires_approval`.
  * `"mem_call"` / `"mem_observe"`: posee `agent.mem.kind`.
  * **Detección exacta de `dedup_stub` (`REQ-12.4`):** solo cuando `!degraded && kind == "mem_observe"`, escanea `agent.mem.text` buscando el prefijo literal `"unchanged_since_tick:"` seguido de dígitos ASCII (`u64::from_str`). Si coincide con `<N>`, añade `"dedup_stub"` a `badges` y fija `dedup_since_tick = Some(N)`. Sin regex, determinista y sin falsos positivos en `call` o `result`.
* **Ordenación y sanitización:**
  * `props` en `GraphConceptDetail` van en `BTreeMap`; cada `Value::Text` pasa por `scrub_secrets` **antes** de truncarse en frontera de carácter UTF-8 a `MAX_CONCEPT_TEXT_BYTES` (`16_384` bytes), marcando `truncated = true` si se recortó algún campo.
  * `nodes` ordenados por `id`; `edges` recogidas en `BTreeSet` (orden `(src, rel, dst)` sin duplicados); `badges` deduplicados y en orden fijo.

### 5.2 Estado aislado y guarda RAII en `open-onyx/src/web.rs`

Campos añadidos a `WebHub` (aislados de `HubState` y `state_cv`, siguiendo el patrón de `sse_clients` / `conn_active` / `time_scrub_dirty`):

```rust
pub const MAX_GRAPH_SUBSCRIBERS: usize = 4;
const GRAPH_SSE_KEEPALIVE_SECS: u64 = 15;

struct GraphHubState {
    version: u64,
    live: Option<Arc<CachedGraphProjection>>,
    /// 1-slot historical cache for scrubber inspection; cleared when subscribers reach 0.
    historical_cache: Option<(u64, Arc<CachedGraphProjection>)>,
}

// Fields added to `WebHub`:
graph_subscribers: AtomicUsize,
graph_needs_snapshot: AtomicBool,
graph_state: Mutex<GraphHubState>,
graph_cv: Condvar,
session_tick: Arc<AtomicU64>,
snapshot_store: Option<SharedPackStore>,
```

* **`GraphSubscriberGuard::try_acquire(hub)`:** bucle CAS sobre `graph_subscribers` rechazando cuando alcanza `MAX_GRAPH_SUBSCRIBERS` (`4`). Al adquirir, fija `graph_needs_snapshot.store(true, Ordering::Release)` y llama a `input_cv.notify_all()` (idéntico al patrón `time_scrub_dirty` en `web.rs:663`).
* **`Drop for GraphSubscriberGuard`:** decrementa `graph_subscribers`; si `prev == 1`, adquiere `graph_state.lock()`, re-verifica `graph_subscribers.load(Ordering::Acquire) == 0` dentro del lock y limpia `g.live = None; g.historical_cache = None;`.
* **`WebDriver::present`:** si `graph_subscribers.load(Ordering::Acquire)` es mayor que `0`, limpia `graph_needs_snapshot` y llama a `publish_live_graph(graph)` (proyecta fuera del lock y hace swap del `Arc` bajo lock + `graph_cv.notify_all()`).
* **`WebHandle::pump_idle`:** si `graph_needs_snapshot.swap(false, Ordering::AcqRel)` es `true` y `graph_subscribers.load(Ordering::Acquire)` es mayor que `0`, llama a `publish_live_graph(graph)` sin avanzar ticks.
* **`Drop for WebDriver`:** añade `self.hub.graph_cv.notify_all();`.

### 5.3 Contratos HTTP y SSE (0 endpoints de escritura nuevos)

Todas las rutas `/api/v1/graph/*` pasan por el bloque existente `is_authenticated(req, hub)` (`web.rs:1600`).

| Método y Ruta | Respuesta | Comportamiento y códigos de error |
| --- | --- | --- |
| `GET /graph` | `200 text/html` | Sirve `open-onyx/web/graph.html` embebido con las cabeceras CSP estrictas de `/`. |
| `GET /graph.js`, `GET /graph.css` | `200 text/javascript` / `text/css` | Assets embebidos vía `include_bytes!`. |
| `GET /api/v1/graph/events` | `200 text/event-stream` | Adquiere `GraphSubscriberGuard::try_acquire` (`429 Too Many Requests` si excede 4). Emite `event: topology\ndata: {json}\n\n` al cambiar `version` y `: keepalive\n\n` cada 15 s. Escribe `Arc<str>` fuera del lock. |
| `GET /api/v1/graph/concept/{id}` | `200 application/json` | Sin `?tick=`: sirve desde `graph_state.live` (último frame SSE cacheado). Si `live.is_none()` → **`503 Service Unavailable`** con cabecera `Retry-After: 1`. Si el `id` no existe → `404 Not Found`. Con `?tick={n}`: sirve desde `historical_cache` (cargando `n` en `WorldGraph` temporal si hace falta). |
| `GET /api/v1/graph/milestones` | `200 application/json` | Devuelve `{ "live_tick": u64, "milestones": [{ "tick": u64, "tag": String, "stored_bytes": usize }] }` desde `SharedPackStore` (vacío si no hay vault). |
| `GET /api/v1/graph/tick/{n}` | `200 application/json` | Carga el hito `n` en un `WorldGraph::new()` temporal, proyecta con `mode = "historical"`, actualiza `historical_cache` y devuelve `topology_json` (`404` si no existe hito o vault). |
| `POST /api/v1/command` *(ya existente)* | `200` / `409` | Túnel único para `/rewind N` y `/fork <name>` desde el scrubber. Hereda auth, CSRF (`Sec-Fetch-Site`) y `WebCommandRejection::TimeFrozen` → `409 Conflict`. |

---

## 6. Diseño Detallado del Frontend (`open-onyx/web/`)

### 6.1 Punto de entrada en `open-onyx/web/index.html`

Un botón/enlace en la cabecera de la PWA (`id="open-graph-btn"`, `href="/graph"`) sin importar `graph.js` ni `graph.css` en `index.html`. En `app.js` se añade un manejador de 4 líneas para navegación adaptativa (sección 6.5).

### 6.2 Estado unidireccional en `open-onyx/web/graph.js` `[NEW]`

Estado único (`mode`, `connected`, `liveTick`, `viewedTick`, `milestones`, `topology`, `selectedId`, `selectedDetail`, `filters`, `viewport`) actualizado exclusivamente vía `setState(patch)` con redibujado agrupado en `requestAnimationFrame` por 4 zonas independientes (`renderHeader`, `renderSvgCanvas`, `renderInspector`, `renderScrubber`).

Si `GET /api/v1/graph/concept/{id}` devuelve `503` (carrera durante el primer *cold-start*), el cliente reintenta automáticamente una vez tras 350 ms respetando `Retry-After`.

### 6.3 Layout determinista y diagnóstico visual (SVG nativo)

* **Escritorio (ancho mayor o igual a `768px`):** 3 columnas fijas — Columna 0 (`workspace` + `file`), Columna 1 (`agent`), Columna 2 (tarjetas de memoria agrupadas por turno `call → observe` + bloque de `tool`).
* **Aristas Bézier dirigidas:** coloreadas por `rel` (`agent.has_memory`, `agent.has_tool`, `agent.requires_approval`, delegación), resaltando el camino conectado al seleccionar un nodo.
* **Diagnósticos accionables:**
  * `dedup_stub`: borde y badge ámbar indicando el tick de origen (`dedup @t17`), señalando al instante bucles de amnesia en el contexto.
  * `approval_pending` / `requires_approval`: halo oro champán / rojo sobre el agente o herramienta bloqueante.
  * `dirty`: indicador dorado en archivos modificados del workspace.
  * `degraded`: aviso discreto en cabecera si el grafo supera `MAX_BADGE_SCAN_CONCEPTS`.

### 6.4 Barra inferior: *Time-Travel Scrubber*

* Muestra hitos de `/api/v1/graph/milestones` y botón **`● LIVE`**.
* Al mover el *slider* al tick `n`: pasa a `mode = "historical"`, carga `/api/v1/graph/tick/{n}` y mantiene el SSE vivo en segundo plano solo actualizando el indicador `Live: tick X`.
* Botones confirmados **`Rewind to tick N`** y **`Fork from tick N`**: envían `POST /api/v1/command`. Si el servidor responde `409 Conflict` (`TimeFrozen`), se muestra un aviso claro sin salir de la vista.

### 6.5 Adaptación a PWA en Smartphone (`REQ-12.7`)

* **Navegación adaptativa (`display-mode: standalone` / móvil):**
  * En navegador de escritorio (`>= 768px` y no `standalone`), el botón `Graph ↗` abre `/graph` en nueva pestaña (`target="_blank" rel="noopener"`).
  * En smartphone o PWA instalada (`window.matchMedia('(display-mode: standalone)').matches || window.navigator.standalone === true || window.innerWidth < 768`), navega en la **misma ventana** a `/graph` (evita abrir *Custom Tab* / *SFSafariViewController* y perder la cookie `HttpOnly` en iOS).
  * La cabecera de `/graph` incluye un botón **`← Chat`** que navega explícitamente a `/` en la misma ventana, verificando que `<meta name="viewport">` y la cookie de sesión sobreviven intactos a la ida y vuelta.
* **Layout vertical e inspector en *Bottom Sheet*:** bajo `768px`, `computeLayout` ordena los carriles en flujo vertical (`Agentes` → `Memoria colapsada` → `Archivos y Herramientas`) y al tocar un nodo el inspector se despliega como *bottom sheet* sobre la parte inferior sin comprimir el SVG.
* **Ciclo de vida del stream en móvil:** registrar **ambos** listeners:
  * `window.addEventListener("pagehide", closeStream)` (cierre de pestaña o navegación `← Chat` → `/`).
  * `document.addEventListener("visibilitychange", ...)` (al pasar a `hidden`, cierra el `EventSource` para liberar `GraphSubscriberGuard` al instante; al volver a `visible`, reconecta y recupera el estado vía *cold-start*).
* **Interacción táctil:** `touch-action: none` acotado estrictamente al `<svg>` (sin bloquear el scroll del inspector ni del *bottom sheet*) y altura táctil mínima de `44px` en el *slider* del *scrubber*.

---

## 7. Casos Borde y Modos de Fallo

| Escenario | Comportamiento esperado |
| --- | --- |
| **Solicitud a `/concept/{id}` antes del primer frame SSE** | Devuelve `503 Service Unavailable` + `Retry-After: 1`; nunca accede al `AgentHost` vivo. |
| **Texto enorme (`Value::Text`) con secretos en la frontera de 16 KiB** | `scrub_secrets` corre antes del truncado UTF-8 a `16 KiB`; ningún prefijo de secreto llega a la caché RAM. |
| **Grafo gigante (más de 2.000 conceptos)** | Degradación determinista (`degraded: true`, sin escaneo de `dedup_stub`); JSON 100 % reproducible. |
| **5.ª pestaña `/graph` abierta simultánea** | `429 Too Many Requests`; las 4 existentes y el chat siguen intactos. |
| **Dos pestañas abiertas y se cierra una** | `graph_subscribers` pasa de `2` a `1`; la caché y la segunda pestaña continúan sin interrupción. |
| **`/rewind N` pulsado bajo `TimeFrozen`** | `POST /api/v1/command` devuelve `409 Conflict`; `/graph` muestra el motivo sin mutar estado. |
| **PWA iOS navega `/` → `/graph` → `← Chat` (`/`)** | Navegación en la misma ventana; cookie `HttpOnly` y viewport intactos; `pagehide` libera el SSE saliente al instante. |
| **Cierre de `openonyx serve` (`Ctrl+C`) con `/graph` abierto** | `Drop for WebDriver` notifica `graph_cv.notify_all()` y cierra todos los hilos SSE inmediatamente. |

---

## 8. Matriz de Verificación (`TEST-12.*`)

Todos los tests deben pasar en verde bajo:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| Test ID | Requisito | Descripción del test |
| --- | --- | --- |
| **TEST-12.1** | `REQ-12.8a` | **Invariancia determinista bit a bit:** ejecutar la misma transcripción dos veces (0 suscriptores vs. 1 suscriptor conectado a `/api/v1/graph/events` consultando `/concept/{id}` y `/tick/{n}`) y verificar `assert_eq!` en `host.graph().export()` y checksum FNV-1a. |
| **TEST-12.2** | `REQ-12.1` | **Coste cero y limpieza RAII:** con `graph_subscribers == 0`, `present()` mantiene `live == None`; tras adquirir y soltar 2 guardas `GraphSubscriberGuard`, el contador vuelve a `0` y `live`/`historical_cache` quedan en `None`. |
| **TEST-12.3** | `REQ-12.2` | **Cold-start sin fuga de ticks:** con el host en estado `settled`, abrir suscripción SSE, ejecutar `pump_idle` y comprobar recepción de `event: topology` con `host.ticks()` inalterado. |
| **TEST-12.4** | `REQ-12.3`, `REQ-12.4`, `REQ-12.8b` | **Proyector puro (Fase 1):** (a) **Invariancia al orden de inserción:** dos grafos con los mismos `ConceptId` cuyas `props` y `links` se insertan en distinto orden generan JSON byte a byte idéntico; (b) `scrub_secrets` se aplica antes del truncado UTF-8 a 16 KiB (incluso con un secreto colocado justo en el límite de 16 KiB); (c) `dedup_stub` + `dedup_since_tick = Some(17)` solo dispara en `mem_kind == "observe"` y no en `call`; (d) con más de `MAX_BADGE_SCAN_CONCEPTS` conceptos se activa `degraded == true` de forma determinista. |
| **TEST-12.5** | `REQ-12.5` | **Detalle desde caché y `503`:** antes de la primera proyección `/concept/{id}` responde `503` con `Retry-After: 1`; tras proyectar sirve las `props` cacheadas sin encolar nada en `EventBus`, y devuelve `404` para IDs ausentes. |
| **TEST-12.6** | `REQ-12.6` | **Time-Travel aislado y túnel `/command`:** `/milestones`, `/tick/{n}` y `/concept/{id}?tick={n}` leen de `SharedPackStore` en un `WorldGraph` temporal sin mutar el host vivo; `/rewind N` por `POST /api/v1/command` mantiene ruta inmediata y devuelve `409` bajo `TimeFrozen`. |
| **TEST-12.7** | `REQ-12.7` | **Seguridad y límites:** `401` sin auth en `/api/v1/graph/*`, CSP estricta en `GET /graph`, y `429` en la 5.ª suscripción SSE simultánea. |

---

## 9. Plan de Implementación en 4 Fases Atómicas

1. **Fase 1 — Proyector determinista puro (`open-onyx/src/graph_proj.rs`)**
   * Implementar `project_graph(graph: &dyn GraphView, tick: u64, mode: &'static str) -> CachedGraphProjection` usando únicamente `query(&[])`, `props()` y `links()`.
   * Implementar clasificación de carriles, parser sin regex de `unchanged_since_tick:<N>`, orden `scrub_secrets` → truncado UTF-8 `16 KiB`, y límite estructural `MAX_BADGE_SCAN_CONCEPTS`.
   * Añadir batería `TEST-12.4` (incluyendo invariancia al orden de inserción).
   * *Commit:* `feat(web): add deterministic read-only EAV graph projector`
2. **Fase 2 — Infraestructura lazy RAII y endpoints `/api/v1/graph/*` (`web.rs`, `session.rs`, `main.rs`)**
   * Añadir `session_tick: Arc<AtomicU64>` actualizado en `run_session`.
   * Integrar `GraphHubState`, `GraphSubscriberGuard`, *cold-start* vía `graph_needs_snapshot` + `input_cv` en `pump_idle` y las rutas de lectura `/api/v1/graph/{events,concept,milestones,tick}`.
   * Añadir `TEST-12.1`, `TEST-12.2`, `TEST-12.3`, `TEST-12.5`, `TEST-12.6` y `TEST-12.7`.
   * *Commit:* `feat(web): expose lazy RAII graph SSE and cached concept inspection endpoints`
3. **Fase 3 — Visor aislado Vanilla JS/SVG + PWA móvil (`open-onyx/web/graph.*`, `index.html`, `app.js`)**
   * Implementar `graph.html`, `graph.css` y `graph.js` con estado unidireccional, layout determinista dual (3 columnas en escritorio / vertical + *bottom sheet* bajo `768px`), memoria agrupada por turno, pan/zoom táctil, botón `← Chat` hacia `/`, navegación adaptativa en `standalone`, y cierre limpio en `pagehide` + `visibilitychange`.
   * Embeber assets en `web.rs` y añadir `Graph ↗` en `index.html`.
   * *Commit:* `feat(web-ui): add isolated Glass-Box Graph viewer with mobile PWA support`
4. **Fase 4 — Time-Travel Scrubber, integración de túnel `/command` y documentación**
   * Conectar el *scrubber* con `/milestones`, `/tick/{n}`, `?tick={n}` y acciones confirmadas de `/rewind` y `/fork` sobre `POST /api/v1/command` (con manejo de `409 TimeFrozen`).
   * Registrar `SDD-12` y `REQ-12.*`/`TEST-12.*` en `roadmapSDD/TRACEABILITY-MATRIX.md` y actualizar `docs/manual/`.
   * *Commit:* `feat(web-ui): add time-travel scrubber and rewind/fork controls to /graph`

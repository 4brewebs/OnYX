# Guía de uso de openOnyx

> 🇺🇸 **[Read this guide in English (US)](USE_GUIDE.md)** · 📚 **[Manual técnico completo](docs/manual/index.md)**

Guía práctica y de referencia rápida para instalar, configurar y utilizar **openOnyx (`openonyx`)** en el día a día: sesiones interactivas en terminal (TUI), proveedores LLM, seguridad por modos y *sandbox*, *time-travel* con `TimeFreeze`, subagentes en *worktrees* aislados, navegación AST (`onyx-scent`), orquestación de servicios (`sprout.toml`), MCP y servidor web.

---

## 1. Instalación y arranque rápido

Instala el binario `openonyx` (publicado en crates.io; requiere Rust ≥ 1.85 y Git en `PATH`):

```sh
# Instalar globalmente en ~/.cargo/bin
cargo install open-onyx

# O, desde la raíz del repositorio OnYX, compilar en modo release
cargo build --release -p open-onyx
```

Comprueba la instalación y el estado del entorno:

```sh
openonyx --version
openonyx --help
openonyx doctor
```

> **Nota:** Si no has instalado `openonyx` en tu `PATH`, puedes sustituirlo por `cargo run --release -p open-onyx --` (o ejecutar `./target/release/openonyx` en Linux/macOS y `.\target\release\openonyx.exe` en Windows).

### Primera sesión interactiva

El flujo recomendado para empezar con copia automática de seguridad y trazabilidad es `--auto-save`:

**Linux / macOS (`bash`/`zsh`):**
```sh
export GEMINI_API_KEY="tu-api-key"
openonyx chat --auto-save
```

**Windows (`PowerShell`):**
```powershell
$env:GEMINI_API_KEY = "tu-api-key"
openonyx chat --auto-save
```

Con `--auto-save` (o `ONYX_AUTO_SAVE=1`), openOnyx guarda automáticamente las instantáneas (`snapshots.onyxpack`) y la transcripción determinista (`*.tr`) en `.onyx/vault/<YYYYMMDD-HHMMSS>_<modelo>[_<rama>]/` (ignorado en Git).

---

## 2. Proveedores LLM, modelos locales y perfiles

`openonyx` admite tres backends nativos mediante `--provider <gemini|openai|anthropic>`:

| Proveedor | `--provider` | Modelo por defecto | Variable de API key | URL base personalizada |
| --- | --- | --- | --- | --- |
| Google Gemini | `gemini` *(por defecto en headless)* | `gemini-4-hydrogen` | `GEMINI_API_KEY` | `--api-base` / `GEMINI_API_BASE` |
| OpenAI y compatibles | `openai` | `gpt-4o` | `OPENAI_API_KEY` | `--api-base` / `OPENAI_API_BASE` / `OPENAI_BASE_URL` |
| Anthropic | `anthropic` | `claude-sonnet-4-5` | `ANTHROPIC_API_KEY` | `--api-base` / `ANTHROPIC_API_BASE` |

También puedes usar `ONYX_API_KEY` como clave de respaldo común, y definir `ONYX_PROVIDER`, `ONYX_MODEL` y `ONYX_EFFORT` (`low`, `medium`, `high`) en tu entorno.

> **Arranque sin configuración:** `openonyx chat` y `openonyx serve` interactivos arrancan en estado `unconfigured` (0 llamadas de red) si no hay proveedor, perfil `[[llm_profiles]]` disponible ni credenciales; se configuran ahí mismo con `/llm` (TUI) o el modal Web, y la API key vive solo en RAM. `run`/`bench` headless siguen usando Gemini por defecto y exigen un proveedor resuelto.

### Ejemplos rápidos con distintos proveedores

```sh
# Gemini con esfuerzo alto
openonyx chat --provider gemini --model gemini-2.5-pro --effort high --auto-save

# Anthropic con presupuesto explícito de extended thinking (0 o 1024..=60000)
openonyx chat --provider anthropic --model claude-sonnet-4-5 --thinking-budget 8192 --auto-save

# OpenRouter u otro endpoint HTTPS compatible con OpenAI
openonyx chat --provider openai --api-base https://openrouter.ai/api/v1 --model anthropic/claude-sonnet-4 --allow-custom-auth-host --auto-save

# Modelos locales (Ollama, vLLM, LM Studio): no requieren API key en localhost/127.0.0.1
openonyx chat --provider openai --api-base http://localhost:11434/v1 --model qwen2.5-coder:14b --effort low --auto-save
```

> **Seguridad de credenciales:** `--api-base` solo permite `http://` en direcciones *loopback* (`localhost`, `127.0.0.1`, `[::1]`). Para enviar tu API key a un host HTTPS remoto distinto del oficial debes indicar `--allow-custom-auth-host` (o `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`).

### Perfiles LLM reutilizables (`[[llm_profiles]]`)

Puedes declarar perfiles en `.onyx/config.toml` (o `~/.onyx/config.toml`) para alternar en caliente dentro de la TUI sin reiniciar la sesión:

```toml
[[llm_profiles]]
id = "gemini-pro"
provider = "gemini"
model = "gemini-2.5-pro"
effort = "high"

[[llm_profiles]]
id = "local-qwen"
provider = "openai"
model = "qwen2.5-coder:14b"
api_base = "http://localhost:11434/v1"
effort = "low"
```

Campos admitidos en `[[llm_profiles]]`: `id`, `provider`, `model`, `effort`, `api_base`, `api_key_env`. Dentro de la sesión puedes cambiar con `/profile <id>`, `/provider <gemini|openai|anthropic>`, `/model <nombre>` o `/effort <auto|low|medium|high>`.

> **Opt-in de host remoto no oficial:** el `allow_custom_auth_host` para enviar tu API key a un endpoint HTTPS no oficial **no se declara en `config.toml`** (diseño anti-exfiltración: el parser lo rechaza como clave desconocida). Se pasa siempre al arrancar, con `--allow-custom-auth-host` o `ONYX_ALLOW_CUSTOM_AUTH_HOST=1`.

---

## 3. Interfaz TUI (`openonyx chat`)

La interfaz de terminal organiza el trabajo en cinco vistas y atajos de teclado directos.

### Vistas principales (`F1`–`F5`)

| Tecla | Vista / comando equivalente | Contenido |
| --- | --- | --- |
| `F1` | `Chat` (`/view chat`) | Conversación, *streaming* SSE, *diff* de aprobaciones y panel lateral `Live Plan` (si la terminal tiene `>= 100` columnas). |
| `F2` | `Agents` (`/view agents`) | Árbol de agentes activos, subagentes síncronos y trabajos `[bg]` en *worktrees*. |
| `F3` | `Sprout` (`/view sprout`) | Estado en vivo y últimos registros de los servicios declarados en `sprout.toml`. |
| `F4` | `Plan & Diff` (`/view plan`) | Lista de tareas estructurada (`plan_update`) y resumen de cambios pendientes. |
| `F5` | `Timeline` (`/view timeline`) | Historial de *ticks*, hitos en `.onyxpack`, saltos y bifurcaciones de *time-travel*. |

### Atajos de teclado imprescindibles

| Atajo | Acción |
| --- | --- |
| `Tab` | Alternar modo del espacio de trabajo: `BUILD` ↔ `PLAN` ↔ `EXPLORE`. |
| `Ctrl+K` | Abrir la paleta de comandos (*Command Palette*). |
| `/` (al inicio) | Autocompletar comandos *slash*. |
| `@` (en el prompt) | Autocompletar archivos del proyecto para adjuntarlos al contexto. |
| `y` / `n` | Aprobar o rechazar una herramienta mutante (`WaitingApproval`). |
| `Ctrl+T` | Activar o desactivar `TimeFreeze` (congelar el reloj antes de llamar al LLM). |
| `Alt+←` / `Alt+→` | Retroceder o avanzar en la línea temporal de instantáneas. |
| `Ctrl+C` | Cancelar turno en curso o salir limpiamente. |

### Comandos *slash* más útiles

| Comando | Qué hace |
| --- | --- |
| `/mode [plan\|build\|explore]` | Cambia o muestra el modo actual. |
| `/new [objetivo]` | Reinicia la conversación (opcionalmente con un objetivo nuevo). |
| `/compact [instrucción]` | Compacta la memoria conversacional respetando una directriz opcional; el `[session_summary]` usa la plantilla de cinco secciones (`goal`, `decisions`, `done`, `pending`, `files`). |
| `/undo` | Revierte la última mutación y restaura el *checkpoint* Git previo. |
| `/rewind [tick]` | Vuelve a un *tick* concreto (con `F5` o el número de *tick*). |
| `/fork [dir]` | Bifurca la sesión desde el punto actual a otro directorio de instantáneas. |
| `/profile [id]` · `/provider <p>` · `/model <m>` · `/effort <e>` | Cambia el perfil o los parámetros del LLM en caliente. |
| `/services` · `/service <id>` | Consulta el estado o los logs de un servicio de `sprout.toml`. |
| `/spawn [--driver <id>] <tarea>` · `/subagents` · `/merge <id>` · `/discard <id>` | Lanza, consulta, fusiona (*3-way merge*) o descarta subagentes asíncronos. |
| `/trust [add\|list\|check\|revoke]` | Gestiona la confianza del *workspace* actual. |
| `/cancel` / `/stop` | Detiene el turno activo (usa `--all` para cancelar también hijos). |

---

## 4. Seguridad: modos, *Workspace Trust*, permisos y *sandbox*

### Modos de operación (`Tab` o `/mode`)

| Modo | Lectura y AST | Herramientas mutantes (`fs_write`, `fs_edit`, `fs_batch_edit`, `fs_delete`, `shell_exec`, `service_*`, `mcp__*`) |
| --- | --- | --- |
| `PLAN` | Permitidas sin confirmación | Bloqueadas automáticamente (ideal para analizar y planificar sin riesgo). |
| `EXPLORE` | Permitidas sin confirmación | Bloqueadas automáticamente (enfocado a exploración profunda del código). |
| `BUILD` | Permitidas sin confirmación | Permitidas con confirmación interactiva (`WaitingApproval`) o reglas de `.onyx/config.toml`. |

### *Workspace Trust* y `.onyx/config.toml`

Antes de ejecutar comandos arbitrarios o cargar configuraciones sensibles en un repositorio nuevo, openOnyx comprueba la confianza del directorio (`~/.onyx/trusted_workspaces.toml`):

```sh
# Gestionar confianza desde CLI
openonyx trust add
openonyx trust list
openonyx trust check
openonyx trust revoke

# O confiar solo en memoria para una ejecución puntual
openonyx chat --trust-workspace
```

Dentro de `.onyx/config.toml` puedes definir reglas de permisos, umbrales de impacto y verificación:

- `[permissions]`: listas `allow`, `ask` y `deny` por herramienta o comando (por ejemplo, denegar comandos destructivos o permitir `cargo test`). Puedes ignorar reglas `deny` explícitamente con `--ignore-deny`.
- `[impact]`: análisis de riesgo en ediciones sobre símbolos compartidos.
- `[verify]`: comandos de verificación tras los cambios.
- **Control Plane protegido:** los archivos bajo `.onyx/` son de solo lectura para las herramientas mutantes del agente, evitando que modifique sus propias reglas de seguridad.

### *Sandbox* del sistema operativo

Por defecto `shell_exec` se ejecuta con `--sandbox workspace-write` y `--sandbox-net offline`:

- `--sandbox <off|workspace-write|strict-container>`
- `--sandbox-net <offline|localhost|unrestricted>`
- `--auto-approve`: omite aprobaciones interactivas en `BUILD` (las reglas `deny` siguen vigentes y, si el *sandbox* estaba en `off`, sube automáticamente a `workspace-write` + `offline`). En **Windows**, `workspace-write` no aísla el filesystem a nivel kernel (badge `[SANDBOX:env+job (no-FS)]`): `openonyx` **rechaza el arranque** en esa combinación salvo que pases `--allow-unconfined-auto-approve` (aceptar el riesgo explícitamente) o uses `--sandbox strict-container` con `docker`/`podman` en `PATH` (`openonyx doctor` lo avisa).

---

## 5. *Time-Travel*, instantáneas y depurador `TimeFreeze`

openOnyx registra cada paso como un grafo determinista con *checkpoints* Git y trazas `ONYXTR2`.

### Inspección, rebobinado y *replay* desde CLI

```sh
# Listar hitos guardados en un directorio del vault
openonyx inspect .onyx/vault/20261125-100000_gpt-4o --list

# Previsualizar qué desharía un rebobinado sin tocar el disco
openonyx rewind .onyx/vault/20261125-100000_gpt-4o 12 --dry-run

# Rebobinar al tick 12 y abrir la TUI creando un fork seguro (no destruye el futuro)
openonyx rewind .onyx/vault/20261125-100000_gpt-4o 12 --interactive --fork-dir mi-fork

# Reanudar la última sesión desde el vault
openonyx chat --resume 20261125-100000_gpt-4o

# Reproducir una transcripción offline con 0 llamadas reales al LLM
openonyx replay .onyx/vault/20261125-100000_gpt-4o/session.tr --snapshot-dir replay_check
```

> Si quieres truncar en el sitio en lugar de crear una bifurcación hermana, añade explícitamente `--truncate-future`.

### Depuración temporal en vivo (`TimeFreeze`)

Pulsa **`Ctrl+T`** (o escribe `/time`) para congelar la sesión. Mientras está congelada, el LLM no consume tokens y puedes operar de forma determinista con 0 llamadas a la API:

| Comando | Función |
| --- | --- |
| `! <comando>` | Ejecuta un comando de *shell* sellado y registra su salida en la traza. |
| `/read <ruta> [inicio..fin]` | Lee líneas concretas (base 1) y las inyecta de forma determinista. |
| `/inject <texto>` | Añade un mensaje de usuario en memoria sin disparar turno de LLM. |
| `/step [n]` | Avanza `n` *ticks* deterministas sin invocar al LLM (`1..=64`). |
| `/step-llm` | Autoriza exactamente un único turno del LLM y vuelve a congelar. |
| `/go` (o `/unfreeze`) | Descongela la sesión y reanuda la ejecución normal. |
| `/graph inspect [agent\|mem\|ws]` | Inspecciona el estado interno del grafo. |
| `/graph drop-mem <seq\|a..b>` | Elimina entradas de memoria por secuencia `mem_seq`. |
| `/graph edit-mem <seq> <texto>` | Corrige el texto de una entrada de memoria antes del siguiente turno. |
| `/graph set-goal <texto>` | Cambia el objetivo del agente raíz en caliente. |

---

## 6. Subagentes, Scent, Sprout, MCP y Servidor Web

### Subagentes en *worktrees* aislados

- **Síncronos (`spawn_agent`):** el agente raíz delega una subtarea; con `isolated: true`, el hijo trabaja en un *worktree* Git propio (`onyx/sub/agent-*`) y el árbol principal no se toca hasta aplicar el resultado.
- **Asíncronos (`/spawn` o `spawn_subagent`):** ejecutan tareas en segundo plano en ramas `onyx/sub/<job_id>` (límite por defecto `--max-subagents 3` o `ONYX_MAX_SUBAGENTS`). Usa `/subagents` para ver el estado, `/merge <job_id>` para aplicar la fusión *3-way* sin mover `HEAD`, y `/discard <job_id>` para limpiar el *worktree*.
- **Drivers externos (`[[external_drivers]]`):** puedes delegar un trabajo aislado a otro harness CLI compatible (por ejemplo `--driver opencode`) declarando el driver en `.onyx/config.toml` y manteniendo el aislamiento de entorno y trabajo en el mismo *worktree*.

### Navegación AST con Scent 2.0

Para ahorrar tokens al explorar repositorios grandes, openOnyx combina tres herramientas basadas en AST (`Rust`, `Python`, `Java`, `TypeScript`, `JavaScript`, `Go` y `C/C++`) con caché en `.onyx/scent.idx`:

1. `scent_outline`: mapa compacto de símbolos públicos/privados y rangos de líneas.
2. `scent_impact` y `scent_references`: análisis de impacto térmico y referencias cruzadas antes de refactorizar.
3. `fs_read` acotado por `start_line`/`end_line` sobre el fragmento exacto que interesa.

### Orquestación de servicios (`sprout.toml`)

Declara procesos locales y contenedores en `sprout.toml` (en la raíz del workspace; formato y ejemplos en el [capítulo 05 del manual](docs/manual/05-herramientas-scent-sprout-y-skills.md)) con dependencias `depends_on` y sondas reales (`ready_port`, `ready_log`, `ready_cmd`). El agente y tú podéis consultar `F3 Sprout`, `/services`, `/service <id>` o usar `service_start`, `service_stop`, `service_status`, `service_logs` y `service_exec`.

### Servidores MCP (`[mcp.servers.<name>]`)

Añade servidores MCP en `.onyx/config.toml` bajo `[mcp.servers.<nombre>]`. Al iniciar la sesión, openOnyx descubre sus herramientas dinámicamente como `mcp__<servidor>__<herramienta>`, exige aprobación en `BUILD` y las bloquea en `PLAN`/`EXPLORE`.

### Modo desatendido (`run`), *benchmarking* (`bench`) y Web PWA (`serve`)

- **Automatización en CI o scripts:**
  ```sh
  openonyx run "Ejecuta los tests de onyx-core y corrige cualquier fallo" --auto-approve --auto-save
  ```
- **Comparativa multi-modelo sobre un mismo *tick* (`bench`):**
  ```sh
  openonyx bench --snapshot-dir .onyx/vault/<sesion> --tick 12 \
    --models "gemini:gemini-2.5-pro,openai:gpt-4o,replay:base=run.tr" \
    --verify "cargo test --workspace" --out bench_report.json --auto-approve
  ```
- **Interfaz web y API HTTP/SSE (`serve`):**
  ```sh
  # Solo en localhost (genera API key si no se indica)
  openonyx serve

  # Expuesto en red local o tras proxy TLS (requiere --api-key >= 16 caracteres)
  openonyx serve --bind 0.0.0.0:8787 --api-key "clave-segura-de-al-menos-16-chars" --behind-tls
  ```

---

## 7. Diagnóstico y resolución de problemas

| Síntoma | Solución recomendada |
| --- | --- |
| No sé si faltan claves, Git o qué hay en el *vault* | Ejecuta `openonyx doctor` (acepta `--workspace`, `--snapshot-dir` y `--transcript`). |
| El proveedor se queda colgado en streaming SSE | Ajusta `--llm-timeout-connect` (por defecto `30s`) y `--llm-timeout-read` (por defecto `120s`), o `ONYX_LLM_TIMEOUT_CONNECT_SECS` / `ONYX_LLM_TIMEOUT_READ_SECS`. |
| Un comando falla por falta de red en el *sandbox* | Pasa `--sandbox-net localhost` (servicios locales) o `--sandbox-net unrestricted` si es imprescindible. |
| El agente pide demasiadas aprobaciones | Revisa `PLAN` vs `BUILD`, configura reglas `allow` en `.onyx/config.toml` o usa `--auto-approve` en entornos controlados. |
| Quiero volver atrás tras un mal cambio | Usa `/undo` dentro de la TUI o `openonyx rewind <dir> <tick> --dry-run` seguido de `--interactive --fork-dir <nuevo>`. |

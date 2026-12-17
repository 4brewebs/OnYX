<div align="center">

<img src="open-onyx/web/logo.jpg" width="88" height="88" alt="Logo de openOnyx" />

# openOnyx

### El agente de código determinista donde el tiempo es ciudadano de primera clase.

**CLI · TUI · PWA web embebida — construido sobre el microkernel OnYX**

[![CI](https://img.shields.io/github/actions/workflow/status/4brewebs/OnYX/ci.yml?style=for-the-badge&label=CI&labelColor=1c1814)](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml)
[![Manual ES/EN](https://img.shields.io/badge/Docs-Manual%20ES%2FEN-e5c284?style=for-the-badge&labelColor=1c1814)](https://4brewebs.github.io/OnYX/)
[![Rust](https://img.shields.io/badge/Rust-1.85%20%E2%80%A2%202024-c96c2a?style=for-the-badge&labelColor=1c1814)](https://www.rust-lang.org)
[![Licencia](https://img.shields.io/badge/Licencia-MIT%20%7C%20Apache--2.0-1f6feb?style=for-the-badge&labelColor=1c1814)](LICENSE-MIT)

<p>
  <strong>🌐 Idioma:</strong>
  <a href="README.md">🇬🇧 English</a> ·
  <code>Español</code>
</p>

<p>
  <a href="#primeros-pasos">Primeros pasos</a> ·
  <a href="#por-qu%C3%A9-openonyx">Por qué openOnyx</a> ·
  <a href="#mapa-de-funcionalidades">Funcionalidades</a> ·
  <a href="#seguridad-dicha-como-es">Seguridad</a> ·
  <a href="#arquitectura">Arquitectura</a> ·
  <a href="https://4brewebs.github.io/OnYX/">Manual</a>
</p>

</div>

---

La mayoría de los asistentes de código te recuerdan en un **chat mutable**: un arreglo de mensajes que crece, deriva y no se puede deshacer.

**openOnyx** (binario `openonyx`) hace otra cosa. Cada lectura, edición, comando, aprobación y token se registra en un **grafo determinista** sobre un reloj de ticks. Tu sesión no es una conversación: es una **línea de tiempo**. Puedes desplazarte por ella, ramificarla, congelarla y examinarla, y reproducirla sin conexión — bit a bit, sin red y sin disco.

La línea de tiempo es el producto:

- ⏱ **Viaje en el tiempo** — snapshots de hito (`snapshots.onyxpack`), `/rewind`, `/fork`, `chat --resume --tick` y `/undo` transaccional que nunca mueve `HEAD` ni tu índice de Git.
- ⏸ **Depurador TimeFreeze** — pausa al agente en cualquier tick (`Alt+←/→`, `Ctrl+T` en la TUI; el `#tick-pill` en la interfaz web), avanza ticks sin gastar tokens, ejecuta `!cmd` sandboxed con el tiempo congelado y opera la memoria del grafo congelado — 100 % efímero hasta que confirmas la rama.
- 🔁 **Reproducción determinista** — los transcripts `ONYXTR2` se reproducen con **0 llamadas de red y 0 escrituras en disco**; `openonyx bench` compara modelos en vivo y reproducidos desde el tick *idéntico*.

<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/pwa-chat-light.webp" />
  <img src="docs/media/pwa-chat-dark.webp" alt="PWA de openOnyx: un turno de agente terminado con llamadas plan_update, fs_edit y shell_exec, cada una con su tick, la salida del test desplegada y la respuesta del agente" width="880" />
</picture>

<sub>Captura real de <code>openonyx serve</code> (release/0.2.1), con un modelo de prueba guionizado; detalles en el README en inglés. Cada llamada y observación lleva su tick (<code>t9</code>, <code>t10</code>…). Más capturas en el <a href="README.md#see-it-web-pwa--glass-box-graph">README en inglés</a>.</sub>

</div>

<details>
<summary><strong>📑 Tabla de contenidos</strong></summary>

- [Por qué openOnyx](#por-qu%C3%A9-openonyx)
- [Primeros pasos](#primeros-pasos)
- [Mapa de funcionalidades](#mapa-de-funcionalidades)
- [Seguridad, dicha como es](#seguridad-dicha-como-es)
- [Arquitectura](#arquitectura)
- [Documentación](#documentaci%C3%B3n)
- [Desarrollo](#desarrollo)
- [Roadmap](#roadmap-lo-que-a%C3%BAn-no-existe)
- [Licencia](#licencia)

</details>

## Por qué openOnyx

| | |
| --- | --- |
| **Todo es auditable** | Un registro en grafo apunta cada efecto (archivos, comandos, llamadas externas) con procedencia etiquetada por tick. Las *Aprobaciones Calientes* (Scent-Heated) muestran el impacto AST de una edición **antes** de que pulses `y`. |
| **Seguridad que dice la verdad** | Modos `PLAN` / `BUILD` / `EXPLORE`, permisos `deny > ask > allow`, **Workspace Trust** con `blake3`, `env_clear()` + sandbox de SO con **badges honestos** (`[SANDBOX:env+job (no-FS)]` en Windows) y una **puerta dura** que rechaza `--auto-approve` cuando el sandbox no puede confinar el filesystem de verdad. |
| **Multi-agente que respeta tu repo** | Los subagentes asíncronos corren en worktrees Git aislados y vuelven con un merge 3-way caliente por Scent; la `HEAD` y el índice de la raíz no se mueven hasta que *tú* merges. Los harnesses CLI externos pueden actuar como drivers de subagentes. |
| **Superficie web sin runtime** | `openonyx serve`: servidor HTTP/1.1 + SSE en `std` puro (**0 `tokio`**) con pila de auth/CSRF/rate-limiting endurecida, PWA móvil-first y el **Glass-Box Graph**: una visualización en vivo y solo lectura del propio estado del agente. |
| **Navegación semántica de código** | Scent 2.0: índice AST de 7 lenguajes (`.onyx/scent.idx`, recargas < 20 ms) que alimenta `scent_outline`, `scent_impact` y `scent_references`. |
| **Infraestructura local bajo tu mano** | `sprout.toml` orquesta procesos y contenedores locales (Docker/Podman) con health probes reales, todo sandboxed y bajo el mismo modelo de permisos. |

## Primeros pasos

> Requiere **Rust ≥ 1.85** (`edition 2024`) y `git` en `PATH`.

<details open>
<summary><strong>Linux / macOS (bash / zsh)</strong></summary>

```bash
cargo install open-onyx
# 0.2.1 está en prerelease: crates.io aún tiene la 0.2.0. Para probar la 0.2.1, instálala desde fuentes:
#   git clone https://github.com/4brewebs/OnYX && cd OnYX && git switch release/0.2.1
#   cargo run --release -p open-onyx -- serve        # compila y arranca la PWA web
#   cargo build --release -p open-onyx               # o compila y luego: ./target/release/openonyx serve
#   cargo install --path open-onyx --locked          # o instala el binario desde este checkout
#   openonyx --version                               # -> openOnyx 0.2.1

export GEMINI_API_KEY="..."     # Google AI Studio
# --provider openai             → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic          → API Messages nativa (caching de prompts + thinking extendido)

openonyx chat --auto-save
```

</details>

<details>
<summary><strong>Windows (PowerShell)</strong></summary>

```powershell
cargo install open-onyx
# 0.2.1 está en prerelease: crates.io aún tiene la 0.2.0. Para probar la 0.2.1, instálala desde fuentes:
#   git clone https://github.com/4brewebs/OnYX; cd OnYX; git switch release/0.2.1
#   cargo run --release -p open-onyx -- serve        # compila y arranca la PWA web
#   cargo build --release -p open-onyx               # o compila y luego: .\target\release\openonyx.exe serve
#   cargo install --path open-onyx --locked          # o instala el binario desde este checkout
#   openonyx --version                               # -> openOnyx 0.2.1

$env:GEMINI_API_KEY = "..."     # Google AI Studio
# --provider openai             → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic          → API Messages nativa (caching de prompts + thinking extendido)

openonyx chat --auto-save
```

</details>

> [!TIP]
> **Recorrido de treinta segundos:** `openonyx chat` y `openonyx serve` interactivos también arrancan sin configuración previa (configura proveedor, endpoint y una API key solo en RAM desde `/llm` o el modal Web — nunca escrita a disco ni a ticks) · `Tab` alterna **PLAN**/**BUILD** (Plan es solo lectura incondicional) · aprueba o deniega previsualizaciones de diff (`y`/`n`) · `/undo` revierte el último efecto transaccionalmente · `Alt+←`/`Alt+→` desplaza el tiempo · `F1..F5` cambia de vista (Chat, Agentes, Sprout, Plan & Diff, Timeline) · `Ctrl+K` abre la paleta de comandos · `!cmd` ejecuta un comando sandboxed incluso con el tiempo congelado.

Guía completa: [01 · Primeros pasos](docs/manual/01-primeros-pasos.md) (ES) · [01 · First Steps](docs/manual/01-first-steps.md) (EN)

## Mapa de funcionalidades

Pilares principales: **Viaje en el tiempo & TimeFreeze** · **Multi-agente en worktrees** · **TUI 2.0 (`F1..F5`)** · **PWA web en `std` puro & Glass-Box Graph** · **Scent 2.0 (AST de 7 lenguajes)** · **Orquestación Sprout** · **MCP & Verify-on-Edit**.

<details>
<summary><strong>Explorar la matriz completa de funcionalidades (10 áreas)</strong></summary>

| Área | Qué obtienes | Lee |
| --- | --- | --- |
| Viaje en el tiempo & TimeFreeze | `snapshots.onyxpack`, `/rewind`, `/fork`, `/undo`, `--resume --tick`, herramienta de solo lectura `timeline_info`, el depurador de tiempo interactivo (paridad TUI & web), reproducción `ONYXTR2` offline, `inspect` | [04](docs/manual/04-time-travel-snapshots-y-forking.md) |
| Multi-agente & subagentes | TUI multi-agente `spawn_agent`, `spawn_subagent` asíncrono en worktrees aislados, `subagent_status` / `subagent_merge` / `subagent_discard`, ediciones transaccionales multi-archivo `fs_batch_edit`, borrado con checkpoint `fs_delete`, drivers de harnesses CLI externos, `openonyx bench` multi-modelo | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| TUI 2.0 | Vistas modulares `F1..F5`, paleta `Ctrl+K`, header vivo `provider/model` y telemetría, contexto por niveles con `/compact [focus]`, arranque sin config + gestor centralizado `/llm` y objetivos intercambiables (`/profile`, `/provider`, `/model`, `/effort`) | [02](docs/manual/02-interfaz-tui-y-flujo-diario.md) |
| PWA web, Workspace On disk & Glass-Box Graph | `openonyx serve` (PWA móvil-first, auth `blake3`, SSE, paneles laterales colapsables, gestor LLM solo en RAM vía `POST /api/v1/llm/config`), **Workspace · On disk** (`GET /api/v1/workspace/{status,diff}` + `event: workspace`, `/workspace-panel.js`, bloques inline, árbol lateral Git `Tracked`/`Untracked`, modal inspector de diff, redacción `██ redacted`), y visor `/graph` aislado (**Lanes** / **List** / **Classic**, zoom semántico, `GET /api/v1/graph/{events,concept,milestones,tick}`, `/graph-{layout,classic}.js`, tope RAII 4) | [07](docs/manual/07-espacio-de-trabajo-en-disco.md) |
| Seguridad & sandbox | Modos, `deny > ask > allow`, Workspace Trust (`openonyx trust`), perfiles de sandbox de SO, badge honesto de Windows + puerta dura de `--auto-approve`, Control Plane RO, `env_clear()`, `serve` endurecido | [03](docs/manual/03-modos-permisos-y-sandbox.md) |
| Scent 2.0 | Índice AST de 7 lenguajes, `scent_outline` / `scent_impact` / `scent_references`, CLI `scent`, Aprobaciones y merge Calientes | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| Sprout | Servicios de proceso/contenedor en `sprout.toml` con probes, tools `service_*`, panel vivo `F3` | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| MCP | `[mcp.servers.<name>]` (stdio + HTTP) como tools `mcp__*` con aprobación, aislamiento de fallos por servidor, auditoría en `doctor` | [03](docs/manual/03-modos-permisos-y-sandbox.md) |
| Verify-on-Edit | `[[verify.rules]]` tras cada `fs_edit`/`fs_write`/`fs_batch_edit` en el sandbox; `[verify: PASS/FAIL/BLOCKED]` inyectado en la observación | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| Proveedores & skills | Gemini / OpenAI-compatible (incl. Ollama, vLLM, LM Studio) / Anthropic nativo; instrucciones `ONYX.md` / `AGENTS.md`; skills propias | [01](docs/manual/01-primeros-pasos.md) |

</details>

## Seguridad, dicha como es

> [!IMPORTANT]
> **El modo `PLAN` es de solo lectura incondicional** (ni reglas `allow` ni `--auto-approve` pueden mutar estado). En Windows, `workspace-write` corre como `env+job (no-FS)` (sin aislamiento kernel de FS), por lo que `--auto-approve` se **rechaza en el arranque** salvo que pases explícitamente `--allow-unconfined-auto-approve`.

- **Modos.** `PLAN` bloquea toda mutación incondicionalmente (aunque haya reglas `allow` o `--auto-approve`); `BUILD` es el modo de trabajo; `EXPLORE` es análisis de solo lectura.
- **Permisos.** `.onyx/config.toml` declarativo con precedencia `deny > ask > allow`. Las reglas `deny` sobreviven a `--auto-approve` (solo `--ignore-deny` las salta).
- **Workspace Trust.** Las relajaciones de config del proyecto y `sprout.toml` están sujetas a hashes `blake3` que apruebas con `openonyx trust` — una config manipulada se ignora, no se honra.
- **Sandbox de SO.** `workspace-write` (por defecto; `bwrap`/`sandbox-exec` donde haya), `strict-container` (docker/podman), `off`. El badge de la TUI es **honesto sobre lo que el host puede hacer**: en Windows `workspace-write` corre como `env+job (no-FS)` (sin aislamiento kernel de FS) y `--auto-approve` se **rechaza en el arranque** en esa combinación salvo que pases explícitamente `--allow-unconfined-auto-approve`.
- **Plano de control.** `.onyx/config.toml`, `.onyx/vault/**`, `.git/hooks/**`, `.git/config` y `.env*` son solo lectura para los efectos del agente.
- **Endurecimiento de `serve`.** Parser HTTP estricto y acotado, rate-limiting de login (por IP + global), guardia CSRF `Sec-Fetch-Site`, CSP estricta, `--cors-origin` explícito, `--allowed-hosts` opt-in y modo expuesto/seguro con `--behind-tls`.

Modelo completo y ajuste fino: [03 · Modos, Permisos y Sandbox](docs/manual/03-modos-permisos-y-sandbox.md)

## Arquitectura

```mermaid
flowchart TB
    App["<b>open-onyx · openonyx</b><br/>CLI · Ratatui TUI 2.0 · TimeFreeze · PWA web en std puro &amp; Glass-Box Graph"]
    Ws["<b>onyx-workspace</b><br/>Policy · Permisos · Sandbox de SO · Tools · Subagentes · Sprout · MCP · Trust"]
    Agents["<b>onyx-soul-agents</b><br/>Runtime AgentHost · Puentes · Replay · Bench multi-modelo"]
    Soul["<b>onyx-soul · onyx-core</b><br/>Microkernel determinista · Grafo EAV · Reloj de ticks · Transcripts ONYXTR2 sellados"]
    Scent["<b>onyx-scent</b><br/>Motor AST multilenguaje Scent 2.0 (7 lenguajes)"]

    App --> Ws
    Ws --> Agents
    Agents --> Soul
    App -.-> Scent
    Ws -.-> Scent

    style App fill:#1c1814,stroke:#e5c284,color:#f5ead8
    style Ws fill:#26211c,stroke:#c96c2a,color:#f5ead8
    style Agents fill:#1f2937,stroke:#60a5fa,color:#f3f4f6
    style Soul fill:#111827,stroke:#34d399,color:#f3f4f6
    style Scent fill:#1f2937,stroke:#a78bfa,color:#f3f4f6
```

READMEs técnicos por crate: [`open-onyx`](open-onyx/README.md) · [`onyx-workspace`](onyx-workspace/README.md)

## Documentación

- 📘 **[Manual de Usuario (ES)](https://4brewebs.github.io/OnYX/)** · **[User Manual (EN)](https://4brewebs.github.io/OnYX/)** — siete capítulos, de los primeros pasos a la PWA web, Glass-Box Graph y referencia CLI completa.
- [Changelog](CHANGELOG.md) — cada release, funcionalidad y fix.
- [Skill Operativa del Agente](.onyx/skills/openonyx/SKILL.md) — la skill con la que un agente (o una persona) opera `openonyx` él mismo.
- [Contribuir](CONTRIBUTING.md) — compuertas de CI, flujo de worktrees, convenciones de commit.

## Desarrollo

Rust **1.85** (`edition 2024`, fijado vía `rust-toolchain.toml`). CI ejecuta `fmt`, `check`, `clippy --workspace --all-targets -D warnings`, la suite completa en debug **y** release, `cargo audit`, `cargo deny`, y publica el manual mdBook en GitHub Pages.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Roadmap (lo que aún no existe)

- Drivers WASM
- Cambio de stage en runtime
- Cargadores de blueprints desde TOML / formatos externos (el cargador del core es solo código)
- Bundle de recuperación unificado (snapshot + tick + semilla RNG + transcript en un artefacto validado)
- Tests de interoperabilidad multi-soul

## Licencia

Bajo licencia [MIT](LICENSE-MIT) o [Apache License, Version 2.0](LICENSE-APACHE), a tu elección.

---

<div align="center">

<img src="open-onyx/web/icon.svg" width="36" height="36" alt="openOnyx" />

**Retroceder es una función.** ⏱

<p>
  <a href="https://4brewebs.github.io/OnYX/">Manual de Usuario</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contribuir</a> ·
  <a href="LICENSE-MIT">Licencia MIT</a> ·
  <a href="LICENSE-APACHE">Apache 2.0</a>
</p>

</div>

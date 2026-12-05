<div align="center">

# openOnyx

### El agente de código determinista donde el tiempo es ciudadano de primera clase.

**CLI · TUI · PWA web embebida — construido sobre el microkernel OnYX**

[![CI](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml/badge.svg)](https://github.com/4brewebs/OnYX/actions/workflows/ci.yml)
[![Manual ES/EN](https://img.shields.io/badge/docs-Manual%20ES%2FEN-1f6feb?style=for-the-badge)](https://4brewebs.github.io/OnYX/)
[![Rust](https://img.shields.io/badge/rust-1.85%20%E2%80%A2%20edition%202024-orange)](https://www.rust-lang.org)
[![Licencia](https://img.shields.io/badge/licencia-MIT%20O%20Apache--2.0-blue)](LICENSE-MIT)

</div>

> 🇬🇧 **[Read this README in English](README.md)**

---

La mayoría de los asistentes de código te recuerdan en un **chat mutable**: un arreglo de mensajes que crece, deriva y no se puede deshacer.

**openOnyx** (binario `openonyx`) hace otra cosa. Cada lectura, edición, comando, aprobación y token se registra en un **grafo determinista** sobre un reloj de ticks. Tu sesión no es una conversación: es una **línea de tiempo**. Puedes desplazarte por ella, ramificarla, congelarla y examinarla, y reproducirla en línea — bit a bit, sin red y sin disco.

La línea de tiempo es el producto:

- ⏱ **Viaje en el tiempo** — snapshots de hito (`snapshots.onyxpack`), `/rewind`, `/fork`, `chat --resume --tick` y `/undo` transaccional que nunca mueve `HEAD` ni tu índice de Git.
- ⏸ **Depurador TimeFreeze** — pausa al agente en cualquier tick (`Alt+←/→`, `Ctrl+T` en la TUI; el `#tick-pill` en la interfaz web), avanza ticks sin gastar tokens, ejecuta `!cmd` sandboxed con el tiempo congelado y opera la memoria del grafo congelado — 100 % efímero hasta que confirmas la rama.
- 🔁 **Reproducción determinista** — los transcripts `ONYXTR2` se reproducen con **0 llamadas de red y 0 escrituras en disco**; `openonyx bench` compara modelos en vivo y reproducidos desde el tick *idéntico*.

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

```bash
# Instala (requiere Rust ≥ 1.85 y git en PATH)
cargo install open-onyx
# Desde fuentes (raíz del repo): cargo install --path open-onyx

# Elige cualquier proveedor
$env:GEMINI_API_KEY  = "..."    # Google AI Studio        (PowerShell)
# export GEMINI_API_KEY="..."   # Linux / macOS
# --provider openai  → OpenAI, OpenRouter, Ollama, vLLM, LM Studio
# --provider anthropic → API Messages nativa (caching de prompts + thinking extendido)

openonyx chat --auto-save
```

Recorrido de treinta segundos: `Tab` alterna **PLAN**/**BUILD** (Plan es solo lectura incondicional) · aprueba o deniega las previsualizaciones de diff (`y`/`n`) · `/undo` revierte el último efecto transaccionalmente · `Alt+←`/`Alt+→` desplaza el tiempo · `F1..F5` cambia de vista (Chat, Agentes, Sprout, Plan & Diff, Timeline) · `Ctrl+K` abre la paleta de comandos · `!cmd` ejecuta un comando sandboxed incluso con el tiempo congelado.

Guía completa: [01 · Primeros pasos](docs/manual/01-primeros-pasos.md) (ES) · [01 · First Steps](docs/manual/01-first-steps.md) (EN)

## Mapa de funcionalidades

| Área | Qué obtienes | Lee |
| --- | --- | --- |
| Viaje en el tiempo & TimeFreeze | `snapshots.onyxpack`, `/rewind`, `/fork`, `/undo`, `--resume --tick`, el depurador de tiempo interactivo (paridad TUI & web), reproducción `ONYXTR2` offline, `inspect` | [04](docs/manual/04-time-travel-snapshots-y-forking.md) |
| Multi-agente & subagentes | TUI multi-agente `spawn_agent`, `spawn_subagent` asíncrono en worktrees aislados, `subagent_status` / `subagent_merge` / `subagent_discard`, drivers de harnesses CLI externos, `openonyx bench` multi-modelo | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| TUI 2.0 | Vistas modulares `F1..F5`, paleta `Ctrl+K`, header vivo `provider/model` y telemetría, contexto por niveles con `/compact [focus]`, objetivos LLM intercambiables en caliente (`/profile`, `/provider`, `/model`, `/effort`) | [02](docs/manual/02-interfaz-tui-y-flujo-diario.md) |
| PWA web & Glass-Box Graph | `openonyx serve` (PWA móvil-first, auth `blake3`, SSE), visor `/graph` aislado con SSE perezoso (tope RAII 4), API solo lectura, scrubber de viaje en el tiempo | [02](docs/manual/02-interfaz-tui-y-flujo-diario.md) |
| Seguridad & sandbox | Modos, `deny > ask > allow`, Workspace Trust (`openonyx trust`), perfiles de sandbox de SO, badge honesto de Windows + puerta dura de `--auto-approve`, Control Plane RO, `env_clear()`, `serve` endurecido | [03](docs/manual/03-modos-permisos-y-sandbox.md) |
| Scent 2.0 | Índice AST de 7 lenguajes, `scent_outline` / `scent_impact` / `scent_references`, CLI `scent`, Aprobaciones y merge Calientes | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| Sprout | Servicios de proceso/contenedor en `sprout.toml` con probes, tools `service_*`, panel vivo `F3` | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| MCP | `[mcp.servers.<name>]` (stdio + HTTP) como tools `mcp__*` con aprobación, aislamiento de fallos por servidor, auditoría en `doctor` | [03](docs/manual/03-modos-permisos-y-sandbox.md) |
| Verify-on-Edit | `[[verify.rules]]` tras cada `fs_edit`/`fs_write` en el sandbox; `[verify: PASS/FAIL/BLOCKED]` inyectado en la observación | [05](docs/manual/05-herramientas-scent-sprout-y-skills.md) |
| Proveedores & skills | Gemini / OpenAI-compatible (incl. Ollama, vLLM, LM Studio) / Anthropic nativo; instrucciones `ONYX.md` / `AGENTS.md`; skills propias | [01](docs/manual/01-primeros-pasos.md) |

## Seguridad, dicha como es

- **Modos.** `PLAN` bloquea toda mutación incondicionalmente (aunque haya reglas `allow` o `--auto-approve`); `BUILD` es el modo de trabajo; `EXPLORE` es análisis de solo lectura.
- **Permisos.** `.onyx/config.toml` declarativo con precedencia `deny > ask > allow`. Las reglas `deny` sobreviven a `--auto-approve` (solo `--ignore-deny` las salta).
- **Workspace Trust.** Las relajaciones de config del proyecto y `sprout.toml` están sujetas a hashes `blake3` que apruebas con `openonyx trust` — una config manipulada se ignora, no se honra.
- **Sandbox de SO.** `workspace-write` (por defecto; `bwrap`/`sandbox-exec` donde haya), `strict-container` (docker/podman), `off`. El badge de la TUI es **honesto sobre lo que el host puede hacer**: en Windows `workspace-write` corre como `env+job (no-FS)` (sin aislamiento kernel de FS) y `--auto-approve` se **rechaza en el arranque** en esa combinación salvo que pases explícitamente `--allow-unconfined-auto-approve`.
- **Plano de control.** `.onyx/config.toml`, `.onyx/vault/**`, `.git/hooks/**`, `.git/config` y `.env*` son solo lectura para los efectos del agente.
- **Endurecimiento de `serve`.** Parser HTTP estricto y acotado, rate-limiting de login (por IP + global), guardia CSRF `Sec-Fetch-Site`, CSP estricta, `--cors-origin` explícito, `--allowed-hosts` opt-in y modo expuesto/seguro con `--behind-tls`.

Modelo completo y ajuste fino: [03 · Modos, Permisos y Sandbox](docs/manual/03-modos-permisos-y-sandbox.md)

## Arquitectura

```
┌──────────────────────────────────────────────────────────────┐
│  open-onyx · `openonyx`                                       │
│  CLI · TUI (ratatui) · PWA web (HTTP/1.1 + SSE en std puro)  │
├──────────────────────────────────────────────────────────────┤
│  onyx-workspace                                               │
│  policy · permisos · sandbox de SO · tools · subagentes      │
│  sprout · cliente MCP · checkpoints Git · Workspace Trust    │
├──────────────────────────────────────────────────────────────┤
│  onyx-soul-agents · runtime AgentHost · puentes · replay     │
├──────────────────────────────────────────────────────────────┤
│  onyx-soul · onyx-core · microkernel determinista            │
│  grafo EAV + reloj de ticks + transcripts ONYXTR2 sellados   │
└──────────────────────────────────────────────────────────────┘
  + onyx-scent · motor AST multilenguaje Scent 2.0 (7 lenguajes)
```

READMEs técnicos por crate: [`open-onyx`](open-onyx/README.md) · [`onyx-workspace`](onyx-workspace/README.md)

## Documentación

- 📘 **[Manual de Usuario (ES)](https://4brewebs.github.io/OnYX/)** · **[User Manual (EN)](https://4brewebs.github.io/OnYX/)** — seis capítulos, de los primeros pasos a la referencia CLI completa.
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

**Retroceder es una función.** ⏱

</div>

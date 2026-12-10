//! Driver LLM dinámico (`SDD-03` Fase 2): hot-swap de perfil/proveedor/modelo
//! en caliente para `chat`/`serve`.
//!
//! A diferencia de `AsyncGeminiDriver`/`AsyncOpenAiDriver` (fijos al modelo de
//! arranque y solo para tests), `DynamicLlmDriver` congela el **objetivo activo**
//! de `LlmProfileHandle` (provider/modelo/clave/base/esfuerzo) **por petición
//! pendiente, en el hilo principal**, antes de lanzar el hilo HTTP. Un cambio en
//! caliente (`/profile`/`/provider`/`/model`/`/effort` en frontera de tick) solo
//! aplica a la siguiente llamada: ninguna petición HTTP en vuelo se muta.
//!
//! La cola secuencial de tool calls es **compartida** entre los estados Gemini y
//! OpenAI (un solo `PendingCallQueue` Arc), de modo que una continuación de tool
//! call se entregue por el mismo provider aunque el objetivo cambie de perfil.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use onyx_soul_agents::{
    EventBus, GraphView, PlatformDriver, Reply, SurfaceBinding, Vocab, pending_requests,
};

use crate::anthropic::{
    AnthropicSharedState, AnthropicStreamTarget, DEFAULT_ANTHROPIC_API_BASE,
    anthropic_messages_url, build_anthropic_request_body, effective_thinking_budget,
    execute_anthropic_stream_http,
};
use crate::context::{SessionTelemetryHandle, TieredContextConfig};
use crate::gemini::{
    DEFAULT_GEMINI_API_BASE, GeminiSharedState, GeminiStreamTarget, InFlightGuard,
    PendingCallQueue, StreamPreviewHandle, build_request_body_with_context,
    execute_gemini_stream_http, next_queued_call,
};
use crate::llm_profile::{LlmProfileHandle, LlmProvider};
use crate::openai::{
    DEFAULT_OPENAI_API_BASE, OpenAiSharedState, OpenAiStreamTarget, build_openai_request_body,
    execute_openai_stream_http,
};
use crate::time_debug::TimeDebugState;

/// Driver asíncrono con streaming SSE y **objetivo LLM dinámico** (hot-swap en
/// caliente, `SDD-03` Fase 2). Envuelve al driver de subagentes (`wrapping`),
/// igual que hacían `AsyncGeminiDriver`/`AsyncOpenAiDriver` en `chat`/`serve`.
pub struct DynamicLlmDriver {
    vocab: Vocab,
    profile_handle: LlmProfileHandle,
    gemini_shared: GeminiSharedState,
    openai_shared: OpenAiSharedState,
    anthropic_shared: AnthropicSharedState,
    dispatched: HashSet<(u64, u64)>,
    in_flight_count: Arc<AtomicUsize>,
    has_ready: Arc<AtomicBool>,
    stream_preview: Option<StreamPreviewHandle>,
    /// `SDD-07`: gate de congelación — con `frozen` y sin presupuesto de
    /// `/step-llm`, `present()` no despacha (ni marca `dispatched`).
    time_debug: Option<TimeDebugState>,
    /// `FIX-01`: época de sesión compartida (la sube `/rewind` en
    /// [`crate::session::apply_session_action`]). Al detectar un cambio en
    /// `present()`, se limpia `dispatched`, se drenan las respuestas en
    /// buffer del canal `rx` y la cola compartida de tool calls.
    restore_epoch: Option<Arc<AtomicU64>>,
    last_restore_epoch: u64,
    rx: mpsc::Receiver<Reply>,
    tx: mpsc::Sender<Reply>,
    inner: Option<Box<dyn PlatformDriver>>,
}

impl DynamicLlmDriver {
    pub fn new(
        vocab: Vocab,
        profile_handle: LlmProfileHandle,
        in_flight_count: Arc<AtomicUsize>,
        has_ready: Arc<AtomicBool>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        // Cola de tool calls compartida entre los tres estados de provider.
        let pending_calls = PendingCallQueue::default();
        let gemini_shared = GeminiSharedState {
            pending_calls: Arc::clone(&pending_calls),
            ..GeminiSharedState::default()
        };
        let openai_shared = OpenAiSharedState {
            pending_calls: Arc::clone(&pending_calls),
            ..OpenAiSharedState::default()
        };
        let anthropic_shared = AnthropicSharedState {
            pending_calls,
            ..AnthropicSharedState::default()
        };
        Self {
            vocab,
            profile_handle,
            gemini_shared,
            openai_shared,
            anthropic_shared,
            dispatched: HashSet::new(),
            in_flight_count,
            has_ready,
            stream_preview: None,
            time_debug: None,
            restore_epoch: None,
            last_restore_epoch: 0,
            rx,
            tx,
            inner: None,
        }
    }

    pub fn wrapping(mut self, inner: impl PlatformDriver + 'static) -> Self {
        self.inner = Some(Box::new(inner));
        self
    }

    pub fn with_stream_preview(mut self, preview: StreamPreviewHandle) -> Self {
        self.stream_preview = Some(preview);
        self
    }

    pub fn with_telemetry(mut self, telemetry: SessionTelemetryHandle) -> Self {
        self.gemini_shared.telemetry = Some(telemetry.clone());
        self.openai_shared.telemetry = Some(telemetry.clone());
        self.anthropic_shared.telemetry = Some(telemetry);
        self
    }

    pub fn with_external_driver_ids(mut self, driver_ids: Vec<String>) -> Self {
        self.gemini_shared.driver_ids = driver_ids.clone();
        self.openai_shared.driver_ids = driver_ids.clone();
        self.anthropic_shared.driver_ids = driver_ids;
        self
    }

    /// Schemas MCP `mcp__*` del registro de arranque (`SDD-04 REQ-04.3`): se
    /// declaran en el body de los tres providers.
    pub fn with_mcp_schemas(mut self, mcp_schemas: Arc<Vec<onyx_workspace::ToolSchema>>) -> Self {
        self.gemini_shared.mcp_schemas = Arc::clone(&mcp_schemas);
        self.openai_shared.mcp_schemas = Arc::clone(&mcp_schemas);
        self.anthropic_shared.mcp_schemas = mcp_schemas;
        self
    }

    /// `SDD-07` Fase 1: gate `frozen`/`step_llm_budget` en `present()`.
    pub fn with_time_debug(mut self, time_debug: TimeDebugState) -> Self {
        self.time_debug = Some(time_debug);
        self
    }

    /// `FIX-02`: timeouts HTTP (connect/read) de las llamadas a los tres
    /// proveedores, por sesión (no por perfil: un hot-swap de `/profile`
    /// no muta el timeout de las peticiones en vuelo ni el de la sesión).
    pub fn with_llm_timeouts(mut self, timeouts: crate::llm_profile::LlmTimeouts) -> Self {
        self.gemini_shared.timeouts = timeouts;
        self.openai_shared.timeouts = timeouts;
        self.anthropic_shared.timeouts = timeouts;
        self
    }

    /// `FIX-01`: época de sesión para el reset en pull tras `/rewind`. Sin
    /// ella (replay/bench/tests unitarios sin restore en vivo) no hay reset.
    pub fn with_restore_epoch(mut self, epoch: Arc<AtomicU64>) -> Self {
        self.restore_epoch = Some(epoch);
        self
    }
}

/// `SDD-07` (fix de auditoría): decisión de despacho de un request pendiente.
///
/// El registro `dispatched` se comprueba **antes** que el gate de
/// congelación: un request ya despachado nunca quema presupuesto de
/// `/step-llm`. Si el gate pasa (o no hay depurador), se consume exactamente
/// 1 turno (solo bajo congelación).
fn llm_dispatch_allowed(
    time_debug: &Option<TimeDebugState>,
    dispatched: &HashSet<(u64, u64)>,
    key: (u64, u64),
) -> bool {
    if dispatched.contains(&key) {
        return false;
    }
    match time_debug {
        Some(td) => td.try_acquire_llm_turn(),
        None => true,
    }
}

impl PlatformDriver for DynamicLlmDriver {
    fn poll(&mut self, bus: &mut dyn EventBus) {
        if let Some(inner) = self.inner.as_mut() {
            inner.poll(bus);
        }
        self.has_ready.store(false, Ordering::Release);
        while let Ok(reply) = self.rx.try_recv() {
            if let Some(prev) = &self.stream_preview {
                prev.clear_for(reply.agent.0, reply.request);
            }
            bus.push(reply.to_event());
        }
    }

    fn present(&mut self, graph: &dyn GraphView, surfaces: &[SurfaceBinding]) {
        // `FIX-01`: `/rewind` subió la época → la línea temporal anterior
        // dejó de existir. Se limpian los restos que enlazaban (agent, request)
        // de la época vieja: el registro `dispatched` (sin esto un turno nuevo
        // que reutilice una clave jamás llegaría al proveedor — el bug del
        // dossier) y las respuestas que un hilo HTTP pudo dejar en buffer
        // entre la comprobación `in_flight == 0` y el rewind: el guard de
        // session bloquea el rewind con HTTP real en vuelo, pero la respuesta
        // puede llegar al canal antes de que el guard decaiga.
        if let Some(epoch) = &self.restore_epoch {
            let current = epoch.load(Ordering::Acquire);
            if current != self.last_restore_epoch {
                self.last_restore_epoch = current;
                self.dispatched.clear();
                while self.rx.try_recv().is_ok() {}
                // La cola compartida de tool calls está keyed SOLO por agente
                // (`next_queued_call`): una continuation de la línea vieja se
                // entregaría al primer request nuevo de ese agente.
                if let Ok(mut queue) = self.gemini_shared.pending_calls.lock() {
                    queue.clear();
                }
                self.gemini_shared.clear_thought_signatures();
                self.anthropic_shared.clear_thinking_blocks();
            }
        }
        if let Some(inner) = self.inner.as_mut() {
            inner.present(graph, surfaces);
        }
        // `FIX-31` criterio 3: cada respuesta se compara con la época de la
        // sesión; se stampea en el momento en que entra al transporte.
        let epoch_handle = self.restore_epoch.clone();
        let preview = self.stream_preview.clone();
        for req in pending_requests(graph, &self.vocab) {
            // `SDD-07`: congelado sin presupuesto de `/step-llm` → no se
            // despacha **ni** se marca `dispatched`: al descongelar, el request
            // pendiente sale al siguiente `present()` sin reintento ni pérdida.
            // Fix de auditoría: `dispatched` se comprueba **antes** que el
            // gate (un request ya en vuelo no quema presupuesto) y la
            // inserción ocurre **después** de adquirir el turno.
            let key = (req.agent.0, req.request);
            if !llm_dispatch_allowed(&self.time_debug, &self.dispatched, key) {
                continue;
            }
            self.dispatched.insert(key);
            // Continuation de tool call: se entrega sin HTTP (cola compartida).
            if let Some(mut queued_reply) =
                next_queued_call(&self.gemini_shared.pending_calls, &req)
            {
                if let Some(e) = &epoch_handle {
                    queued_reply = queued_reply.with_epoch(e.load(Ordering::Acquire));
                }
                if self.tx.send(queued_reply).is_ok() {
                    self.has_ready.store(true, Ordering::Release);
                }
                continue;
            }

            // Si arrancó en modo interactivo `unconfigured`, respondemos sin
            // abrir ningún socket ni hacer llamadas externas.
            if !self.profile_handle.is_configured() {
                let mut reply = Reply::done(
                    req.agent,
                    req.request,
                    "No LLM provider is configured yet. Open Session -> LLM (Web UI) or `/llm` (TUI) to select a profile or enter a provider, model, and session API key.",
                );
                if let Some(e) = &epoch_handle {
                    reply = reply.with_epoch(e.load(Ordering::Acquire));
                }
                if self.tx.send(reply).is_ok() {
                    self.has_ready.store(true, Ordering::Release);
                }
                continue;
            }

            // Congela el objetivo activo: un cambio en caliente no muta esta
            // petición (body y URL se construyen síncrono, antes de `thread::spawn`).
            let target = self.profile_handle.active_target();
            let ctx_cfg = TieredContextConfig::for_model(&target.model);
            let is_local = target.is_local_endpoint;
            let model = target.model.clone();
            let api_key = target.api_key.clone();
            let project_instructions = target.project_instructions.clone();
            let effort = target.effort;

            self.in_flight_count.fetch_add(1, Ordering::Release);
            let guard = InFlightGuard(Arc::clone(&self.in_flight_count));
            let thread_preview = preview.clone();
            let agent = req.agent;
            let request = req.request;
            let call_index = req.memory.iter().filter(|(k, _)| k == "call").count();

            match target.provider {
                LlmProvider::Gemini => {
                    let base = target
                        .api_base
                        .clone()
                        .unwrap_or_else(|| DEFAULT_GEMINI_API_BASE.to_string());
                    let url = format!("{base}/models/{model}:streamGenerateContent?alt=sse");
                    let mut shared = self.gemini_shared.clone();
                    shared.context_config = ctx_cfg;
                    shared.effort = effort;
                    shared.project_instructions = project_instructions.clone();
                    shared.prune_thought_signatures_from(req.agent.0, call_index);
                    let body = {
                        let sigs = shared
                            .thought_signatures
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        build_request_body_with_context(
                            &req,
                            &sigs,
                            ctx_cfg,
                            &shared.project_instructions,
                            shared.effort,
                            &shared.driver_ids,
                            &shared.mcp_schemas,
                            &model,
                        )
                    };
                    let ready_flag = Arc::clone(&self.has_ready);
                    let tx = self.tx.clone();
                    let epoch = epoch_handle.clone();
                    thread::spawn(move || {
                        let _guard = guard;
                        let reply = execute_gemini_stream_http(
                            GeminiStreamTarget {
                                url: &url,
                                api_key: &api_key,
                                agent,
                                request,
                                call_index,
                                shared: &shared,
                                preview: thread_preview.as_ref(),
                                model: &model,
                                is_local_endpoint: is_local,
                            },
                            body,
                        );
                        let reply = match &epoch {
                            Some(e) => reply.with_epoch(e.load(Ordering::Acquire)),
                            None => reply,
                        };
                        if tx.send(reply).is_ok() {
                            ready_flag.store(true, Ordering::Release);
                        }
                    });
                }
                LlmProvider::OpenAi => {
                    let base = target
                        .api_base
                        .clone()
                        .unwrap_or_else(|| DEFAULT_OPENAI_API_BASE.to_string());
                    let url = format!("{base}/chat/completions");
                    let mut shared = self.openai_shared.clone();
                    shared.context_config = ctx_cfg;
                    shared.effort = effort;
                    shared.project_instructions = project_instructions.clone();
                    let body = build_openai_request_body(
                        &req,
                        &model,
                        ctx_cfg,
                        &shared.project_instructions,
                        shared.effort,
                        true,
                        &shared.driver_ids,
                        &shared.mcp_schemas,
                    );
                    let ready_flag = Arc::clone(&self.has_ready);
                    let tx = self.tx.clone();
                    let epoch = epoch_handle.clone();
                    thread::spawn(move || {
                        let _guard = guard;
                        let reply = execute_openai_stream_http(
                            OpenAiStreamTarget {
                                url: &url,
                                api_key: &api_key,
                                agent,
                                request,
                                shared: &shared,
                                preview: thread_preview.as_ref(),
                                model: &model,
                                is_local_endpoint: is_local,
                            },
                            body,
                        );
                        let reply = match &epoch {
                            Some(e) => reply.with_epoch(e.load(Ordering::Acquire)),
                            None => reply,
                        };
                        if tx.send(reply).is_ok() {
                            ready_flag.store(true, Ordering::Release);
                        }
                    });
                }
                LlmProvider::Anthropic => {
                    let base = target
                        .api_base
                        .clone()
                        .unwrap_or_else(|| DEFAULT_ANTHROPIC_API_BASE.to_string());
                    let url = anthropic_messages_url(&base);
                    let mut shared = self.anthropic_shared.clone();
                    shared.context_config = ctx_cfg;
                    shared.project_instructions = project_instructions.clone();
                    shared.thinking_budget = target.thinking_budget;
                    let body = {
                        let thinking_blocks = shared
                            .thinking_blocks
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let thinking_budget =
                            effective_thinking_budget(shared.thinking_budget, effort);
                        build_anthropic_request_body(
                            &req,
                            &model,
                            ctx_cfg,
                            &shared.project_instructions,
                            true,
                            &shared.driver_ids,
                            &thinking_blocks,
                            thinking_budget,
                            &shared.mcp_schemas,
                        )
                    };
                    let ready_flag = Arc::clone(&self.has_ready);
                    let tx = self.tx.clone();
                    let epoch = epoch_handle.clone();
                    thread::spawn(move || {
                        let _guard = guard;
                        let reply = execute_anthropic_stream_http(
                            AnthropicStreamTarget {
                                url: &url,
                                api_key: &api_key,
                                agent,
                                request,
                                call_index,
                                shared: &shared,
                                preview: thread_preview.as_ref(),
                                model: &model,
                                is_local_endpoint: is_local,
                            },
                            body,
                        );
                        let reply = match &epoch {
                            Some(e) => reply.with_epoch(e.load(Ordering::Acquire)),
                            None => reply,
                        };
                        if tx.send(reply).is_ok() {
                            ready_flag.store(true, Ordering::Release);
                        }
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SDD-07` fix de auditoría: un request **ya despachado** no quema
    /// presupuesto de `/step-llm` (`dispatched` se comprueba antes que el
    /// gate) y no se re-despacha.
    #[test]
    fn dispatched_request_does_not_burn_step_llm_budget() {
        let state = TimeDebugState::new(None);
        state.freeze();
        state.grant_step_llm(1);
        let td = Some(state.clone());
        let mut dispatched = HashSet::new();

        // Primer despacho: consume el único turno autorizado.
        assert!(llm_dispatch_allowed(&td, &dispatched, (1, 1)));
        dispatched.insert((1, 1));
        assert!(
            !state.try_acquire_llm_turn(),
            "presupuesto agotado tras el primer despacho"
        );

        // El mismo request en un `present()` posterior: ni re-despacho ni
        // consumo (con el orden antiguo, gate → dispatched, este request
        // habría quemado el turno recién concedido).
        state.grant_step_llm(1);
        assert!(
            !llm_dispatch_allowed(&td, &dispatched, (1, 1)),
            "un request ya despachado nunca se re-despacha"
        );
        assert!(
            state.try_acquire_llm_turn(),
            "el request duplicado no debe haber consumido el turno"
        );

        // Un request nuevo sigue respetando el gate (presupuesto 0).
        assert!(!llm_dispatch_allowed(&td, &dispatched, (2, 1)));

        // Sin depurador (sesiones sin `TimeDebugState`): el gate no aplica.
        assert!(llm_dispatch_allowed(&None, &dispatched, (2, 1)));
    }
}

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

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use onyx_soul_agents::{
    EventBus, GraphView, MeterReport, PlatformDriver, Reply, SurfaceBinding, Verb, Vocab,
    memory_revert_event, pending_requests,
};

use crate::anthropic::{
    AnthropicSharedState, AnthropicStreamTarget, DEFAULT_ANTHROPIC_API_BASE,
    anthropic_messages_url, build_anthropic_request_body_with_harness, effective_thinking_budget,
    execute_anthropic_stream_http,
};
use crate::context::{MeterSink, SessionTelemetryHandle, TieredContextConfig, view_memory_rev};
use crate::gemini::{
    DEFAULT_GEMINI_API_BASE, GeminiSharedState, GeminiStreamTarget, InFlightGuard,
    PendingCallQueue, StreamPreviewHandle, build_request_body_with_harness,
    execute_gemini_stream_http, next_queued_call,
};
use crate::llm_profile::{LlmProfileHandle, LlmProvider};
use crate::openai::{
    DEFAULT_OPENAI_API_BASE, OpenAiSharedState, OpenAiStreamTarget,
    build_openai_request_body_with_harness, execute_openai_stream_http,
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
    /// proposal1 D-3: memory version of each in-flight request and last version
    /// the provider accepted per agent.
    request_revs: HashMap<(u64, u64), i64>,
    last_accepted_revs: HashMap<u64, i64>,
    rx: mpsc::Receiver<WorkerEvent>,
    tx: mpsc::Sender<WorkerEvent>,
    inner: Option<Box<dyn PlatformDriver>>,
}

enum WorkerEvent {
    Reply(Reply),
    Meter(MeterReport),
}

/// `true` when a provider failure is a request-shape rejection (HTTP 400/422).
pub(crate) fn is_request_shape_failure(reason: &str) -> bool {
    reason.contains("HTTP 400") || reason.contains("HTTP 422")
}

impl DynamicLlmDriver {
    pub fn new(
        vocab: Vocab,
        profile_handle: LlmProfileHandle,
        in_flight_count: Arc<AtomicUsize>,
        has_ready: Arc<AtomicBool>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let meter_tx = tx.clone();
        let meter_sink: MeterSink = Arc::new(move |report| {
            let _ = meter_tx.send(WorkerEvent::Meter(report));
        });
        // Cola de tool calls compartida entre los tres estados de provider.
        let pending_calls = PendingCallQueue::default();
        let gemini_shared = GeminiSharedState {
            pending_calls: Arc::clone(&pending_calls),
            meter_sink: Some(Arc::clone(&meter_sink)),
            ..GeminiSharedState::default()
        };
        let openai_shared = OpenAiSharedState {
            pending_calls: Arc::clone(&pending_calls),
            meter_sink: Some(Arc::clone(&meter_sink)),
            ..OpenAiSharedState::default()
        };
        let anthropic_shared = AnthropicSharedState {
            pending_calls,
            meter_sink: Some(meter_sink),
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
            request_revs: HashMap::new(),
            last_accepted_revs: HashMap::new(),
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
        while let Ok(message) = self.rx.try_recv() {
            match message {
                WorkerEvent::Meter(report) => {
                    bus.push(report.to_event());
                }
                WorkerEvent::Reply(reply) => {
                    if let Some(prev) = &self.stream_preview {
                        prev.clear_for(reply.agent.0, reply.request);
                    }
                    let request_rev = self
                        .request_revs
                        .remove(&(reply.agent.0, reply.request))
                        .unwrap_or(0);
                    let last_accepted = self
                        .last_accepted_revs
                        .get(&reply.agent.0)
                        .copied()
                        .unwrap_or(0);
                    if reply.verb == Verb::Fail
                        && is_request_shape_failure(&reply.payload)
                        && request_rev > last_accepted
                    {
                        bus.push(memory_revert_event(&self.vocab, reply.agent, last_accepted));
                        continue;
                    }
                    if reply.verb != Verb::Fail {
                        self.last_accepted_revs.insert(reply.agent.0, request_rev);
                    }
                    bus.push(reply.to_event());
                }
            }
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
                self.request_revs.clear();
                self.last_accepted_revs.clear();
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
            self.request_revs.insert(key, view_memory_rev(&req));
            // Continuation de tool call: se entrega sin HTTP (cola compartida).
            if let Some(mut queued_reply) =
                next_queued_call(&self.gemini_shared.pending_calls, &req)
            {
                if let Some(e) = &epoch_handle {
                    queued_reply = queued_reply.with_epoch(e.load(Ordering::Acquire));
                }
                if self.tx.send(WorkerEvent::Reply(queued_reply)).is_ok() {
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
                if self.tx.send(WorkerEvent::Reply(reply)).is_ok() {
                    self.has_ready.store(true, Ordering::Release);
                }
                continue;
            }

            // Congela el objetivo activo: un cambio en caliente no muta esta
            // petición (body y URL se construyen síncrono, antes de `thread::spawn`).
            let target = self.profile_handle.active_target();
            let ctx_cfg = TieredContextConfig::for_model_with_limits(
                &target.model,
                target.context_tokens,
                target.pricing,
            );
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
                    shared.harness = target.harness;
                    shared.prune_thought_signatures_from(req.agent.0, call_index);
                    let body = {
                        let sigs = shared
                            .thought_signatures
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        build_request_body_with_harness(
                            &req,
                            &sigs,
                            ctx_cfg,
                            &shared.project_instructions,
                            shared.effort,
                            &shared.driver_ids,
                            &shared.mcp_schemas,
                            &model,
                            shared.harness,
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
                        if tx.send(WorkerEvent::Reply(reply)).is_ok() {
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
                    shared.harness = target.harness;
                    let body = build_openai_request_body_with_harness(
                        &req,
                        &model,
                        ctx_cfg,
                        &shared.project_instructions,
                        shared.effort,
                        true,
                        &shared.driver_ids,
                        &shared.mcp_schemas,
                        shared.harness,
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
                        if tx.send(WorkerEvent::Reply(reply)).is_ok() {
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
                    shared.harness = target.harness;
                    let body = {
                        let thinking_blocks = shared
                            .thinking_blocks
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let thinking_budget =
                            effective_thinking_budget(shared.thinking_budget, effort);
                        build_anthropic_request_body_with_harness(
                            &req,
                            &model,
                            ctx_cfg,
                            &shared.project_instructions,
                            true,
                            &shared.driver_ids,
                            &thinking_blocks,
                            thinking_budget,
                            &shared.mcp_schemas,
                            shared.harness,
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
                        if tx.send(WorkerEvent::Reply(reply)).is_ok() {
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

    fn read_http_request(stream: &mut std::net::TcpStream) -> String {
        use std::io::{Read, Write};
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut tmp).expect("read request");
            assert!(n > 0, "client closed before headers");
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let header = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let content_len = header
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while buf.len() < header_end + content_len {
            let n = stream.read(&mut tmp).expect("read body");
            assert!(n > 0, "client closed before body");
            buf.extend_from_slice(&tmp[..n]);
        }
        let body = String::from_utf8_lossy(&buf[header_end..header_end + content_len]).to_string();
        let _ = stream.flush();
        body
    }

    fn write_http_response(stream: &mut std::net::TcpStream, status: &str, body: &str) {
        use std::io::Write;
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
        let _ = stream.flush();
    }

    /// proposal1 D-3: a provider request-shape rejection (HTTP 400) after an
    /// edit reverts memory to the last accepted revision through
    /// `AgentMemoryRevert`, adds a note, and retries from reverted memory.
    #[test]
    fn provider_shape_rejection_rolls_back_edited_memory_and_retries() {
        use crate::llm_profile::LlmTimeouts;
        use onyx_soul_agents::{AgentHost, AgentSpec, AgentState, GraphView, Value};
        use onyx_workspace::{WorkspacePolicy, WorkspaceToolBridge, WorkspaceTools};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let bodies = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let bodies_srv = Arc::clone(&bodies);
        let server = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            for idx in 0..4usize {
                let stream = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < deadline,
                                "timed out waiting for request {idx}"
                            );
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("accept failed: {e}"),
                    }
                };
                let mut stream = stream;
                stream.set_nonblocking(false).unwrap();
                let body = read_http_request(&mut stream);
                bodies_srv.lock().unwrap().push(body);
                match idx {
                    0 => write_http_response(
                        &mut stream,
                        "200 OK",
                        r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"fs_list","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":100,"completion_tokens":10}}"#,
                    ),
                    1 => write_http_response(
                        &mut stream,
                        "200 OK",
                        r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"call_2","type":"function","function":{"name":"context_edit","arguments":"{\"ops\":[{\"op\":\"replace\",\"seq\":1,\"text\":\"echo edited\"},{\"op\":\"replace\",\"seq\":2,\"text\":\"obs edited\"}]}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":200,"completion_tokens":20}}"#,
                    ),
                    2 => write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        r#"{"error":{"message":"invalid request shape"}}"#,
                    ),
                    _ => write_http_response(
                        &mut stream,
                        "200 OK",
                        r#"{"choices":[{"message":{"role":"assistant","content":"finished"},"finish_reason":"stop"}],"usage":{"prompt_tokens":300,"completion_tokens":30}}"#,
                    ),
                }
            }
        });

        let dir = std::env::temp_dir().join(format!(
            "onyx_rollback_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let policy = WorkspacePolicy::new(&dir).unwrap();
        let mut host = AgentHost::builder(1).build().unwrap();
        host.spawn(
            &AgentSpec::new("a", "goal")
                .with_tools(["fs_list", "context_edit"])
                .with_max_steps(20)
                .with_timeout_ticks(2000),
        );
        let cfg = crate::llm_profile::LlmConfig {
            provider: LlmProvider::OpenAi,
            harness: crate::llm_profile::LlmHarness::Classic,
            api_key: "test-key".to_string(),
            model: "gpt-4o".to_string(),
            effort: None,
            context_tokens: None,
            pricing: None,
            thinking_budget: None,
            api_base: Some(format!("http://{addr}/v1")),
            project_instructions: String::new(),
            timeouts: LlmTimeouts {
                connect: Duration::from_secs(2),
                read: Duration::from_secs(2),
            },
        };
        let handle = LlmProfileHandle::new(&cfg, &[], false);
        let ws_bridge = WorkspaceToolBridge::new(host.vocab(), WorkspaceTools::new(policy));
        let mut driver = DynamicLlmDriver::new(
            host.vocab(),
            handle,
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        )
        .with_llm_timeouts(cfg.timeouts)
        .wrapping(ws_bridge);

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            host.step(&mut driver);
            if !host.agents().is_empty() && host.is_settled() {
                break;
            }
            assert!(Instant::now() < deadline, "agent did not settle");
            thread::sleep(Duration::from_millis(5));
        }
        let agent = host.agents()[0];
        assert_eq!(host.agent_state(agent), Some(AgentState::Done));
        assert_eq!(host.result(agent).as_deref(), Some("finished"));
        let vocab = host.vocab();
        let mem_rev = match host.graph().get(agent, vocab.mem_rev) {
            Some(Value::Int(n)) => Some(n),
            _ => None,
        };
        assert!(matches!(mem_rev, None | Some(0)), "{mem_rev:?}");
        let mem = host.view(agent).memory;
        assert!(
            mem.iter().any(|(k, t)| k == "system"
                && t.contains("edit undone")
                && t.contains("revision 0")),
            "{mem:?}"
        );
        assert!(!mem.iter().any(|(_, t)| t == "obs edited"), "{mem:?}");
        assert!(
            mem.iter()
                .any(|(k, t)| k == "call" && t.starts_with("fs_list")),
            "{mem:?}"
        );
        assert!(mem.iter().any(|(k, _)| k == "observe"), "{mem:?}");
        // The rejected request was built from edited memory; the retry from
        // reverted memory carried the undo note.
        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 4, "expected 4 provider requests");
        assert!(bodies[2].contains("obs edited"), "{}", bodies[2]);
        assert!(bodies[3].contains("edit undone"), "{}", bodies[3]);
        // Original entries remain in the graph, hidden replacement too.
        assert!(
            host.graph()
                .related(agent, vocab.rel_memory)
                .into_iter()
                .any(|m| host.graph().get(m, vocab.mem_text)
                    == Some(Value::Text("obs edited".to_string())))
        );
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

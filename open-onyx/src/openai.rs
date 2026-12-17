//! Adaptador compatible con API OpenAI (`/v1/chat/completions`) síncrono y streaming SSE.
//!
//! Soporta endpoints OpenAI, OpenRouter, Ollama (`http://localhost:11434/v1`), vLLM y LM Studio,
//! reutilizando `ContextBudget`, invalidación `superseded`, cola secuencial de tool calls y
//! `StreamPreviewHandle` para proyección en vivo sin mutar el determinismo del grafo.

use std::collections::BTreeMap;
use std::io::BufReader;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use onyx_soul_agents::{AgentView, ConceptId, Reply, Responder};
use onyx_workspace::{ToolSchema, WorkspaceTools};
use serde_json::{Value as JsonValue, json};

use crate::context::{
    MeterSink, ProjectedTurn, ReasoningEffort, SessionTelemetryHandle, TieredContextConfig,
    append_meter_line, build_meter_report, extract_openai_usage, meter_line_for,
    project_memory_for_view_with_harness,
};
use crate::gemini::{
    PendingCallQueue, QueuedToolCall, StreamPreviewHandle, next_queued_call, push_queued_calls,
};

use crate::llm_profile::{LlmTimeouts, api_base_host, is_loopback_host};

pub const DEFAULT_OPENAI_MODEL: &str = "gpt-4o";
pub const DEFAULT_OPENAI_API_BASE: &str = "https://api.openai.com/v1";

/// Estado compartido por los hilos de despacho OpenAI (cola secuencial de tool
/// calls, telemetría). `pub(crate)` para que `DynamicLlmDriver` (`SDD-03` Fase 2)
/// lo construya con la cola de tool calls compartida con Gemini.
#[derive(Clone, Default)]
pub(crate) struct OpenAiSharedState {
    pub(crate) pending_calls: PendingCallQueue,
    pub(crate) project_instructions: Arc<String>,
    pub(crate) telemetry: Option<SessionTelemetryHandle>,
    pub(crate) context_config: TieredContextConfig,
    pub(crate) effort: Option<ReasoningEffort>,
    /// ids de drivers de harness CLI externos habilitados (`SDD-10` Fase 1): enriquecen el
    /// esquema dinámico de `spawn_subagent` (`driver` opcional).
    pub(crate) driver_ids: Vec<String>,
    /// Schemas MCP `mcp__*` del registro de arranque (`SDD-04 REQ-04.3`): se
    /// declaran en el body filtradas por los tools del spec del agente.
    pub(crate) mcp_schemas: Arc<Vec<ToolSchema>>,
    /// `FIX-02`: timeouts HTTP de las llamadas al proveedor (connect/read).
    pub(crate) timeouts: LlmTimeouts,
    /// proposal1 D-4: deterministic per-turn meter sink.
    pub(crate) meter_sink: Option<MeterSink>,
    /// proposal1 D-4: sync responder meter outbox.
    pub(crate) meter_outbox: Arc<std::sync::Mutex<Vec<onyx_soul_agents::MeterReport>>>,
    /// proposal1 D-6: selected harness variant.
    pub(crate) harness: crate::llm_profile::LlmHarness,
}

impl OpenAiSharedState {
    pub(crate) fn enable_meter_outbox(&mut self) {
        let outbox = Arc::clone(&self.meter_outbox);
        self.meter_sink = Some(Arc::new(move |report| {
            if let Ok(mut guard) = outbox.lock() {
                guard.push(report);
            }
        }));
    }
}

fn tool_call_args_as_string(raw: &JsonValue) -> String {
    match raw {
        JsonValue::String(s) => {
            if s.trim().is_empty() {
                "{}".to_string()
            } else {
                s.clone()
            }
        }
        JsonValue::Null => "{}".to_string(),
        other => serde_json::to_string(other).unwrap_or_else(|_| "{}".to_string()),
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_openai_request_body(
    req: &AgentView,
    model: &str,
    budget: TieredContextConfig,
    project_instructions: &str,
    effort: Option<ReasoningEffort>,
    stream: bool,
    driver_ids: &[String],
    mcp_schemas: &[ToolSchema],
) -> JsonValue {
    build_openai_request_body_with_harness(
        req,
        model,
        budget,
        project_instructions,
        effort,
        stream,
        driver_ids,
        mcp_schemas,
        crate::llm_profile::LlmHarness::Classic,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_openai_request_body_with_harness(
    req: &AgentView,
    model: &str,
    budget: TieredContextConfig,
    project_instructions: &str,
    effort: Option<ReasoningEffort>,
    stream: bool,
    driver_ids: &[String],
    mcp_schemas: &[ToolSchema],
    harness: crate::llm_profile::LlmHarness,
) -> JsonValue {
    let harness = crate::context::view_harness(req, harness);
    let guided_phase = crate::context::view_phase(req);
    let mut projected = project_memory_for_view_with_harness(req, &budget, harness);
    let meter = meter_line_for(req, &projected, model, &budget);
    append_meter_line(&mut projected.turns, &meter);
    let mut messages = Vec::with_capacity(projected.turns.len() + 1);
    messages.push(json!({
        "role": "system",
        "content": crate::gemini::system_instruction_text_for_phase(
            harness,
            guided_phase.as_deref(),
            project_instructions
        )
    }));

    for turn in projected.turns {
        match turn {
            ProjectedTurn::User(text) => messages.push(json!({
                "role": "user",
                "content": text
            })),
            ProjectedTurn::AssistantText(text) => messages.push(json!({
                "role": "assistant",
                "content": text
            })),
            ProjectedTurn::ToolCall {
                call_id,
                name,
                args_json,
                ..
            } => messages.push(json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": call_id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": args_json
                    }
                }]
            })),
            ProjectedTurn::ToolObserve {
                call_id,
                name,
                content,
                ..
            } => {
                if let Some(cid) = call_id {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": cid,
                        "name": name,
                        "content": content
                    }));
                } else {
                    messages.push(json!({
                        "role": "user",
                        "content": content
                    }));
                }
            }
            ProjectedTurn::ToolError {
                call_id,
                name,
                error,
            } => {
                let msg_text = format!("Tool error: {error}");
                if let Some(cid) = call_id {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": cid,
                        "name": name,
                        "content": msg_text
                    }));
                } else {
                    messages.push(json!({
                        "role": "user",
                        "content": msg_text
                    }));
                }
            }
            ProjectedTurn::ToolDenied {
                call_id,
                name,
                reason,
            } => {
                let msg_text = crate::context::format_tool_denied(&reason);
                if let Some(cid) = call_id {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": cid,
                        "name": name,
                        "content": msg_text
                    }));
                } else {
                    messages.push(json!({
                        "role": "user",
                        "content": msg_text
                    }));
                }
            }
        }
    }

    let free = harness == crate::llm_profile::LlmHarness::Free;
    let schemas = if free {
        vec![WorkspaceTools::shell_exec_free_schema()]
    } else {
        WorkspaceTools::schemas_with_subagents_and_drivers(true, driver_ids)
    };
    let mut tools: Vec<JsonValue> = schemas
        .into_iter()
        .filter(|s| free || req.tools.iter().any(|t| t.as_str() == s.name.as_ref()))
        .map(|s| {
            let mut params = s.parameters;
            lowercase_json_schema_types(&mut params);
            json!({
                "type": "function",
                "function": {
                    "name": s.name,
                    "description": s.description,
                    "parameters": params
                }
            })
        })
        .collect();
    // `SDD-04 REQ-04.3`: tools MCP `mcp__*` (schemas del registro, filtradas por
    // los tools del spec; `type` normalizadas a minúsculas, que exige la API).
    if !free {
        for s in mcp_schemas
            .iter()
            .filter(|s| req.tools.iter().any(|t| t.as_str() == s.name.as_ref()))
        {
            let mut params = s.parameters.clone();
            lowercase_json_schema_types(&mut params);
            tools.push(json!({
                "type": "function",
                "function": {
                    "name": s.name,
                    "description": s.description,
                    "parameters": params
                }
            }));
        }
    }

    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": stream
    });
    if stream {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if !tools.is_empty() {
        body["tools"] = JsonValue::Array(tools);
    }
    if let Some(eff) = effort {
        body["reasoning_effort"] = json!(eff.as_str());
    }
    body
}

/// Normaliza los `type` de un JSON Schema a minúsculas (la API OpenAI los exige
/// así y Anthropic también). `pub(crate)` para reutilizarla en `anthropic.rs`.
pub(crate) fn lowercase_json_schema_types(val: &mut JsonValue) {
    match val {
        JsonValue::Object(map) => {
            if let Some(JsonValue::String(ty)) = map.get_mut("type") {
                *ty = ty.to_ascii_lowercase();
            }
            for v in map.values_mut() {
                lowercase_json_schema_types(v);
            }
        }
        JsonValue::Array(arr) => {
            for v in arr {
                lowercase_json_schema_types(v);
            }
        }
        _ => {}
    }
}

/// Parsea una respuesta `chat/completions` (REST o SSE acumulada) y registra
/// telemetría por la **llamada real** (`SDD-03` Fase 2: `record_turn_for` con el
/// modelo/endpoint despachados, no los del handle, que pueden haber cambiado
/// en caliente entre el despacho y la respuesta).
#[cfg(test)]
pub(crate) fn parse_openai_response(
    json: &JsonValue,
    agent: ConceptId,
    request: u64,
    pending_calls: &PendingCallQueue,
    telemetry: Option<&SessionTelemetryHandle>,
    model: &str,
    is_local_endpoint: bool,
) -> Reply {
    parse_openai_response_with_meter(
        json,
        agent,
        request,
        pending_calls,
        telemetry,
        model,
        is_local_endpoint,
        None,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn parse_openai_response_with_meter(
    json: &JsonValue,
    agent: ConceptId,
    request: u64,
    pending_calls: &PendingCallQueue,
    telemetry: Option<&SessionTelemetryHandle>,
    model: &str,
    is_local_endpoint: bool,
    meter_sink: Option<&MeterSink>,
    meter_elapsed_ms: Option<u64>,
    pricing: Option<crate::context::ModelPricing>,
) -> Reply {
    if let Some(usage) = extract_openai_usage(json) {
        if let Some(tel) = telemetry {
            tel.record_turn_for_with_pricing(model, is_local_endpoint, usage, pricing);
        }
        if let (Some(sink), Some(elapsed_ms)) = (meter_sink, meter_elapsed_ms) {
            sink(build_meter_report(
                agent,
                request,
                model,
                is_local_endpoint,
                usage,
                elapsed_ms,
                pricing,
            ));
        }
    }
    let message = &json["choices"][0]["message"];
    if let Some(tool_calls) = message.get("tool_calls").and_then(|v| v.as_array()) {
        if !tool_calls.is_empty() {
            let mut parsed = Vec::with_capacity(tool_calls.len());
            for tc in tool_calls {
                let name = tc["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let args = tool_call_args_as_string(&tc["function"]["arguments"]);
                if !name.is_empty() {
                    parsed.push(QueuedToolCall { name, args });
                }
            }
            if !parsed.is_empty() {
                let mut iter = parsed.into_iter();
                let first = iter.next().expect("non-empty tool_calls");
                push_queued_calls(pending_calls, agent, iter);
                return Reply::call_structured(agent, request, first.name, first.args);
            }
        }
    }

    let text = message["content"].as_str().unwrap_or_default().to_string();
    if text.is_empty() {
        let reason = json["choices"][0]["finish_reason"]
            .as_str()
            .unwrap_or("unknown");
        Reply::fail(
            agent,
            request,
            format!("empty openai response (finish_reason={reason}): {json}"),
        )
    } else {
        Reply::done(agent, request, text)
    }
}

pub(crate) const MAX_TRANSIENT_RETRIES: usize = 2;
pub(crate) const RETRY_BACKOFF_MS: [u64; MAX_TRANSIENT_RETRIES] = [400, 1200];

pub(crate) fn is_retryable_stream_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    // `FIX-02` (cierre de auditoría): el timeout de read mid-stream
    // ("timed out ...") NO es reintenable: es el proveedor mudo con el prompt
    // ya enviado (mismo criterio que `is_transport_read_timeout`).
    // `FIX-03`: EOF limpio sin marca de fin (`truncated SSE stream`, emitido
    // por los acumuladores SSE de los 3 proveedores) es un corte de red:
    // reintenable.
    lower.contains("truncated sse stream")
        || lower.contains("decoding chunks")
        || lower.contains("unexpected eof")
        || lower.contains("early eof")
        || lower.contains("connection reset")
        || lower.contains("connection aborted")
        || lower.contains("broken pipe")
        // `REQ-04.1`: `error` event in-stream de Anthropic con
        // `error.type == "overloaded_error"` (p. ej. 529) es reintenable.
        || lower.contains("overloaded_error")
}

fn can_accept_partial_sse_eof(
    saw_sse_data: bool,
    saw_done_marker: bool,
    has_finish_reason: bool,
    text_acc: &str,
    tool_calls_map: &BTreeMap<usize, (String, String)>,
) -> bool {
    if !saw_sse_data {
        return false;
    }
    if !saw_done_marker && !has_finish_reason {
        return false;
    }
    if tool_calls_map.is_empty() {
        return !text_acc.is_empty();
    }
    tool_calls_map.values().all(|(name, args)| {
        !name.trim().is_empty()
            && (args.trim().is_empty() || serde_json::from_str::<JsonValue>(args).is_ok())
    })
}

pub(crate) fn accumulate_openai_sse_reader<R: std::io::BufRead>(
    reader: R,
    agent: ConceptId,
    request: u64,
    preview: Option<&StreamPreviewHandle>,
) -> Result<JsonValue, String> {
    let mut text_acc = String::new();
    let mut thought_acc = String::new();
    let mut tool_calls_map: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let mut last_finish_reason: Option<String> = None;
    let mut last_usage: Option<JsonValue> = None;
    let mut saw_sse_data = false;
    let mut saw_done_marker = false;
    let mut raw_fallback = String::new();

    for line_res in reader.lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(err) => {
                if can_accept_partial_sse_eof(
                    saw_sse_data,
                    saw_done_marker,
                    last_finish_reason.is_some(),
                    &text_acc,
                    &tool_calls_map,
                ) {
                    break;
                }
                return Err(err.to_string());
            }
        };
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("data:") {
            let data = rest.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                saw_done_marker = true;
                continue;
            }
            let chunk: JsonValue = serde_json::from_str(data).map_err(|e| e.to_string())?;
            saw_sse_data = true;
            if let Some(usage) = chunk.get("usage") {
                if !usage.is_null() {
                    last_usage = Some(usage.clone());
                }
            }
            if let Some(choice) = chunk.get("choices").and_then(|c| c.get(0)) {
                if let Some(fr) = choice.get("finish_reason").and_then(|v| v.as_str()) {
                    last_finish_reason = Some(fr.to_string());
                }
                if let Some(delta) = choice.get("delta") {
                    if let Some(reasoning) = delta
                        .get("reasoning_content")
                        .or_else(|| delta.get("reasoning"))
                        .and_then(|v| v.as_str())
                    {
                        thought_acc.push_str(reasoning);
                        if let Some(prev) = preview {
                            prev.set_thought(agent.0, request, &thought_acc);
                        }
                    }
                    if let Some(content) = delta.get("content").and_then(|v| v.as_str()) {
                        text_acc.push_str(content);
                        if let Some(prev) = preview {
                            prev.set(agent.0, request, &text_acc);
                        }
                    }
                    if let Some(tcs) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                        for tc in tcs {
                            let idx =
                                tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                            let entry = tool_calls_map.entry(idx).or_default();
                            if let Some(func) = tc.get("function") {
                                if let Some(name) = func.get("name").and_then(|v| v.as_str()) {
                                    entry.0.push_str(name);
                                }
                                if let Some(args) = func.get("arguments").and_then(|v| v.as_str()) {
                                    entry.1.push_str(args);
                                }
                            }
                            if text_acc.is_empty() && !entry.0.is_empty() {
                                if let Some(prev) = preview {
                                    prev.set(
                                        agent.0,
                                        request,
                                        format!("[calling `{}`...]", entry.0),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        } else if !saw_sse_data {
            raw_fallback.push_str(&line);
            raw_fallback.push('\n');
        }
    }

    if saw_sse_data {
        // `FIX-03`: EOF limpio sin `[DONE]` ni `finish_reason` es un stream
        // truncado: error reintenable, nunca `Ok` con default `"stop"` (pasaría
        // el texto a medias por respuesta completa, incluso con tool calls
        // parciales en `tool_calls_map`).
        if !saw_done_marker && last_finish_reason.is_none() {
            return Err("truncated SSE stream: missing finish_reason or [DONE] marker".to_string());
        }
        let mut msg = json!({
            "role": "assistant",
            "content": if text_acc.is_empty() { JsonValue::Null } else { JsonValue::String(text_acc) }
        });
        if !tool_calls_map.is_empty() {
            let tool_calls: Vec<JsonValue> = tool_calls_map
                .into_iter()
                .map(|(idx, (name, args))| {
                    let norm_args = if args.trim().is_empty() {
                        "{}".to_string()
                    } else {
                        args
                    };
                    json!({
                        "id": format!("call_sse_{idx}"),
                        "type": "function",
                        "function": {
                            "name": name,
                            "arguments": norm_args
                        }
                    })
                })
                .collect();
            msg["tool_calls"] = JsonValue::Array(tool_calls);
        }
        let mut out = json!({
            "choices": [{
                "message": msg,
                "finish_reason": last_finish_reason.unwrap_or_else(|| "stop".to_string())
            }]
        });
        if let Some(usage) = last_usage {
            out["usage"] = usage;
        }
        Ok(out)
    } else {
        serde_json::from_str(&raw_fallback).map_err(|e| e.to_string())
    }
}

struct OpenAiHttpError {
    reply: Reply,
    retryable: bool,
}

fn post_openai_json(
    url: &str,
    api_key: &str,
    body: &JsonValue,
    agent: ConceptId,
    request: u64,
    timeouts: LlmTimeouts,
) -> Result<ureq::Response, OpenAiHttpError> {
    // `FIX-02`: timeouts explícitos por petición. `timeout_connect` acota el
    // TCP/TLS; `timeout_read` acota el tiempo entre bytes/chunks (SSE). Sin
    // ellos ureq solo limita el connect (30 s por defecto) y un proveedor
    // colgado después del handshake se queda en read **eternamente**.
    let http = ureq::AgentBuilder::new()
        .timeout_connect(timeouts.connect)
        .timeout_read(timeouts.read)
        .build();
    let mut req = http.post(url).set(
        "User-Agent",
        &format!("openonyx/{}", env!("CARGO_PKG_VERSION")),
    );
    if !api_key.trim().is_empty() {
        req = req.set("Authorization", &format!("Bearer {api_key}"));
    }
    // OpenCode Go requires a stable session header so routing/prompt-cache may
    // associate consecutive requests of an agent conversation.
    if crate::llm_profile::api_base_host(url).eq_ignore_ascii_case("opencode.ai") {
        req = req.set(
            "x-opencode-session",
            &format!("ses_onyx_{}_{}", std::process::id(), agent.0),
        );
    }
    match req.send_json(body.clone()) {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(code, r)) => {
            let err_body = r.into_string().unwrap_or_default();
            let retryable = matches!(code, 408 | 429 | 500 | 502 | 503 | 504);
            Err(OpenAiHttpError {
                reply: Reply::fail(agent, request, format!("openai HTTP {code}: {err_body}")),
                retryable,
            })
        }
        Err(ureq::Error::Transport(t)) => Err(OpenAiHttpError {
            reply: Reply::fail(
                agent,
                request,
                format!(
                    "openai transport error ({:?}): {}",
                    t.kind(),
                    transport_detail(&t)
                ),
            ),
            // `FIX-02` (cierre de auditoría): el timeout de read NO es
            // reintenable (`is_transport_read_timeout`); connect/DNS/reset
            // siguen siéndolo.
            retryable: !is_transport_read_timeout(&t),
        }),
    }
}

/// Detalle accionable de un error de transporte ureq: la `message` del error
/// o, si no la tiene, la fuente `io::Error` (p. ej. `FIX-02`:
/// `"timed out reading response"` en vez de un genérico `"request failed"`).
/// `pub(crate)`: lo reusan `anthropic.rs` y `gemini.rs` (misma forma de error).
pub(crate) fn transport_detail(t: &ureq::Transport) -> String {
    use std::error::Error as _;
    t.message()
        .map(|m| m.to_string())
        .or_else(|| {
            t.source()
                .and_then(|s| s.downcast_ref::<std::io::Error>())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| "request failed".to_string())
}

/// `FIX-02` (cierre de auditoría): `true` si el error de transporte es un
/// **timeout de read** (el proveedor aceptó la conexión y no responde entre
/// bytes/chunks). A diferencia de los fallos de connect/DNS/reset —transitorios
/// y reintentables—, reintentar ciegamente contra un servidor que calla por
/// completo rara vez ayuda y puede disparar inferencias duplicadas (POST no
/// idempotente con el prompt ya enviado). ureq lo clasifica como `Io` +
/// `io::Error` `TimedOut` (o `WouldBlock` sin normalizar); un timeout de
/// **connect** llega como `ConnectionFailed` y **no** coincide.
pub(crate) fn is_transport_read_timeout(t: &ureq::Transport) -> bool {
    use std::error::Error as _;
    use std::io::ErrorKind as IoKind;
    t.kind() == ureq::ErrorKind::Io
        && t.source()
            .and_then(|s| s.downcast_ref::<std::io::Error>())
            .is_some_and(|e| matches!(e.kind(), IoKind::TimedOut | IoKind::WouldBlock))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_openai_http(
    url: &str,
    api_key: &str,
    body: JsonValue,
    agent: ConceptId,
    request: u64,
    shared: &OpenAiSharedState,
    model: &str,
    is_local_endpoint: bool,
) -> Reply {
    let timeouts = shared.timeouts;
    let started = std::time::Instant::now();
    for attempt in 0..=MAX_TRANSIENT_RETRIES {
        let resp = match post_openai_json(url, api_key, &body, agent, request, timeouts) {
            Ok(r) => r,
            Err(err) => {
                if err.retryable {
                    if let Some(&delay_ms) = RETRY_BACKOFF_MS.get(attempt) {
                        thread::sleep(Duration::from_millis(delay_ms));
                        continue;
                    }
                }
                return err.reply;
            }
        };
        let json: JsonValue = match resp.into_json() {
            Ok(v) => v,
            Err(e) => {
                let msg = e.to_string();
                if is_retryable_stream_error(&msg) {
                    if let Some(&delay_ms) = RETRY_BACKOFF_MS.get(attempt) {
                        thread::sleep(Duration::from_millis(delay_ms));
                        continue;
                    }
                }
                return Reply::fail(agent, request, format!("openai json error: {msg}"));
            }
        };
        return parse_openai_response_with_meter(
            &json,
            agent,
            request,
            &shared.pending_calls,
            shared.telemetry.as_ref(),
            model,
            is_local_endpoint,
            shared.meter_sink.as_ref(),
            Some(started.elapsed().as_millis() as u64),
            shared.context_config.pricing,
        );
    }
    Reply::fail(agent, request, "openai request exhausted retries")
}

/// Parámetros inmutables de una llamada SSE `chat/completions`
/// (`SDD-03` Fase 2: incluye el modelo/endpoint reales de la llamada para
/// telemetría por llamada). `pub(crate)` para `DynamicLlmDriver`.
pub(crate) struct OpenAiStreamTarget<'a> {
    pub(crate) url: &'a str,
    pub(crate) api_key: &'a str,
    pub(crate) agent: ConceptId,
    pub(crate) request: u64,
    pub(crate) shared: &'a OpenAiSharedState,
    pub(crate) preview: Option<&'a StreamPreviewHandle>,
    pub(crate) model: &'a str,
    pub(crate) is_local_endpoint: bool,
}

pub(crate) fn execute_openai_stream_http(target: OpenAiStreamTarget<'_>, body: JsonValue) -> Reply {
    let timeouts = target.shared.timeouts;
    let started = std::time::Instant::now();
    for attempt in 0..=MAX_TRANSIENT_RETRIES {
        let resp = match post_openai_json(
            target.url,
            target.api_key,
            &body,
            target.agent,
            target.request,
            timeouts,
        ) {
            Ok(r) => r,
            Err(err) => {
                if let Some(prev) = target.preview {
                    prev.clear_for(target.agent.0, target.request);
                }
                if err.retryable {
                    if let Some(&delay_ms) = RETRY_BACKOFF_MS.get(attempt) {
                        thread::sleep(Duration::from_millis(delay_ms));
                        continue;
                    }
                }
                return err.reply;
            }
        };
        let reader = BufReader::new(resp.into_reader());
        let json = match accumulate_openai_sse_reader(
            reader,
            target.agent,
            target.request,
            target.preview,
        ) {
            Ok(v) => v,
            Err(e) => {
                if let Some(prev) = target.preview {
                    prev.clear_for(target.agent.0, target.request);
                }
                if is_retryable_stream_error(&e) {
                    if let Some(&delay_ms) = RETRY_BACKOFF_MS.get(attempt) {
                        thread::sleep(Duration::from_millis(delay_ms));
                        continue;
                    }
                }
                return Reply::fail(
                    target.agent,
                    target.request,
                    format!("openai stream error: {e}"),
                );
            }
        };
        if let Some(prev) = target.preview {
            prev.clear_for(target.agent.0, target.request);
        }
        return parse_openai_response_with_meter(
            &json,
            target.agent,
            target.request,
            &target.shared.pending_calls,
            target.shared.telemetry.as_ref(),
            target.model,
            target.is_local_endpoint,
            target.shared.meter_sink.as_ref(),
            Some(started.elapsed().as_millis() as u64),
            target.shared.context_config.pricing,
        );
    }
    Reply::fail(
        target.agent,
        target.request,
        "openai stream exhausted retries",
    )
}

/// Adaptador síncrono para endpoints compatibles con OpenAI `/v1/chat/completions`.
pub struct OpenAiResponder {
    api_key: String,
    model: String,
    api_base: String,
    shared: OpenAiSharedState,
}

impl OpenAiResponder {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        let mut shared = OpenAiSharedState::default();
        shared.enable_meter_outbox();
        Self {
            api_key: api_key.into(),
            model: model.into(),
            api_base: DEFAULT_OPENAI_API_BASE.to_string(),
            shared,
        }
    }

    pub fn with_api_base(mut self, api_base: Option<String>) -> Self {
        if let Some(base) = api_base {
            let trimmed = base.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                self.api_base = trimmed.to_string();
            }
        }
        self
    }

    pub fn with_project_instructions(mut self, instructions: impl Into<String>) -> Self {
        self.shared.project_instructions = Arc::new(instructions.into());
        self
    }

    pub fn with_telemetry(mut self, telemetry: SessionTelemetryHandle) -> Self {
        self.shared.telemetry = Some(telemetry);
        self
    }

    pub fn with_context_config(mut self, cfg: TieredContextConfig) -> Self {
        self.shared.context_config = cfg;
        self
    }

    pub fn with_effort(mut self, effort: Option<ReasoningEffort>) -> Self {
        self.shared.effort = effort;
        self
    }

    pub fn with_harness(mut self, harness: crate::llm_profile::LlmHarness) -> Self {
        self.shared.harness = harness;
        self
    }

    pub fn with_external_driver_ids(mut self, driver_ids: Vec<String>) -> Self {
        self.shared.driver_ids = driver_ids;
        self
    }

    /// Schemas MCP `mcp__*` a declarar en el body (`SDD-04 REQ-04.3`).
    pub fn with_mcp_schemas(mut self, mcp_schemas: Arc<Vec<ToolSchema>>) -> Self {
        self.shared.mcp_schemas = mcp_schemas;
        self
    }

    /// `FIX-02`: timeouts HTTP de las llamadas al proveedor (connect/read).
    pub fn with_llm_timeouts(mut self, timeouts: LlmTimeouts) -> Self {
        self.shared.timeouts = timeouts;
        self
    }
}

impl Responder for OpenAiResponder {
    fn take_ingress_events(&mut self) -> Vec<(String, Vec<u8>)> {
        let reports = self
            .shared
            .meter_outbox
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default();
        reports
            .into_iter()
            .map(|r| (onyx_soul_agents::METER_SOURCE.to_string(), r.encode()))
            .collect()
    }

    fn respond(&mut self, req: &AgentView) -> Option<Reply> {
        if let Some(queued_reply) = next_queued_call(&self.shared.pending_calls, req) {
            return Some(queued_reply);
        }
        let is_local = is_loopback_host(api_base_host(&self.api_base));
        let url = format!("{}/chat/completions", self.api_base);
        let body = build_openai_request_body_with_harness(
            req,
            &self.model,
            self.shared.context_config,
            &self.shared.project_instructions,
            self.shared.effort,
            false,
            &self.shared.driver_ids,
            &self.shared.mcp_schemas,
            self.shared.harness,
        );
        Some(execute_openai_http(
            &url,
            &self.api_key,
            body,
            req.agent,
            req.request,
            &self.shared,
            &self.model,
            is_local,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_agent_view(agent_id: u64, request: u64) -> AgentView {
        AgentView {
            agent: ConceptId(agent_id),
            request,
            name: "test".to_string(),
            goal: "inspect crate".to_string(),
            tools: vec!["fs_read".to_string(), "fs_edit".to_string()],
            memory: vec![],
            pending_approval: None,
            props: vec![],
        }
    }

    #[test]
    fn openai_request_body_maps_tools_and_memory_with_lowercase_schemas() {
        let mut req = dummy_agent_view(1, 3);
        req.memory = vec![
            (
                "call".to_string(),
                r#"fs_read {"path":"src/lib.rs"}"#.to_string(),
            ),
            ("observe".to_string(), "OLD_READ".to_string()),
            (
                "call".to_string(),
                r#"fs_edit {"path":"src/lib.rs","old_text":"a","new_text":"b"}"#.to_string(),
            ),
            ("observe".to_string(), "edited".to_string()),
            ("denied".to_string(), "user declined write".to_string()),
        ];

        let body = build_openai_request_body(
            &req,
            "gpt-4o",
            TieredContextConfig::default(),
            "Project notes.",
            Some(ReasoningEffort::Medium),
            true,
            &[],
            &[],
        );
        assert_eq!(body["model"], "gpt-4o");
        assert_eq!(body["stream"], true);
        assert_eq!(body["reasoning_effort"], "medium");
        assert_eq!(body["stream_options"]["include_usage"], true);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "fs_read");
        assert_eq!(msgs[3]["role"], "tool");
        assert!(msgs[3]["content"].as_str().unwrap().contains("superseded"));
        // Unpaired denial falls back safely to `user` role rather than orphan `tool` role.
        assert_eq!(msgs.last().unwrap()["role"], "user");

        let tools = body["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["function"]["parameters"]["type"], "object");
    }

    #[test]
    fn openai_request_body_declares_mcp_tools_filtered_by_spec_with_lowercase_types() {
        use std::borrow::Cow;
        let mut req = dummy_agent_view(1, 3);
        req.tools = vec![
            "fs_read".to_string(),
            "mcp__mock__echo".to_string(),
            // En el spec pero ausente del registro: no debe declararse.
            "mcp__mock__ghost".to_string(),
        ];
        let mcp = vec![ToolSchema {
            name: Cow::Owned("mcp__mock__echo".to_string()),
            description: Cow::Owned("echo de texto".to_string()),
            // Tipos en mayúsculas: la normalización debe dejarlos en minúsculas.
            parameters: json!({"type": "OBJECT", "properties": {"text": {"type": "String"}}}),
            requires_approval: true,
        }];
        let body = build_openai_request_body(
            &req,
            "gpt-4o",
            TieredContextConfig::default(),
            "",
            None,
            true,
            &[],
            &mcp,
        );
        let tools = body["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"mcp__mock__echo"), "{names:?}");
        assert!(!names.contains(&"mcp__mock__ghost"), "{names:?}");
        let mcp_tool = tools
            .iter()
            .find(|t| t["function"]["name"] == "mcp__mock__echo")
            .unwrap();
        assert_eq!(mcp_tool["function"]["parameters"]["type"], "object");
        assert_eq!(
            mcp_tool["function"]["parameters"]["properties"]["text"]["type"],
            "string"
        );
    }

    #[test]
    fn openai_sse_reader_accumulates_content_deltas_and_chunked_tool_calls() {
        let preview = StreamPreviewHandle::new();
        let telemetry = SessionTelemetryHandle::new("gpt-4o", false);
        let text_sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning_content\":\"plan first \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Hola \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"OpenAI!\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":6400,\"completion_tokens\":210,\"prompt_tokens_details\":{\"cached_tokens\":3200}}}\n\n",
            "data: [DONE]\n"
        );
        let pending = PendingCallQueue::default();
        let json = accumulate_openai_sse_reader(
            BufReader::new(text_sse.as_bytes()),
            ConceptId(2),
            5,
            Some(&preview),
        )
        .unwrap();
        let prev_snap = preview.get().unwrap();
        assert_eq!(prev_snap.text, "Hola OpenAI!");
        assert_eq!(prev_snap.thought, "plan first ");
        let reply = parse_openai_response(
            &json,
            ConceptId(2),
            5,
            &pending,
            Some(&telemetry),
            "gpt-4o",
            false,
        );
        assert_eq!(reply, Reply::done(ConceptId(2), 5, "Hola OpenAI!"));
        let snap = telemetry.snapshot();
        assert_eq!(snap.last_turn.input_tokens, 6_400);
        assert_eq!(snap.last_turn.cached_input_tokens, 3_200);
        assert_eq!(snap.last_turn.output_tokens, 210);
        assert!(snap.format_status_bar().contains("cache 3.2k"));

        preview.clear();
        let tool_sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"fs_read\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"lib.rs\\\"}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"function\":{\"name\":\"git_status\",\"arguments\":\"{}\"}}]}}]}\n\n",
            "data: [DONE]\n"
        );
        let tool_json = accumulate_openai_sse_reader(
            BufReader::new(tool_sse.as_bytes()),
            ConceptId(2),
            6,
            Some(&preview),
        )
        .unwrap();
        let r1 =
            parse_openai_response(&tool_json, ConceptId(2), 6, &pending, None, "gpt-4o", false);
        assert!(format!("{r1:?}").contains("fs_read"), "{r1:?}");
        assert!(format!("{r1:?}").contains("lib.rs"), "{r1:?}");

        let mut follow_req = dummy_agent_view(2, 7);
        follow_req.memory = vec![
            ("call".to_string(), "fs_read {}".to_string()),
            ("observe".to_string(), "ok".to_string()),
        ];
        let next = next_queued_call(&pending, &follow_req).unwrap();
        assert!(format!("{next:?}").contains("git_status"), "{next:?}");
    }

    #[test]
    fn openai_sse_tolerates_chunk_decode_error_after_finish_reason_and_flags_truncated_streams() {
        struct ChunkErrorReader {
            data: Vec<u8>,
            pos: usize,
        }
        impl std::io::Read for ChunkErrorReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.pos < self.data.len() {
                    let n = (self.data.len() - self.pos).min(buf.len());
                    buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                    self.pos += n;
                    Ok(n)
                } else {
                    Err(std::io::Error::other("Error while decoding chunks"))
                }
            }
        }

        // Complete response followed by abrupt proxy chunk termination must succeed cleanly.
        let complete = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"42 tildes\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n"
        );
        let reader_ok = BufReader::new(ChunkErrorReader {
            data: complete.as_bytes().to_vec(),
            pos: 0,
        });
        let json = accumulate_openai_sse_reader(reader_ok, ConceptId(2), 1, None).unwrap();
        let reply = parse_openai_response(
            &json,
            ConceptId(2),
            1,
            &PendingCallQueue::default(),
            None,
            "gpt-4o",
            false,
        );
        assert_eq!(reply, Reply::done(ConceptId(2), 1, "42 tildes"));

        // Mid-stream truncation before `finish_reason` must return a retryable error.
        let truncated = "data: {\"choices\":[{\"delta\":{\"content\":\"incompl\"}}]}\n\n";
        let reader_err = BufReader::new(ChunkErrorReader {
            data: truncated.as_bytes().to_vec(),
            pos: 0,
        });
        let err = accumulate_openai_sse_reader(reader_err, ConceptId(2), 2, None).unwrap_err();
        assert!(is_retryable_stream_error(&err), "{err}");

        // `FIX-03`: EOF limpio (sin error de lectura) sin `finish_reason` ni
        // `[DONE]` es un stream truncado: error reintenable, nunca default `"stop"`
        // (el corte con error de lectura queda cubierto en el caso anterior).
        let clean_eof = "data: {\"choices\":[{\"delta\":{\"content\":\"incompl\"}}]}\n\n";
        let err = accumulate_openai_sse_reader(
            BufReader::new(clean_eof.as_bytes()),
            ConceptId(2),
            3,
            None,
        )
        .unwrap_err();
        assert!(err.contains("truncated SSE stream"), "{err}");
        assert!(is_retryable_stream_error(&err), "{err}");
    }

    /// `FIX-02` (criterio 2): un proveedor que acepta la conexión y **no
    /// responde nunca** debe terminar en **un solo presupuesto de read** con
    /// un error clasificado (`timeout_read` → `Io`/`TimedOut`), no colgar, y
    /// **sin reintentos** (cierre de auditoría: el timeout de read no es
    /// reintenable). Antes del fix, ureq sin `timeout_read` se bloqueaba
    /// eternamente en el read.
    #[test]
    fn silent_provider_terminates_with_classified_error_within_timeout() {
        use std::net::TcpListener;
        use std::time::Instant;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/chat/completions", listener.local_addr().unwrap());
        // Acepta (connect OK) y se queda mudo hasta que el test lo libere.
        let (release, wait_release) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let (conn, _) = listener.accept().unwrap();
            let _conn = conn; // abierto y silencioso
            let _ = wait_release.recv();
        });

        let shared = OpenAiSharedState {
            timeouts: LlmTimeouts {
                connect: Duration::from_secs(2),
                read: Duration::from_secs(1),
            },
            ..Default::default()
        };
        let body = json!({"model": "gpt-4o", "messages": []});
        let start = Instant::now();
        let reply = execute_openai_http(
            &url,
            "test-key",
            body,
            ConceptId(1),
            7,
            &shared,
            "gpt-4o",
            true,
        );
        let elapsed = start.elapsed();
        // Sin reintentos (el timeout de read no es reintenable): con
        // read=1 s el fallo llega en el primer intento (~1 s). La cota
        // < 4 s demuestra que no reintentó 3 veces (~4,6 s) y acota frente
        // al hang eterno del pre-fix.
        assert!(
            elapsed < Duration::from_secs(4),
            "el proveedor mudo debe fallar en el primer intento (elapsed: {elapsed:?})"
        );
        assert!(
            matches!(reply.verb, onyx_soul_agents::Verb::Fail),
            "se esperaba un fallo clasificado, se obtuvo: {reply:?}"
        );
        assert!(
            reply.payload.contains("transport error (Io)"),
            "se esperaba un error de transporte clasificado (Io), se obtuvo: {}",
            reply.payload
        );
        // El detalle exacto del timeout depende de la plataforma: ureq
        // normaliza a `"timed out reading response"` en Unix, pero en
        // Windows el mensaje del SO `10060` (WSAETIMEDOUT) llega traducido.
        // En ambas, la clasificación es timeout de read.
        #[cfg(unix)]
        assert!(
            reply.payload.contains("timed out"),
            "se esperaba timeout de read clasificado, se obtuvo: {}",
            reply.payload
        );
        #[cfg(windows)]
        assert!(
            reply.payload.contains("10060"),
            "se esperaba timeout de read clasificado (WSAETIMEDOUT), se obtuvo: {}",
            reply.payload
        );
        drop(release);
        let _ = holder.join();
    }
}

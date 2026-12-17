//! Presupuesto de contexto por niveles (`TieredContextConfig`), compactación determinista
//! (`Tier 0` / `Tier 1` / `Tier 2`), estabilidad de prefijo para Prompt Caching y telemetría
//! normalizada de tokens (`TokenUsage` / `SessionTelemetry`).
//!
//! Compartido por `gemini.rs`, `openai.rs`, `command.rs` y `tui.rs` sin introducir
//! dependencias en `onyx-core` ni `onyx-soul-agents`.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value as JsonValue;

use onyx_soul_agents::{AgentView, ConceptId, MeterReport};

pub const DEFAULT_MODEL_CONTEXT_TOKENS: usize = 200_000;
pub const DEFAULT_KEEP_RECENT_TOOL_OUTPUTS: usize = 10;
/// Tamaño mínimo en bytes para que una observación antigua se resuma a Tier 1 por
/// antigüedad fuera de presión de `soft_char_budget` (`improve-agent-context-ergonomics`).
pub const DEFAULT_MIN_TIER1_SUMMARY_BYTES: usize = 4096;
pub const DEFAULT_SOFT_CHAR_BUDGET: usize = 120_000;
pub const DEFAULT_AUTO_COMPACT_RATIO: f32 = 0.80;
pub const DEFAULT_CONTEXT_BUDGET_BYTES: usize = DEFAULT_SOFT_CHAR_BUDGET;
pub const COMPACT_MARKER: &str = "[/compact] ";

/// Nivel de esfuerzo de razonamiento / thinking solicitado al proveedor LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningEffort {
    Low,
    Medium,
    High,
}

impl ReasoningEffort {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Self::Low),
            "medium" | "med" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            other => Err(format!(
                "unsupported reasoning effort `{other}` (expected `low`, `medium`, or `high`)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn as_gemini_level(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
        }
    }
}

/// Compatibilidad con la API previa de presupuesto por bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextBudget {
    pub max_memory_bytes: usize,
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self {
            max_memory_bytes: DEFAULT_CONTEXT_BUDGET_BYTES,
        }
    }
}

/// Nivel de retención asignado a una observación de herramienta en el contexto proyectado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolOutputTier {
    /// Contenido íntegro (últimas N salidas dentro del presupuesto blando).
    Tier0Full,
    /// Resumen estructural determinista preservando coordenadas (ruta, líneas, símbolos/hits, exit code).
    Tier1Summary,
    /// Bloque de resumen de sesión tras frontera `/compact` o auto-compactación.
    Tier2Compacted,
}

/// Precios por millón de tokens declarados en el perfil LLM activo (proposal2 D-1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelPricing {
    pub input_per_million: f64,
    pub cached_input_per_million: f64,
    pub output_per_million: f64,
}

impl ModelPricing {
    /// Resuelve precios explícitos del perfil; `price_in` y `price_out` son
    /// obligatorios para considerar el precio conocido, `price_cached_in` cae a
    /// `price_in` si se omite.
    pub fn from_profile(
        price_in: Option<f64>,
        price_cached_in: Option<f64>,
        price_out: Option<f64>,
    ) -> Option<Self> {
        let input = price_in?;
        let output = price_out?;
        if !input.is_finite() || !output.is_finite() || input < 0.0 || output < 0.0 {
            return None;
        }
        let cached = price_cached_in.unwrap_or(input);
        if !cached.is_finite() || cached < 0.0 {
            return None;
        }
        Some(Self {
            input_per_million: input,
            cached_input_per_million: cached,
            output_per_million: output,
        })
    }

    pub fn cost_usd(self, usage: TokenUsage) -> f64 {
        let uncached_in = usage.input_tokens.saturating_sub(usage.cached_input_tokens);
        let billed_out = usage.output_tokens.saturating_add(usage.reasoning_tokens);
        (uncached_in as f64 / 1_000_000.0) * self.input_per_million
            + (usage.cached_input_tokens as f64 / 1_000_000.0) * self.cached_input_per_million
            + (billed_out as f64 / 1_000_000.0) * self.output_per_million
    }
}

/// Configuración de presupuesto de contexto por niveles (SDD-01).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TieredContextConfig {
    /// Ventana máxima estimada del modelo activo (en tokens).
    pub model_context_tokens: usize,
    /// Salidas de herramientas recientes preservadas íntegramente.
    pub keep_recent_tool_outputs: usize,
    /// Tamaño mínimo (en bytes) para degradar a Tier 1 por antigüedad mientras no
    /// se supere `soft_char_budget`: las lecturas pequeñas acotadas se conservan íntegras.
    pub min_summary_bytes: usize,
    /// Presupuesto blando en bytes antes de degradar salidas antiguas a Tier 1.
    pub soft_char_budget: usize,
    /// Umbral de llenado (`0.0..=1.0`) para auto-compactación Tier 2.
    pub auto_compact_ratio: f32,
    /// Precios explícitos del perfil activo (proposal2 D-1/D-3); `None` usa la tabla built-in.
    pub pricing: Option<ModelPricing>,
}

impl Default for TieredContextConfig {
    fn default() -> Self {
        Self {
            model_context_tokens: DEFAULT_MODEL_CONTEXT_TOKENS,
            keep_recent_tool_outputs: DEFAULT_KEEP_RECENT_TOOL_OUTPUTS,
            min_summary_bytes: DEFAULT_MIN_TIER1_SUMMARY_BYTES,
            soft_char_budget: DEFAULT_SOFT_CHAR_BUDGET,
            auto_compact_ratio: DEFAULT_AUTO_COMPACT_RATIO,
            pricing: None,
        }
    }
}

impl TieredContextConfig {
    #[allow(dead_code)]
    pub fn for_model(model: &str) -> Self {
        Self {
            model_context_tokens: model_context_window(model),
            ..Self::default()
        }
    }

    /// Resuelve ventana y precios con la precedencia de proposal2 D-1: perfil >
    /// tabla built-in > 200 000.
    pub fn for_model_with_limits(
        model: &str,
        context_tokens: Option<usize>,
        pricing: Option<ModelPricing>,
    ) -> Self {
        Self {
            model_context_tokens: context_tokens.unwrap_or_else(|| model_context_window(model)),
            pricing,
            ..Self::default()
        }
    }
}

impl From<ContextBudget> for TieredContextConfig {
    fn from(b: ContextBudget) -> Self {
        Self {
            soft_char_budget: b.max_memory_bytes,
            ..Self::default()
        }
    }
}

/// Entrada proyectada agnóstica de proveedor lista para serializar a Gemini u OpenAI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectedTurn {
    User(String),
    AssistantText(String),
    ToolCall {
        call_index: usize,
        call_id: String,
        name: String,
        args_json: String,
    },
    ToolObserve {
        call_id: Option<String>,
        name: String,
        content: String,
        tier: ToolOutputTier,
        is_toon: bool,
        is_superseded: bool,
    },
    ToolError {
        call_id: Option<String>,
        name: String,
        error: String,
    },
    ToolDenied {
        call_id: Option<String>,
        name: String,
        reason: String,
    },
}

impl ProjectedTurn {
    pub fn byte_len(&self) -> usize {
        match self {
            Self::User(s) | Self::AssistantText(s) => s.len(),
            Self::ToolCall {
                name, args_json, ..
            } => name.len() + args_json.len(),
            Self::ToolObserve { content, .. } => content.len(),
            Self::ToolError { error, .. } => error.len(),
            Self::ToolDenied { reason, .. } => reason.len(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProjectedMemory {
    pub turns: Vec<ProjectedTurn>,
    pub total_bytes: usize,
    pub highest_tier: ToolOutputTier,
}

fn normalize_tool_path(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .replace('\\', "/")
}

fn extract_call_str_arg(args_json: &str, key: &str) -> Option<String> {
    let parsed: JsonValue = serde_json::from_str(args_json).ok()?;
    parsed
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn extract_call_u64_arg(args_json: &str, key: &str) -> Option<u64> {
    let parsed: JsonValue = serde_json::from_str(args_json).ok()?;
    parsed.get(key).and_then(|v| v.as_u64())
}

fn extract_call_path(args_json: &str) -> Option<String> {
    extract_call_str_arg(args_json, "path").map(|p| normalize_tool_path(&p))
}

/// Rutas afectadas por una llamada de edición: `fs_batch_edit` puede tocar varias
/// (`files[].path`); el resto usa `path` como hasta ahora.
fn extract_call_paths(tool: &str, args_json: &str) -> Vec<String> {
    if tool == "fs_batch_edit" {
        let Some(parsed) = serde_json::from_str::<JsonValue>(args_json).ok() else {
            return Vec::new();
        };
        return parsed
            .get("files")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.get("path").and_then(|v| v.as_str()))
            .map(normalize_tool_path)
            .collect();
    }
    extract_call_path(args_json).into_iter().collect()
}

/// Identifica observaciones `fs_read` invalidadas por un `fs_edit` / `fs_write` /
/// `fs_batch_edit` posterior sobre el mismo archivo dentro de `memory`.
pub(crate) fn find_superseded_reads(memory: &[(String, String)]) -> HashMap<usize, String> {
    let mut read_observe_indices: HashMap<String, Vec<usize>> = HashMap::new();
    let mut superseded: HashMap<usize, String> = HashMap::new();
    let mut last_call: Option<(String, Vec<String>)> = None;

    for (idx, (kind, text)) in memory.iter().enumerate() {
        match kind.as_str() {
            "call" => {
                let (tool, args) = match text.split_once(' ') {
                    Some((t, a)) => (t, a),
                    None => (text.as_str(), "{}"),
                };
                last_call = Some((tool.to_string(), extract_call_paths(tool, args)));
            }
            "observe" => {
                if let Some((tool, paths)) = last_call.take() {
                    if tool == "fs_read" {
                        if let Some(path) = paths.into_iter().next() {
                            read_observe_indices.entry(path).or_default().push(idx);
                        }
                    } else if matches!(tool.as_str(), "fs_write" | "fs_edit" | "fs_batch_edit") {
                        for path in paths {
                            if let Some(indices) = read_observe_indices.remove(&path) {
                                for old_idx in indices {
                                    superseded.insert(old_idx, path.clone());
                                }
                            }
                        }
                    }
                }
            }
            "tool_error" | "denied" => {
                last_call = None;
            }
            _ => {}
        }
    }
    superseded
}

fn fnv1a_8hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", (hash ^ (hash >> 32)) as u32)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn infer_read_line_range(call_args: &str, output: &str) -> Option<(u64, u64)> {
    let arg_start = extract_call_u64_arg(call_args, "start_line");
    let arg_end = extract_call_u64_arg(call_args, "end_line");
    if let (Some(a), Some(b)) = (arg_start, arg_end) {
        return Some((a, b));
    }
    let mut first: Option<u64> = None;
    let mut last: Option<u64> = None;
    for line in output.lines() {
        if let Some((num_part, _)) = line.split_once(':') {
            if let Ok(n) = num_part.trim().parse::<u64>() {
                if first.is_none() {
                    first = Some(n);
                }
                last = Some(n);
            }
        }
    }
    match (arg_start.or(first), arg_end.or(last)) {
        (Some(a), Some(b)) => Some((a, b)),
        (Some(a), None) => Some((a, a)),
        _ => None,
    }
}

/// Genera un resumen estructural determinista Tier 1 para una salida antigua de herramienta,
/// conservando coordenadas verificables (ruta, rango de líneas, símbolos/hits, exit code)
/// sin incluir ticks ni índices relativos para preservar estabilidad de Prompt Caching.
pub fn summarize_tool_output_tier1(tool_name: &str, call_args: &str, output: &str) -> String {
    let bytes = output.len();
    match tool_name {
        "fs_read" => {
            let path = extract_call_path(call_args).unwrap_or_else(|| "?".to_string());
            let sha = fnv1a_8hex(output.as_bytes());
            if let Some((a, b)) = infer_read_line_range(call_args, output) {
                format!("[summary fs_read {path} lines {a}..{b} ({bytes}B, sha:{sha})]")
            } else {
                let lines = output.lines().count();
                format!("[summary fs_read {path} ({lines} lines, {bytes}B, sha:{sha})]")
            }
        }
        "scent_outline" | "scent_impact" | "scent_references" => {
            let target = extract_call_str_arg(call_args, "path")
                .or_else(|| extract_call_str_arg(call_args, "target"))
                .unwrap_or_else(|| ".".to_string());
            let mut total: Option<usize> = None;
            let mut row_count = 0usize;
            let mut top_symbols: Vec<String> = Vec::new();
            for line in output.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with("@TOON") {
                    continue;
                }
                if let Some(rest) = trimmed.strip_prefix("# total:") {
                    total = rest.trim().parse::<usize>().ok();
                    continue;
                }
                if trimmed.starts_with('#') {
                    continue;
                }
                row_count += 1;
                if top_symbols.len() < 5 {
                    let sym = trimmed
                        .split('|')
                        .next()
                        .map(str::trim)
                        .unwrap_or("")
                        .to_string();
                    if !sym.is_empty() && !top_symbols.contains(&sym) {
                        top_symbols.push(sym);
                    }
                }
            }
            let total_n = total.unwrap_or(row_count);
            let top = if top_symbols.is_empty() {
                "-".to_string()
            } else {
                top_symbols.join(", ")
            };
            format!("[summary {tool_name} {target}: {total_n} symbols, top: {top}]")
        }
        "code_search" => {
            let pat = extract_call_str_arg(call_args, "pattern").unwrap_or_default();
            let mut hits = 0usize;
            let mut files = BTreeSet::new();
            for line in output.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with("...[") || trimmed == "--" {
                    continue;
                }
                if let Some((file, rest)) = trimmed.split_once(':') {
                    if rest
                        .split_once(':')
                        .and_then(|(ln, _)| ln.trim().parse::<u64>().ok())
                        .is_some()
                    {
                        hits += 1;
                        files.insert(file.trim().to_string());
                    }
                }
            }
            format!(
                "[summary code_search '{}': {hits} hits in {} files]",
                truncate_chars(&pat, 48),
                files.len()
            )
        }
        "glob_files" => {
            let pat = extract_call_str_arg(call_args, "pattern").unwrap_or_default();
            let files: Vec<&str> = output
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with("...") && *l != "no files matched")
                .collect();
            let top: Vec<&str> = files.iter().take(5).copied().collect();
            if files.is_empty() {
                format!(
                    "[summary glob_files '{}': 0 files]",
                    truncate_chars(&pat, 48)
                )
            } else {
                format!(
                    "[summary glob_files '{}': {} files (top: {})]",
                    truncate_chars(&pat, 48),
                    files.len(),
                    truncate_chars(&top.join(", "), 180)
                )
            }
        }
        "service_status" | "service_start" | "service_stop" => {
            let id = extract_call_str_arg(call_args, "id").unwrap_or_else(|| "all".to_string());
            let first = output
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty() && *l != "@TOON v1" && !l.starts_with('#'))
                .unwrap_or("ok");
            format!(
                "[summary {tool_name} ({id}): {}]",
                truncate_chars(first, 140)
            )
        }
        "service_logs" => {
            let id = extract_call_str_arg(call_args, "id").unwrap_or_default();
            let non_empty: Vec<&str> = output
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            let tail_start = non_empty.len().saturating_sub(4);
            let tail = truncate_chars(&non_empty[tail_start..].join(" | "), 220);
            format!(
                "[summary service_logs '{id}' ({} lines, {bytes}B): {tail}]",
                non_empty.len()
            )
        }
        "service_exec" => {
            let id = extract_call_str_arg(call_args, "id").unwrap_or_default();
            let cmd = extract_call_str_arg(call_args, "command").unwrap_or_default();
            let exit_code = extract_exit_code(output).unwrap_or_else(|| "?".to_string());
            format!(
                "[summary service_exec '{id}' '{}' exit={exit_code} ({bytes}B)]",
                truncate_chars(&cmd, 64)
            )
        }
        "shell_exec" => {
            let cmd = extract_call_str_arg(call_args, "command").unwrap_or_default();
            let exit_code = extract_exit_code(output).unwrap_or_else(|| "?".to_string());
            let non_empty: Vec<&str> = output
                .lines()
                .map(str::trim)
                .filter(|l| {
                    !l.is_empty() && !l.starts_with("exit_code:") && !l.starts_with("exit=")
                })
                .collect();
            let tail_start = non_empty.len().saturating_sub(5);
            let tail = truncate_chars(&non_empty[tail_start..].join(" | "), 240);
            format!(
                "[summary shell_exec '{}' exit={exit_code} ({bytes}B): {tail}]",
                truncate_chars(&cmd, 64)
            )
        }
        _ => {
            let lines = output.lines().count();
            let preview = output
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|l| truncate_chars(l, 120))
                .unwrap_or_default();
            format!("[summary {tool_name} ({lines} lines, {bytes}B): {preview}]")
        }
    }
}

fn extract_exit_code(output: &str) -> Option<String> {
    for line in output.lines().take(5) {
        let lower = line.trim().to_ascii_lowercase();
        for prefix in ["exit_code:", "exit_code=", "exit:", "exit=", "status="] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                let token = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches([',', ';', ')']);
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

/// Construye un resumen determinista estructurado para `/compact` o auto-compactación Tier 2,
/// preservando hechos verificables: objetivo, plan activo, archivos leídos/modificados,
/// errores recientes, últimas conclusiones y directiva opcional del usuario.
pub fn build_compaction_summary(
    goal: &str,
    memory: &[(String, String)],
    active_plan: Option<&str>,
    focus: Option<&str>,
) -> String {
    let start_idx = memory
        .iter()
        .rposition(|(k, t)| k == "system" && t.starts_with(COMPACT_MARKER))
        .unwrap_or(0);

    let mut files_read = BTreeSet::new();
    let mut files_modified = BTreeSet::new();
    let mut files_found = BTreeSet::new();
    let mut tools_used = BTreeSet::new();
    let mut recent_errors: Vec<String> = Vec::new();
    let mut recent_says: Vec<String> = Vec::new();
    let mut user_prompts: Vec<String> = Vec::new();
    let mut prior_summary: Option<String> = None;
    let mut last_call_tool: Option<String> = None;

    let focus_keywords = focus.map(extract_focus_keywords).unwrap_or_default();
    let mut focus_candidates: Vec<(usize, usize, String)> = Vec::new();

    for (idx, (kind, text)) in memory.iter().enumerate().skip(start_idx) {
        match kind.as_str() {
            "system" if idx == start_idx && text.starts_with(COMPACT_MARKER) => {
                if let Some(rest) = text.strip_prefix(COMPACT_MARKER) {
                    prior_summary = Some(truncate_chars(rest.trim(), 600));
                }
            }
            "user" => {
                user_prompts.push(truncate_chars(text.trim(), 160));
            }
            "call" => {
                let (tool, args) = match text.split_once(' ') {
                    Some((t, a)) => (t, a),
                    None => (text.as_str(), "{}"),
                };
                tools_used.insert(tool.to_string());
                last_call_tool = Some(tool.to_string());
                match tool {
                    "fs_read" => {
                        if let Some(path) = extract_call_path(args) {
                            files_read.insert(path);
                        }
                    }
                    "fs_write" | "fs_edit" => {
                        if let Some(path) = extract_call_path(args) {
                            files_modified.insert(path);
                        }
                    }
                    "fs_batch_edit" => {
                        for path in extract_call_paths(tool, args) {
                            files_modified.insert(path);
                        }
                    }
                    _ => {}
                }
            }
            "observe" => {
                if last_call_tool.as_deref() == Some("code_search") {
                    for line in text.lines() {
                        let trimmed = line.trim();
                        if let Some((file, rest)) = trimmed.split_once(':') {
                            if rest
                                .split_once(':')
                                .and_then(|(ln, _)| ln.trim().parse::<u64>().ok())
                                .is_some()
                            {
                                files_found.insert(file.trim().to_string());
                            }
                        }
                    }
                }
                if !focus_keywords.is_empty() {
                    if let Some((score, snippet)) =
                        extract_focus_snippet(text, &focus_keywords, 280)
                    {
                        let label = last_call_tool.as_deref().unwrap_or("observe");
                        focus_candidates.push((score, idx, format!("[{label}] {snippet}")));
                    }
                }
            }
            "tool_error" | "denied" => {
                let trimmed = text.trim();
                recent_errors.push(truncate_chars(trimmed, 180));
                if !focus_keywords.is_empty() {
                    if let Some((score, snippet)) =
                        extract_focus_snippet(trimmed, &focus_keywords, 220)
                    {
                        focus_candidates.push((score, idx, format!("[{kind}] {snippet}")));
                    }
                }
            }
            "say" => {
                let trimmed = text.trim();
                recent_says.push(truncate_chars(trimmed, 240));
                if !focus_keywords.is_empty() {
                    if let Some((score, snippet)) =
                        extract_focus_snippet(trimmed, &focus_keywords, 280)
                    {
                        focus_candidates.push((score, idx, format!("[say] {snippet}")));
                    }
                }
            }
            _ => {}
        }
    }

    // `proposal1` task 4.3: plantilla de checkpoint con layout fijo de cinco
    // secciones, siempre presentes y en este orden: goal, decisions, done,
    // pending, files. Las etiquetas internas se conservan para no perder
    // información útil del resumen anterior.
    let mut goal_items = Vec::new();
    let goal_trim = goal.trim();
    if !goal_trim.is_empty() {
        goal_items.push(truncate_chars(goal_trim, 240));
    }
    if let Some(f) = focus.map(str::trim).filter(|s| !s.is_empty()) {
        goal_items.push(format!("focus: {f}"));
    }

    let mut decision_items = Vec::new();
    if let Some(prev) = prior_summary {
        decision_items.push(format!("prior_summary: {prev}"));
    }
    if !recent_says.is_empty() {
        let keep = recent_says.len().saturating_sub(2);
        decision_items.push(format!(
            "latest_conclusions: {}",
            recent_says[keep..].join(" | ")
        ));
    }
    if !focus_candidates.is_empty() {
        // Prioriza mayor coincidencia de palabras clave y luego orden cronológico reciente.
        focus_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        let mut chosen: Vec<(usize, String)> = Vec::new();
        let mut seen_snippets = BTreeSet::new();
        for (_, idx, snippet) in focus_candidates {
            if seen_snippets.insert(snippet.clone()) {
                chosen.push((idx, snippet));
                if chosen.len() >= 4 {
                    break;
                }
            }
        }
        chosen.sort_by_key(|(idx, _)| *idx);
        let bullets: Vec<String> = chosen.into_iter().map(|(_, s)| format!("- {s}")).collect();
        decision_items.push(format!("focus_matches:\n{}", bullets.join("\n")));
    }

    let mut done_items = Vec::new();
    if !tools_used.is_empty() {
        done_items.push(format!(
            "tools_used: {}",
            tools_used.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    let mut pending_items = Vec::new();
    if let Some(plan) = active_plan.map(str::trim).filter(|p| !p.is_empty()) {
        pending_items.push(format!("active_plan:\n{plan}"));
    }
    if !recent_errors.is_empty() {
        let keep = recent_errors.len().saturating_sub(3);
        pending_items.push(format!(
            "pending_errors: {}",
            recent_errors[keep..].join(" | ")
        ));
    }
    if !user_prompts.is_empty() {
        let keep = user_prompts.len().saturating_sub(3);
        pending_items.push(format!(
            "recent_user_turns: {}",
            user_prompts[keep..].join(" | ")
        ));
    }

    let mut file_items = Vec::new();
    if !files_modified.is_empty() {
        file_items.push(format!(
            "files_modified: {}",
            files_modified.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if !files_read.is_empty() {
        file_items.push(format!(
            "files_read: {}",
            files_read.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if !files_found.is_empty() {
        let top_found: Vec<String> = files_found.into_iter().take(12).collect();
        file_items.push(format!("files_found: {}", top_found.join(", ")));
    }

    [
        ("goal", goal_items),
        ("decisions", decision_items),
        ("done", done_items),
        ("pending", pending_items),
        ("files", file_items),
    ]
    .into_iter()
    .map(|(name, items)| {
        if items.is_empty() {
            format!("{name}: (none)")
        } else {
            // Un ítem multilínea (p. ej. `active_plan:\n...`) conserva su bloque:
            // las líneas de continuación se indentan y los ítems se separan con
            // salto de línea en vez de `" | "` para no pegarlos a la última línea.
            let rendered: Vec<String> = items
                .iter()
                .map(|item| {
                    let mut lines = item.lines();
                    let mut out = lines.next().unwrap_or_default().to_string();
                    for line in lines {
                        out.push_str("\n  ");
                        out.push_str(line);
                    }
                    out
                })
                .collect();
            let separator = if rendered.iter().any(|s| s.contains('\n')) {
                "\n  "
            } else {
                " | "
            };
            format!("{name}: {}", rendered.join(separator))
        }
    })
    .collect::<Vec<_>>()
    .join("\n")
}

fn extract_focus_keywords(focus: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "para",
        "como",
        "sobre",
        "conservar",
        "guardar",
        "mantener",
        "resumen",
        "ubicacion",
        "ubicación",
        "archivo",
        "archivos",
        "donde",
        "dónde",
        "esta",
        "está",
        "keep",
        "with",
        "from",
        "that",
        "this",
        "about",
        "focus",
        "summary",
        "details",
        "preserve",
        "file",
        "files",
    ];
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for raw in focus.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.')) {
        let lower = raw.trim_matches('.').to_ascii_lowercase();
        if lower.chars().count() < 4 || STOPWORDS.contains(&lower.as_str()) {
            continue;
        }
        if seen.insert(lower.clone()) {
            out.push(lower);
        }
    }
    out
}

fn extract_focus_snippet(
    text: &str,
    keywords: &[String],
    max_chars: usize,
) -> Option<(usize, String)> {
    let lower_full = text.to_ascii_lowercase();
    let total_score = keywords
        .iter()
        .filter(|kw| lower_full.contains(kw.as_str()))
        .count();
    if total_score == 0 {
        return None;
    }

    // Extrae las líneas que realmente coinciden con el foco (más denso que truncar desde el inicio).
    let mut matched_lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "--" {
            continue;
        }
        let lower_line = trimmed.to_ascii_lowercase();
        if keywords.iter().any(|kw| lower_line.contains(kw.as_str())) {
            matched_lines.push(trimmed);
            if matched_lines.len() >= 3 {
                break;
            }
        }
    }
    let body = if matched_lines.is_empty() {
        text.trim().to_string()
    } else {
        matched_lines.join(" | ")
    };
    Some((total_score, truncate_chars(&body, max_chars)))
}

/// Proyecta `(goal, memory)` aplicando:
/// 1. Frontera Tier 2 (`/compact`) si existe un marcador `[/compact] ` en `memory`.
/// 2. Invalidación `superseded` de `fs_read` tras `fs_edit`/`fs_write`.
/// 3. Retención Tier 0 en las últimas `keep_recent_tool_outputs` observaciones y degradación
///    determinista Tier 1 en las anteriores (preservando estabilidad del prefijo para Prompt Cache).
/// 4. Auto-compactación Tier 2 si se supera `auto_compact_ratio` de la ventana del modelo.
pub fn project_memory(
    goal: &str,
    memory: &[(String, String)],
    cfg: &TieredContextConfig,
) -> ProjectedMemory {
    project_memory_with_offset(goal, memory, cfg, 0, true, None, None)
}

/// Proyecta la memoria de un `AgentView` usando los tokens reportados por el
/// proveedor en el último turno para decidir la auto-compactación (proposal2 D-2).
#[allow(dead_code)]
pub fn project_memory_for_view(req: &AgentView, cfg: &TieredContextConfig) -> ProjectedMemory {
    let harness = view_harness(req, crate::llm_profile::LlmHarness::Classic);
    project_memory_for_view_with_harness(req, cfg, harness)
}

/// Proyecta la memoria para la variante de harness efectiva: en `free` solo se
/// ofrece `shell_exec`; en `classic`/`guided`, las herramientas declaradas por el
/// agente. Las llamadas antiguas a herramientas no ofrecidas se renderizan como
/// texto plano sin tocar la memoria del grafo (proposal2 D-7).
pub fn project_memory_for_view_with_harness(
    req: &AgentView,
    cfg: &TieredContextConfig,
    harness: crate::llm_profile::LlmHarness,
) -> ProjectedMemory {
    let offered: Option<Vec<String>> = if harness == crate::llm_profile::LlmHarness::Free {
        Some(vec!["shell_exec".to_string()])
    } else if req.tools.is_empty() {
        // Legacy/synthetic views without an explicit tool list keep their
        // historical projection (no filtering).
        None
    } else {
        Some(req.tools.clone())
    };
    project_memory_with_offset(
        &req.goal,
        &req.memory,
        cfg,
        0,
        true,
        view_reported_context_tokens(req),
        offered.as_deref(),
    )
}

fn project_memory_with_offset(
    goal: &str,
    memory: &[(String, String)],
    cfg: &TieredContextConfig,
    base_call_offset: usize,
    include_goal: bool,
    reported_tokens: Option<u64>,
    offered_tools: Option<&[String]>,
) -> ProjectedMemory {
    let compact_pos = memory
        .iter()
        .rposition(|(k, t)| k == "system" && t.starts_with(COMPACT_MARKER));

    let (active_slice, mut turns, mut compacted, mut call_index) = match compact_pos {
        Some(idx) => {
            let summary_body = memory[idx]
                .1
                .strip_prefix(COMPACT_MARKER)
                .unwrap_or(&memory[idx].1)
                .trim();
            let initial = vec![ProjectedTurn::User(format!(
                "[session_summary]\n{summary_body}"
            ))];
            let prior_calls =
                base_call_offset + memory[..=idx].iter().filter(|(k, _)| k == "call").count();
            (&memory[idx + 1..], initial, true, prior_calls)
        }
        None => {
            let initial = if include_goal {
                vec![ProjectedTurn::User(format!("Goal: {goal}"))]
            } else {
                Vec::new()
            };
            (memory, initial, false, base_call_offset)
        }
    };

    let superseded = find_superseded_reads(active_slice);
    let mut observe_meta: Vec<(usize, String, String, String)> = Vec::new();
    let mut last_tool: Option<(String, String, String)> = None;
    let mut unoffered_tool: Option<String> = None;

    for (mem_idx, (kind, text)) in active_slice.iter().enumerate() {
        match kind.as_str() {
            "user" => turns.push(ProjectedTurn::User(text.clone())),
            "system" => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let prefix = match turns.last() {
                        Some(ProjectedTurn::User(prev)) if !prev.ends_with('\n') => "\n\n",
                        _ => "",
                    };
                    turns.push(ProjectedTurn::User(format!(
                        "{prefix}[system-event]\n{trimmed}\n[/system-event]\n\n"
                    )));
                }
            }
            "say" => turns.push(ProjectedTurn::AssistantText(text.clone())),
            "call" => {
                let (tool, args) = match text.split_once(' ') {
                    Some((t, a)) => (t, a),
                    None => (text.as_str(), "{}"),
                };
                let args_norm = if args.trim().is_empty() { "{}" } else { args };
                let is_offered = offered_tools
                    .map(|tools| tools.iter().any(|t| t == tool))
                    .unwrap_or(true);
                if !is_offered {
                    last_tool = None;
                    unoffered_tool = Some(tool.to_string());
                    let line = if args_norm == "{}" {
                        tool.to_string()
                    } else {
                        format!("{tool} {args_norm}")
                    };
                    turns.push(ProjectedTurn::AssistantText(format!(
                        "[past tool call] {line}"
                    )));
                    call_index += 1;
                    continue;
                }
                let call_id = format!("call_{call_index}");
                last_tool = Some((tool.to_string(), call_id.clone(), args_norm.to_string()));
                turns.push(ProjectedTurn::ToolCall {
                    call_index,
                    call_id,
                    name: tool.to_string(),
                    args_json: args_norm.to_string(),
                });
                call_index += 1;
            }
            "observe" => {
                if let Some(tool) = unoffered_tool.take() {
                    turns.push(ProjectedTurn::User(format!(
                        "[past tool result: {tool}]\n{text}"
                    )));
                } else if let Some((name, call_id, call_args)) = last_tool.take() {
                    if let Some(sup_path) = superseded.get(&mem_idx) {
                        let marker = format!(
                            "[superseded: prior fs_read of `{sup_path}` was invalidated by a subsequent edit]"
                        );
                        turns.push(ProjectedTurn::ToolObserve {
                            call_id: Some(call_id),
                            name,
                            content: marker,
                            tier: ToolOutputTier::Tier1Summary,
                            is_toon: false,
                            is_superseded: true,
                        });
                    } else {
                        let is_toon = text.trim_start().starts_with("@TOON v1");
                        let turn_idx = turns.len();
                        observe_meta.push((turn_idx, name.clone(), call_args, text.clone()));
                        turns.push(ProjectedTurn::ToolObserve {
                            call_id: Some(call_id),
                            name,
                            content: text.clone(),
                            tier: ToolOutputTier::Tier0Full,
                            is_toon,
                            is_superseded: false,
                        });
                    }
                } else {
                    turns.push(ProjectedTurn::User(text.clone()));
                }
            }
            "tool_error" => {
                if let Some(tool) = unoffered_tool.take() {
                    turns.push(ProjectedTurn::User(format!(
                        "[past tool error: {tool}]\n{text}"
                    )));
                } else if let Some((name, call_id, _)) = last_tool.take() {
                    turns.push(ProjectedTurn::ToolError {
                        call_id: Some(call_id),
                        name,
                        error: text.clone(),
                    });
                } else {
                    turns.push(ProjectedTurn::ToolError {
                        call_id: None,
                        name: "tool".to_string(),
                        error: text.clone(),
                    });
                }
            }
            "denied" => {
                if let Some(tool) = unoffered_tool.take() {
                    turns.push(ProjectedTurn::User(format!(
                        "[past tool denied: {tool}]\n{text}"
                    )));
                } else if let Some((name, call_id, _)) = last_tool.take() {
                    turns.push(ProjectedTurn::ToolDenied {
                        call_id: Some(call_id),
                        name,
                        reason: text.clone(),
                    });
                } else {
                    turns.push(ProjectedTurn::ToolDenied {
                        call_id: None,
                        name: "tool".to_string(),
                        reason: text.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    // 1. Degradar a Tier 1 las observaciones grandes (>= min_summary_bytes) fuera de las
    //    últimas `keep_recent_tool_outputs`. Las observaciones pequeñas acotadas se preservan
    //    íntegras en Tier 0 salvo que se supere `soft_char_budget` en la pasada 2.
    let keep_recent = cfg.keep_recent_tool_outputs;
    let tier1_cutoff = observe_meta.len().saturating_sub(keep_recent);
    for (turn_idx, tool_name, call_args, raw_text) in observe_meta.iter().take(tier1_cutoff) {
        if raw_text.len() < cfg.min_summary_bytes {
            continue;
        }
        let summary = summarize_tool_output_tier1(tool_name, call_args, raw_text);
        if summary.len() < raw_text.len() {
            if let Some(ProjectedTurn::ToolObserve { content, tier, .. }) = turns.get_mut(*turn_idx)
            {
                *content = summary;
                *tier = ToolOutputTier::Tier1Summary;
            }
        }
    }

    // 2. Si aún se supera `soft_char_budget`, resumir observaciones Tier 0 más antiguas
    //    (primero no-TOON y después TOON) protegiendo errores y el tail inmediato.
    let mut total_bytes: usize = turns.iter().map(ProjectedTurn::byte_len).sum();
    if total_bytes > cfg.soft_char_budget {
        let protected_tail_turn = turns.len().saturating_sub(2);
        for pass_toon in [false, true] {
            for (turn_idx, tool_name, call_args, raw_text) in &observe_meta {
                if total_bytes <= cfg.soft_char_budget {
                    break;
                }
                if *turn_idx >= protected_tail_turn {
                    continue;
                }
                if let Some(ProjectedTurn::ToolObserve {
                    content,
                    tier,
                    is_toon,
                    is_superseded,
                    ..
                }) = turns.get_mut(*turn_idx)
                {
                    if *tier != ToolOutputTier::Tier0Full || *is_superseded || *is_toon != pass_toon
                    {
                        continue;
                    }
                    let summary = summarize_tool_output_tier1(tool_name, call_args, raw_text);
                    if summary.len() < content.len() {
                        total_bytes = total_bytes - content.len() + summary.len();
                        *content = summary;
                        *tier = ToolOutputTier::Tier1Summary;
                    }
                }
            }
        }
    }

    // 3. Auto-compactación Tier 2: con uso reportado por el proveedor se compara
    //    `input_tokens + output_tokens` del último turno contra `ratio × ventana`
    //    (proposal2 D-2); antes del primer reporte se usa la estimación por caracteres.
    let auto_limit_tokens =
        (cfg.model_context_tokens as f64) * (cfg.auto_compact_ratio.clamp(0.1, 1.0) as f64);
    let auto_char_limit = (auto_limit_tokens * 4.0) as usize;
    let should_compact = match reported_tokens {
        Some(tokens) => auto_limit_tokens > 0.0 && (tokens as f64) >= auto_limit_tokens,
        None => auto_char_limit > 0 && total_bytes > auto_char_limit,
    };
    if should_compact && active_slice.len() > 6 {
        let keep_slice = active_slice.len().saturating_sub(4);
        let prefix_summary =
            build_compaction_summary(goal, &active_slice[..keep_slice], None, None);
        let mut compacted_turns = vec![ProjectedTurn::User(format!(
            "[session_summary]\n{prefix_summary}"
        ))];
        let tail_slice = &active_slice[keep_slice..];
        let tail_calls = tail_slice.iter().filter(|(k, _)| k == "call").count();
        let tail_call_offset = call_index.saturating_sub(tail_calls);
        let tail_turns = project_memory_with_offset(
            goal,
            tail_slice,
            &TieredContextConfig {
                auto_compact_ratio: 1.0,
                ..*cfg
            },
            tail_call_offset,
            false,
            None,
            None,
        )
        .turns;
        compacted_turns.extend(tail_turns);
        turns = compacted_turns;
        total_bytes = turns.iter().map(ProjectedTurn::byte_len).sum();
        compacted = true;
    }

    let highest_tier = if compacted {
        ToolOutputTier::Tier2Compacted
    } else if turns.iter().any(|t| {
        matches!(
            t,
            ProjectedTurn::ToolObserve {
                tier: ToolOutputTier::Tier1Summary,
                ..
            }
        )
    }) {
        ToolOutputTier::Tier1Summary
    } else {
        ToolOutputTier::Tier0Full
    };

    ProjectedMemory {
        turns,
        total_bytes,
        highest_tier,
    }
}

/// Uso de tokens normalizado por turno (`REQ-01.4`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
}

impl TokenUsage {
    pub fn add_assign(&mut self, other: TokenUsage) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.cached_input_tokens = self
            .cached_input_tokens
            .saturating_add(other.cached_input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(other.reasoning_tokens);
    }
}

/// Telemetría acumulada de la sesión para renderizado en la TUI.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionTelemetry {
    pub last_turn: TokenUsage,
    pub cumulative: TokenUsage,
    /// Cumulative cost in USD; `None` when any part is unknown (proposal2 D-3).
    pub estimated_cost_usd: Option<f64>,
    pub context_fill_pct: u8,
    pub model_context_tokens: usize,
    pub model: String,
    pub is_local_endpoint: bool,
    /// `true` when the model window was assumed (unknown model and no profile `context_tokens`).
    pub window_assumed: bool,
    pub pricing: Option<ModelPricing>,
}

impl SessionTelemetry {
    #[allow(dead_code)]
    pub fn new(model: impl Into<String>, is_local_endpoint: bool) -> Self {
        Self::new_with_limits(model, is_local_endpoint, None, None)
    }

    pub fn new_with_limits(
        model: impl Into<String>,
        is_local_endpoint: bool,
        context_tokens: Option<usize>,
        pricing: Option<ModelPricing>,
    ) -> Self {
        let model = model.into();
        let model_context_tokens = context_tokens.unwrap_or_else(|| model_context_window(&model));
        let window_assumed = context_tokens.is_none() && !model_context_window_is_known(&model);
        Self {
            last_turn: TokenUsage::default(),
            cumulative: TokenUsage::default(),
            estimated_cost_usd: Some(0.0),
            context_fill_pct: 0,
            model_context_tokens,
            model,
            is_local_endpoint,
            window_assumed,
            pricing,
        }
    }

    /// `SDD-03` Fase 2: conmuta el modelo activo en caliente (cambio de perfil entre
    /// fronteras de tick). Rederiva la ventana de contexto y recalcula
    /// `context_fill_pct` desde el último turno registrado.
    #[allow(dead_code)]
    pub fn set_active_model(&mut self, model: &str, is_local_endpoint: bool) {
        self.set_active_model_with_limits(model, is_local_endpoint, None, None);
    }

    /// Como [`Self::set_active_model`], aplicando límites/precios del perfil (proposal2 D-1).
    pub fn set_active_model_with_limits(
        &mut self,
        model: &str,
        is_local_endpoint: bool,
        context_tokens: Option<usize>,
        pricing: Option<ModelPricing>,
    ) {
        let window = context_tokens.unwrap_or_else(|| model_context_window(model));
        let window_assumed = context_tokens.is_none() && !model_context_window_is_known(model);
        if self.model == model
            && self.is_local_endpoint == is_local_endpoint
            && self.model_context_tokens == window
            && self.pricing == pricing
        {
            return;
        }
        self.model = model.to_string();
        self.is_local_endpoint = is_local_endpoint;
        self.model_context_tokens = window;
        self.window_assumed = window_assumed;
        self.pricing = pricing;
        if self.model_context_tokens == 0 || self.last_turn.input_tokens == 0 {
            self.context_fill_pct = 0;
        } else {
            let pct = ((self.last_turn.input_tokens as f64) / (self.model_context_tokens as f64)
                * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            self.context_fill_pct = pct;
        }
    }

    /// `SDD-03` Fase 2 (corregido Fase 3): registra un turno usando el
    /// modelo/endpoint **de esa llamada** solo para imputar el coste estimado —
    /// la llamada en vuelo puede ser de otro modelo si hubo hot-swap antes de que
    /// llegara la respuesta. El modelo **activo** (`model`/`is_local_endpoint`/
    /// `model_context_tokens`) lo gestiona únicamente [`Self::set_active_model`]:
    /// una respuesta tardía de una llamada vieja nunca lo revierte (la barra de
    /// estado refleja el modelo al que se enviará la próxima llamada).
    #[allow(dead_code)]
    pub fn record_turn_for(&mut self, model: &str, is_local_endpoint: bool, usage: TokenUsage) {
        let pricing = if model == self.model {
            self.pricing
        } else {
            None
        };
        self.record_turn_for_with_pricing(model, is_local_endpoint, usage, pricing);
    }

    pub fn record_turn_for_with_pricing(
        &mut self,
        model: &str,
        _is_local_endpoint: bool,
        usage: TokenUsage,
        pricing: Option<ModelPricing>,
    ) {
        self.last_turn = usage;
        self.cumulative.add_assign(usage);
        let turn_cost = estimate_usage_cost_usd_with_pricing(model, usage, pricing);
        self.estimated_cost_usd = match (self.estimated_cost_usd, turn_cost) {
            (Some(acc), Some(cost)) => Some(acc + cost),
            _ => None,
        };
        if self.model_context_tokens > 0 && usage.input_tokens > 0 {
            let pct = ((usage.input_tokens as f64) / (self.model_context_tokens as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            self.context_fill_pct = pct;
        }
    }

    /// Atajo legacy (tests): registra con el modelo de arranque del handle.
    #[cfg(test)]
    pub fn record_turn(&mut self, usage: TokenUsage) {
        let model = self.model.clone();
        let is_local = self.is_local_endpoint;
        self.record_turn_for(&model, is_local, usage);
    }

    pub fn update_estimated_context_bytes(&mut self, projected_bytes: usize) {
        if self.model_context_tokens == 0 {
            self.context_fill_pct = 0;
            return;
        }
        let est_tokens = projected_bytes.div_ceil(4) as f64;
        let pct = ((est_tokens / (self.model_context_tokens as f64)) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;
        self.context_fill_pct = pct;
    }

    /// Indicador compacto para la barra de estado de la TUI (SDD-01 §3.2):
    /// `ctx: 34% · in: 18.4k (cache 12.1k) · out: 1.9k · ~$0.024`
    pub fn format_status_bar(&self) -> String {
        let mut out = if self.context_fill_pct == 0
            && (self.last_turn.input_tokens > 0 || self.cumulative.input_tokens > 0)
        {
            "ctx: <1%".to_string()
        } else {
            format!("ctx: {}%", self.context_fill_pct)
        };
        if self.cumulative.input_tokens > 0 || self.cumulative.output_tokens > 0 {
            let in_s = format_token_count(self.cumulative.input_tokens);
            if self.cumulative.cached_input_tokens > 0 {
                let cache_s = format_token_count(self.cumulative.cached_input_tokens);
                out.push_str(&format!(" · in: {in_s} (cache {cache_s})"));
            } else {
                out.push_str(&format!(" · in: {in_s}"));
            }
            out.push_str(&format!(
                " · out: {}",
                format_token_count(self.cumulative.output_tokens)
            ));
            if self.cumulative.reasoning_tokens > 0 {
                out.push_str(&format!(
                    " · think: {}",
                    format_token_count(self.cumulative.reasoning_tokens)
                ));
            }
            match self.estimated_cost_usd {
                Some(cost) => out.push_str(&format!(" · ~${cost:.3}")),
                None => out.push_str(" · cost unknown"),
            }
        }
        if self.window_assumed {
            out.push_str(" · window assumed");
        }
        out
    }
}

/// Handle thread-safe de telemetría efímera (fuera del grafo determinista).
#[derive(Clone, Default)]
pub struct SessionTelemetryHandle {
    inner: Arc<Mutex<SessionTelemetry>>,
    dirty: Arc<AtomicBool>,
}

impl SessionTelemetryHandle {
    #[allow(dead_code)]
    pub fn new(model: impl Into<String>, is_local_endpoint: bool) -> Self {
        Self::new_with_limits(model, is_local_endpoint, None, None)
    }

    pub fn new_with_limits(
        model: impl Into<String>,
        is_local_endpoint: bool,
        context_tokens: Option<usize>,
        pricing: Option<ModelPricing>,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SessionTelemetry::new_with_limits(
                model,
                is_local_endpoint,
                context_tokens,
                pricing,
            ))),
            dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    /// `SDD-03` Fase 2: conmuta el modelo activo en caliente (hot-swap LLM). Marca
    /// `dirty` solo si realmente cambió (refresco de cabecera TUI/Web sin polling).
    #[allow(dead_code)]
    pub fn set_active_model(&self, model: &str, is_local_endpoint: bool) {
        self.set_active_model_with_limits(model, is_local_endpoint, None, None);
    }

    pub fn set_active_model_with_limits(
        &self,
        model: &str,
        is_local_endpoint: bool,
        context_tokens: Option<usize>,
        pricing: Option<ModelPricing>,
    ) {
        if let Ok(mut guard) = self.inner.lock() {
            let changed = guard.model != model
                || guard.is_local_endpoint != is_local_endpoint
                || guard.model_context_tokens
                    != context_tokens.unwrap_or_else(|| model_context_window(model))
                || guard.pricing != pricing;
            guard.set_active_model_with_limits(model, is_local_endpoint, context_tokens, pricing);
            if changed {
                self.dirty.store(true, Ordering::Release);
            }
        }
    }

    /// `SDD-03` Fase 2: registra un turno con el modelo/endpoint de esa llamada.
    #[allow(dead_code)]
    pub fn record_turn_for(&self, model: &str, is_local_endpoint: bool, usage: TokenUsage) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.record_turn_for(model, is_local_endpoint, usage);
            self.dirty.store(true, Ordering::Release);
        }
    }

    pub fn record_turn_for_with_pricing(
        &self,
        model: &str,
        is_local_endpoint: bool,
        usage: TokenUsage,
        pricing: Option<ModelPricing>,
    ) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.record_turn_for_with_pricing(model, is_local_endpoint, usage, pricing);
            self.dirty.store(true, Ordering::Release);
        }
    }

    /// Atajo legacy (tests): registra con el modelo de arranque del handle.
    #[cfg(test)]
    pub fn record_turn(&self, usage: TokenUsage) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.record_turn(usage);
            self.dirty.store(true, Ordering::Release);
        }
    }

    pub fn sync_estimated_context_bytes(&self, projected_bytes: usize) {
        if let Ok(mut guard) = self.inner.lock() {
            let prev = guard.context_fill_pct;
            guard.update_estimated_context_bytes(projected_bytes);
            if guard.context_fill_pct != prev {
                self.dirty.store(true, Ordering::Release);
            }
        }
    }

    pub fn snapshot(&self) -> SessionTelemetry {
        self.inner.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
}

pub fn format_token_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", (n as f64) / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", (n as f64) / 1_000.0)
    } else {
        n.to_string()
    }
}

/// `true` cuando el nombre del modelo está en la tabla built-in de ventanas.
pub fn model_context_window_is_known(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    lower.starts_with("gemini-")
        || lower.starts_with("gpt-4.1")
        || lower.starts_with("gpt-4o")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("claude-")
}

pub fn model_context_window(model: &str) -> usize {
    let lower = model.to_ascii_lowercase();
    if lower.starts_with("gemini-") || lower.starts_with("gpt-4.1") {
        1_000_000
    } else if lower.starts_with("gpt-4o") || lower.starts_with("o1") || lower.starts_with("o3") {
        128_000
    } else if lower.starts_with("claude-") {
        200_000
    } else {
        DEFAULT_MODEL_CONTEXT_TOKENS
    }
}

/// Tarifas built-in por familia de modelo conocida: `(input $/1M,
/// cached_input $/1M, output $/1M)`. `flash` solo aplica a Gemini: un modelo
/// de otro proveedor con "flash" en el nombre (p. ej. `deepseek-v4.1-flash`)
/// debe quedar como coste desconocido, nunca con la tarifa de Gemini Flash.
fn builtin_model_cost_rates(model: &str) -> Option<(f64, f64, f64)> {
    let lower = model.to_ascii_lowercase();
    if lower.starts_with("gemini-") {
        if lower.contains("flash-lite") {
            Some((0.075, 0.01875, 0.30))
        } else if lower.contains("flash") {
            Some((0.15, 0.0375, 0.60))
        } else {
            Some((1.25, 0.3125, 5.00))
        }
    } else if lower.contains("gpt-4o-mini") {
        Some((0.15, 0.075, 0.60))
    } else if lower.starts_with("gpt-4o") || lower.starts_with("gpt-4.1") {
        Some((2.50, 1.25, 10.00))
    } else if lower.starts_with("o1") || lower.starts_with("o3") {
        Some((3.00, 1.50, 12.00))
    } else if lower.starts_with("claude-opus") {
        Some((15.00, 1.50, 75.00))
    } else if lower.starts_with("claude-haiku") {
        Some((1.00, 0.10, 5.00))
    } else if lower.starts_with("claude-") {
        Some((3.00, 0.30, 15.00))
    } else {
        None
    }
}

/// Estima el coste en USD de un turno a partir de tarifas aproximadas por millón de tokens.
/// Devuelve `None` cuando no hay precio conocido (proposal2 D-3: `unknown`, nunca `0`).
pub fn estimate_usage_cost_usd(model: &str, usage: TokenUsage) -> Option<f64> {
    let (in_rate, cache_rate, out_rate) = builtin_model_cost_rates(model)?;
    let uncached_in = usage.input_tokens.saturating_sub(usage.cached_input_tokens);
    let billed_out = usage.output_tokens.saturating_add(usage.reasoning_tokens);
    Some(
        (uncached_in as f64 / 1_000_000.0) * in_rate
            + (usage.cached_input_tokens as f64 / 1_000_000.0) * cache_rate
            + (billed_out as f64 / 1_000_000.0) * out_rate,
    )
}

/// Resuelve el coste usando primero los precios del perfil (proposal2 D-1) y si no
/// la tabla built-in; `None` = desconocido.
pub fn estimate_usage_cost_usd_with_pricing(
    model: &str,
    usage: TokenUsage,
    pricing: Option<ModelPricing>,
) -> Option<f64> {
    pricing
        .map(|p| p.cost_usd(usage))
        .or_else(|| estimate_usage_cost_usd(model, usage))
}

/// Sink installed by adapters to emit a deterministic per-turn meter report.
pub(crate) type MeterSink = Arc<dyn Fn(MeterReport) + Send + Sync>;

/// `true` when the model matches a known price family in [`estimate_usage_cost_usd`].
pub fn model_price_known(model: &str) -> bool {
    builtin_model_cost_rates(model).is_some()
}

/// Builds the deterministic meter report for one completed provider turn.
pub(crate) fn build_meter_report(
    agent: ConceptId,
    request: u64,
    model: &str,
    _is_local_endpoint: bool,
    usage: TokenUsage,
    elapsed_ms: u64,
    pricing: Option<ModelPricing>,
) -> MeterReport {
    let cost_usd = estimate_usage_cost_usd_with_pricing(model, usage, pricing);
    MeterReport {
        agent,
        request,
        elapsed_ms,
        input_tokens: usage.input_tokens,
        cached_input_tokens: usage.cached_input_tokens,
        output_tokens: usage.output_tokens,
        cost_micros: cost_usd
            .map(|c| (c * 1_000_000.0).round().max(0.0) as u64)
            .unwrap_or(0),
        cost_known: cost_usd.is_some(),
    }
}

fn prop_i64(req: &AgentView, suffix: &str) -> Option<i64> {
    req.props
        .iter()
        .find(|(name, _)| name.ends_with(suffix))
        .and_then(|(_, val)| match val {
            onyx_soul_agents::Value::Int(n) => Some(*n),
            _ => None,
        })
}

fn prop_text<'a>(req: &'a AgentView, suffix: &str) -> Option<&'a str> {
    req.props
        .iter()
        .find(|(name, _)| name.ends_with(suffix))
        .and_then(|(_, val)| match val {
            onyx_soul_agents::Value::Text(s) => Some(s.as_str()),
            _ => None,
        })
}

/// Effective harness for a request: the agent's graph attribute wins over the
/// profile fallback passed by the adapter (proposal2 D-7).
pub(crate) fn view_harness(
    req: &AgentView,
    fallback: crate::llm_profile::LlmHarness,
) -> crate::llm_profile::LlmHarness {
    prop_text(req, ".harness")
        .and_then(crate::llm_profile::LlmHarness::parse)
        .unwrap_or(fallback)
}

/// Guided phase exposed as an agent graph attribute (`localise`/`repair`/`validate`).
pub(crate) fn view_phase(req: &AgentView) -> Option<String> {
    prop_text(req, ".phase").map(str::to_string)
}

fn prop_bool(req: &AgentView, suffix: &str) -> Option<bool> {
    req.props
        .iter()
        .find(|(name, _)| name.ends_with(suffix))
        .and_then(|(_, val)| match val {
            onyx_soul_agents::Value::Bool(b) => Some(*b),
            _ => None,
        })
}

/// Per-agent memory revision exposed to adapters (proposal1 D-3).
pub(crate) fn view_memory_rev(req: &AgentView) -> i64 {
    prop_i64(req, ".mem.rev").unwrap_or(0)
}

/// Tokens reported by the provider for the last turn (`input + output`),
/// used by the compaction trigger (proposal2 D-2).
pub(crate) fn view_reported_context_tokens(req: &AgentView) -> Option<u64> {
    if !prop_bool(req, ".meter.reported").unwrap_or(false) {
        return None;
    }
    if let Some(total) = prop_i64(req, ".meter.ctx_total").filter(|n| *n >= 0) {
        return Some(total as u64);
    }
    prop_i64(req, ".meter.ctx")
        .filter(|n| *n >= 0)
        .map(|n| n as u64)
}

fn meter_pct(tokens: u64, window: usize) -> u64 {
    if window == 0 {
        return 0;
    }
    ((tokens as f64 / window as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u64
}

fn format_meter_cost(micros: u64, known: bool) -> String {
    if !known {
        return "unknown".to_string();
    }
    if micros == 0 {
        return "0".to_string();
    }
    let usd = micros as f64 / 1_000_000.0;
    let text = format!("{usd:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Builds the single meter line for a projected request (proposal1 D-4).
pub(crate) fn meter_line_for(
    req: &AgentView,
    projected: &ProjectedMemory,
    model: &str,
    cfg: &TieredContextConfig,
) -> String {
    let window = cfg.model_context_tokens;
    let reported = prop_bool(req, ".meter.reported").unwrap_or(false);
    let (ctx_text, pct) = if reported {
        let ctx_tokens = prop_i64(req, ".meter.ctx").unwrap_or(0).max(0) as u64;
        (ctx_tokens.to_string(), meter_pct(ctx_tokens, window))
    } else {
        let estimate = projected.total_bytes.div_ceil(4) as u64;
        (format!("~{estimate}"), meter_pct(estimate, window))
    };
    let input = prop_i64(req, ".meter.input").unwrap_or(0).max(0);
    let cached = prop_i64(req, ".meter.cached").unwrap_or(0).max(0);
    let output = prop_i64(req, ".meter.output").unwrap_or(0).max(0);
    let cost = if reported {
        let known = prop_bool(req, ".meter.cost_known").unwrap_or(true);
        format_meter_cost(
            prop_i64(req, ".meter.cost_micros").unwrap_or(0).max(0) as u64,
            known,
        )
    } else {
        let known = cfg.pricing.is_some()
            || (model_price_known(model)
                && estimate_usage_cost_usd(model, TokenUsage::default()).is_some());
        format_meter_cost(0, known)
    };
    let elapsed_ms = prop_i64(req, ".meter.elapsed_ms").unwrap_or(0).max(0) as u64;
    let elapsed = format!("{:.2}s", elapsed_ms as f64 / 1000.0);
    let turn = req.request.max(1);
    format!(
        "[meter] turn {turn} \u{00b7} ctx {ctx_text} ({pct}%) \u{00b7} in {input} (cache {cached}) \u{00b7} out {output} \u{00b7} cost {cost} \u{00b7} {elapsed}"
    )
}

/// Appends `line` at the end of the last user or tool-result turn only.
pub(crate) fn append_meter_line(turns: &mut [ProjectedTurn], line: &str) {
    let Some(idx) = turns.iter().rposition(|turn| {
        matches!(
            turn,
            ProjectedTurn::User(_)
                | ProjectedTurn::ToolObserve { .. }
                | ProjectedTurn::ToolError { .. }
                | ProjectedTurn::ToolDenied { .. }
        )
    }) else {
        return;
    };
    match &mut turns[idx] {
        ProjectedTurn::User(text) => {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(line);
        }
        ProjectedTurn::ToolObserve { content, .. } => {
            if !content.is_empty() {
                content.push_str("\n\n");
            }
            content.push_str(line);
        }
        ProjectedTurn::ToolError { error, .. } => {
            if !error.is_empty() {
                error.push_str("\n\n");
            }
            error.push_str(line);
        }
        ProjectedTurn::ToolDenied { reason, .. } => {
            if !reason.is_empty() {
                reason.push_str("\n\n");
            }
            reason.push_str(line);
        }
        _ => {}
    }
}

/// Formats a denied tool-result message keeping any meter line at the very end.
pub(crate) fn format_tool_denied(reason: &str) -> String {
    if let Some((base, meter)) = reason.split_once("\n\n[meter] ") {
        format!("Tool call denied: {base}. Adjust your plan.\n\n[meter] {meter}")
    } else {
        format!("Tool call denied: {reason}. Adjust your plan.")
    }
}

/// Extrae `TokenUsage` desde el objeto `usageMetadata` de Gemini (REST o SSE).
pub fn extract_gemini_usage(json: &JsonValue) -> Option<TokenUsage> {
    let meta = json.get("usageMetadata")?;
    let input_tokens = meta.get("promptTokenCount").and_then(|v| v.as_u64())?;
    let cached_input_tokens = meta
        .get("cachedContentTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let output_tokens = meta
        .get("candidatesTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let reasoning_tokens = meta
        .get("thoughtsTokenCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some(TokenUsage {
        input_tokens,
        cached_input_tokens,
        output_tokens,
        reasoning_tokens,
    })
}

/// Extrae `TokenUsage` desde el objeto `usage` de OpenAI (`/v1/chat/completions` o SSE).
pub fn extract_openai_usage(json: &JsonValue) -> Option<TokenUsage> {
    let usage = json.get("usage")?;
    if usage.is_null() {
        return None;
    }
    let input_tokens = usage.get("prompt_tokens").and_then(|v| v.as_u64())?;
    let cached_input_tokens = usage
        .get("prompt_tokens_details")
        .and_then(|d| d.get("cached_tokens"))
        .and_then(|v| v.as_u64())
        .or_else(|| usage.get("cached_tokens").and_then(|v| v.as_u64()))
        .unwrap_or(0);
    let output_tokens = usage
        .get("completion_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let reasoning_tokens = usage
        .get("completion_tokens_details")
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some(TokenUsage {
        input_tokens,
        cached_input_tokens,
        output_tokens,
        reasoning_tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiered_context_preserves_last_10_and_summarizes_older_tool_outputs() {
        // TEST-01.1: 12 consecutive tool calls -> last 10 remain intact (Tier 0),
        // oldest 2 become deterministic Tier 1 summaries retaining path/lines/symbols/hits/exit code.
        let mut memory: Vec<(String, String)> = Vec::new();
        // Call 1 (oldest, >4 KiB -> Tier 1): fs_read
        memory.push((
            "call".to_string(),
            r#"fs_read {"path":"src/auth.rs","start_line":10,"end_line":40}"#.to_string(),
        ));
        memory.push((
            "observe".to_string(),
            format!(
                "10: fn authenticate() {{}}\n{}",
                "11: // padding line for large file output\n".repeat(120)
            ),
        ));
        // Call 2 (2nd oldest, >4 KiB -> Tier 1): code_search
        memory.push((
            "call".to_string(),
            r#"code_search {"pattern":"TokenUsage"}"#.to_string(),
        ));
        memory.push((
            "observe".to_string(),
            format!(
                "src/context.rs:10: pub struct TokenUsage\nsrc/tui.rs:42: telemetry: TokenUsage\n{}",
                "src/other.rs:99: TokenUsage reference line\n".repeat(120)
            ),
        ));
        // Calls 3..=12 (10 recent -> Tier 0 intact)
        for i in 3..=12 {
            if i == 3 {
                memory.push((
                    "call".to_string(),
                    r#"scent_outline {"path":"src/lib.rs"}"#.to_string(),
                ));
                memory.push((
                    "observe".to_string(),
                    "@TOON v1\n# cols: sym | kind | range\nalpha | fn | 1..10\n# total: 1\n"
                        .to_string(),
                ));
            } else {
                memory.push((
                    "call".to_string(),
                    format!(r#"fs_read {{"path":"src/mod_{i}.rs"}}"#),
                ));
                memory.push((
                    "observe".to_string(),
                    format!("1: pub fn recent_{i}() {{}} // RECENT_BODY_{i}"),
                ));
            }
        }

        let cfg = TieredContextConfig::default();
        let projected = project_memory("audit auth", &memory, &cfg);
        let observes: Vec<(&String, &String, ToolOutputTier)> = projected
            .turns
            .iter()
            .filter_map(|t| match t {
                ProjectedTurn::ToolObserve {
                    name,
                    content,
                    tier,
                    ..
                } => Some((name, content, *tier)),
                _ => None,
            })
            .collect();

        assert_eq!(observes.len(), 12);
        // Oldest 2 downgraded to Tier 1 with preserved coordinates
        assert_eq!(observes[0].2, ToolOutputTier::Tier1Summary);
        assert!(
            observes[0]
                .1
                .contains("[summary fs_read src/auth.rs lines 10..40")
                && observes[0].1.contains("sha:"),
            "{}",
            observes[0].1
        );
        assert_eq!(observes[1].2, ToolOutputTier::Tier1Summary);
        assert!(
            observes[1]
                .1
                .contains("[summary code_search 'TokenUsage': 122 hits in 3 files]"),
            "{}",
            observes[1].1
        );
        // Last 10 preserved intact at Tier 0
        for (idx, (_, content, tier)) in observes.iter().enumerate().skip(2) {
            assert_eq!(
                *tier,
                ToolOutputTier::Tier0Full,
                "index {idx} must be Tier0"
            );
            if idx == 2 {
                assert!(content.contains("@TOON v1"));
            } else {
                assert!(content.contains(&format!("RECENT_BODY_{}", idx + 1)));
            }
        }

        // Prefix stability: adding a 13th call leaves summaries of #1 and #2 byte-identical.
        let mut memory_next = memory.clone();
        memory_next.push((
            "call".to_string(),
            r#"shell_exec {"command":"cargo test"}"#.to_string(),
        ));
        memory_next.push((
            "observe".to_string(),
            "exit_code: 0\ntest result: ok. 10 passed".to_string(),
        ));
        let projected_next = project_memory("audit auth", &memory_next, &cfg);
        let next_observes: Vec<&String> = projected_next
            .turns
            .iter()
            .filter_map(|t| match t {
                ProjectedTurn::ToolObserve { content, .. } => Some(content),
                _ => None,
            })
            .collect();
        assert_eq!(next_observes[0], observes[0].1);
        assert_eq!(next_observes[1], observes[1].1);

        // Verify Tier 1 formatting for scent_outline and shell_exec directly.
        let scent_sum = summarize_tool_output_tier1(
            "scent_outline",
            r#"{"path":"onyx-core"}"#,
            "@TOON v1\n# cols: sym | kind\nGraph | trait\nEventBus | trait\n# total: 2\n",
        );
        assert_eq!(
            scent_sum,
            "[summary scent_outline onyx-core: 2 symbols, top: Graph, EventBus]"
        );
        let shell_sum = summarize_tool_output_tier1(
            "shell_exec",
            r#"{"command":"cargo test"}"#,
            "exit_code: 101\nrunning 2 tests\ntest a ... ok\ntest b ... FAILED\n",
        );
        assert!(
            shell_sum.contains("[summary shell_exec 'cargo test' exit=101")
                && shell_sum.contains("test b ... FAILED"),
            "{shell_sum}"
        );
    }

    #[test]
    fn telemetry_tracks_usage_cost_and_formats_status_bar() {
        let handle = SessionTelemetryHandle::new("gemini-4-hydrogen", false);
        handle.record_turn(TokenUsage {
            input_tokens: 18_400,
            cached_input_tokens: 12_100,
            output_tokens: 1_900,
            reasoning_tokens: 0,
        });
        assert!(handle.take_dirty());
        assert!(!handle.take_dirty());
        let snap = handle.snapshot();
        assert_eq!(snap.cumulative.input_tokens, 18_400);
        assert_eq!(snap.cumulative.cached_input_tokens, 12_100);
        assert_eq!(snap.cumulative.output_tokens, 1_900);
        assert!(snap.estimated_cost_usd.unwrap() > 0.0);
        let bar = snap.format_status_bar();
        assert!(
            bar.contains("in: 18.4k (cache 12.1k)")
                && bar.contains("out: 1.9k")
                && bar.contains("~$"),
            "{bar}"
        );

        // Small input on a 1M context window formats as `ctx: <1%` instead of `ctx: 0%`.
        let small = SessionTelemetryHandle::new("gemini-4-hydrogen", false);
        small.record_turn(TokenUsage {
            input_tokens: 4_000,
            cached_input_tokens: 0,
            output_tokens: 100,
            reasoning_tokens: 0,
        });
        assert!(
            small.snapshot().format_status_bar().starts_with("ctx: <1%"),
            "{}",
            small.snapshot().format_status_bar()
        );
    }

    /// `SDD-03` Fase 2: `record_turn_for` imputa el coste al modelo **de la llamada**
    /// (el objetivo en vuelo), aunque el modelo activo haya cambiado por hot-swap
    /// antes de que llegara la respuesta. Un endpoint local (Ollama/vLLM) no
    /// acumula coste estimado.
    #[test]
    fn telemetry_record_turn_for_charges_the_call_model_after_hot_swap() {
        // `gpt-4o`: input $2.50/1M, output $10.00/1M, ventana 128k.
        let handle = SessionTelemetryHandle::new("gpt-4o", false);
        handle.record_turn_for(
            "gpt-4o",
            false,
            TokenUsage {
                input_tokens: 128_000,
                cached_input_tokens: 0,
                output_tokens: 100_000,
                reasoning_tokens: 0,
            },
        );
        let snap = handle.snapshot();
        assert_eq!(snap.model, "gpt-4o");
        // 128k in → $0.32; 100k out → $1.00.
        let cost = snap.estimated_cost_usd.expect("known price");
        assert!((cost - 1.32).abs() < 1e-9, "{cost}");

        // Hot-swap entre frontera de tick: el activo pasa a Gemini (ventana 1M).
        handle.set_active_model("gemini-2.5-pro", false);
        let swapped = handle.snapshot();
        assert_eq!(swapped.model, "gemini-2.5-pro");
        assert_eq!(swapped.model_context_tokens, 1_000_000);

        // Llega la respuesta de la llamada gpt-4o en vuelo: el coste se imputa a
        // `gpt-4o` (tarifa $1.32), no al modelo activo Gemini ($0.16 + $0.50 = $0.66).
        handle.record_turn_for(
            "gpt-4o",
            false,
            TokenUsage {
                input_tokens: 128_000,
                cached_input_tokens: 0,
                output_tokens: 100_000,
                reasoning_tokens: 0,
            },
        );
        let snap = handle.snapshot();
        // El coste se imputó a `gpt-4o`, pero el modelo **activo** sigue siendo el
        // del hot-swap: una respuesta tardía nunca revierte `set_active_model`.
        assert_eq!(snap.model, "gemini-2.5-pro");
        assert_eq!(snap.model_context_tokens, 1_000_000);
        assert_eq!(snap.cumulative.input_tokens, 256_000);
        let cost = snap.estimated_cost_usd.expect("known price");
        assert!((cost - 2.64).abs() < 1e-9, "{cost}");

        // Una llamada de un endpoint local sin precio declarado deja el coste
        // acumulado como desconocido (proposal2 D-3: `unknown`, nunca `0`) y no
        // toca el modelo activo (no es un hot-swap).
        handle.record_turn_for(
            "qwen3-local",
            true,
            TokenUsage {
                input_tokens: 5_000,
                cached_input_tokens: 0,
                output_tokens: 100,
                reasoning_tokens: 0,
            },
        );
        let snap = handle.snapshot();
        assert_eq!(snap.model, "gemini-2.5-pro");
        assert!(!snap.is_local_endpoint);
        assert!(snap.estimated_cost_usd.is_none());
        assert_eq!(snap.cumulative.input_tokens, 261_000);
        assert!(
            snap.format_status_bar().contains("cost unknown"),
            "{}",
            snap.format_status_bar()
        );
    }

    #[test]
    fn compaction_summary_rescues_focus_matches_and_search_files_from_older_turns() {
        let memory = vec![
            (
                "call".to_string(),
                r#"code_search {"pattern":"evaluate_permission","regex":true}"#.to_string(),
            ),
            (
                "observe".to_string(),
                "onyx-workspace/src/policy.rs-485- /// Evalúa reglas\nonyx-workspace/src/policy.rs:487: pub fn evaluate_permission(&self, tool: &str) -> PermissionDecision {\n".to_string(),
            ),
            (
                "say".to_string(),
                "evaluate_permission está definida en onyx-workspace/src/policy.rs:487.".to_string(),
            ),
            ("user".to_string(), "turn 3".to_string()),
            ("say".to_string(), "unrelated answer 3".to_string()),
            ("user".to_string(), "turn 4".to_string()),
            ("say".to_string(), "unrelated answer 4".to_string()),
            ("user".to_string(), "turn 5".to_string()),
            ("say".to_string(), "unrelated answer 5".to_string()),
        ];

        let summary = build_compaction_summary(
            "audit SDD-02",
            &memory,
            None,
            Some("conservar la ubicacion de evaluate_permission"),
        );
        assert!(
            summary.contains("files_found: onyx-workspace/src/policy.rs"),
            "{summary}"
        );
        assert!(
            summary.contains("focus_matches:")
                && summary.contains("onyx-workspace/src/policy.rs:487")
                && summary.contains("evaluate_permission"),
            "{summary}"
        );
    }

    #[test]
    fn compaction_summary_uses_fixed_checkpoint_sections_in_order() {
        // `proposal1` task 4.3: goal, decisions, done, pending, files, siempre en ese orden.
        let memory = vec![
            ("user".to_string(), "fix the bug".to_string()),
            ("call".to_string(), r#"fs_read {"path":"a.rs"}"#.to_string()),
            ("observe".to_string(), "fn a() {}".to_string()),
            ("say".to_string(), "found it".to_string()),
        ];
        let summary = build_compaction_summary("goal text", &memory, Some("plan"), None);
        let lines: Vec<&str> = summary.lines().collect();
        let mut last: Option<usize> = None;
        for name in ["goal:", "decisions:", "done:", "pending:", "files:"] {
            let pos = lines
                .iter()
                .position(|line| line.starts_with(name))
                .unwrap_or_else(|| panic!("missing section {name}: {summary}"));
            if let Some(prev) = last {
                assert!(pos > prev, "section {name} out of order: {summary}");
            }
            last = Some(pos);
        }

        // Las secciones vacías se renderizan como `(none)` y un goal vacío no queda en blanco.
        let empty = build_compaction_summary("", &[], None, None);
        assert_eq!(
            empty,
            "goal: (none)\ndecisions: (none)\ndone: (none)\npending: (none)\nfiles: (none)"
        );

        // Un ítem multilínea no se concatena con `" | "` a la última línea del bloque.
        let multi = build_compaction_summary("g", &[], Some("step1\nstep2"), None);
        assert!(
            multi.contains("pending: active_plan:\n  step1\n  step2"),
            "multiline item must stay a block: {multi}"
        );
        assert!(
            !multi.contains("step2 |"),
            "no ` | ` gluing after multiline block: {multi}"
        );
    }

    #[test]
    fn claude_models_get_native_window_and_cost_rates() {
        // `REQ-04.1`: ventana de 200k y tarifas aprox. $/1M para `claude-*`.
        assert_eq!(model_context_window("claude-sonnet-4-5"), 200_000);
        assert_eq!(model_context_window("claude-opus-4"), 200_000);

        let usage = TokenUsage {
            input_tokens: 2_000_000,
            cached_input_tokens: 500_000,
            output_tokens: 1_000_000,
            reasoning_tokens: 0,
        };
        // sonnet: (1.5M uncached * 3.00) + (0.5M cached * 0.30) + (1M * 15.00) = 19.65
        let sonnet = estimate_usage_cost_usd("claude-sonnet-4-5", usage).expect("known price");
        assert!((sonnet - 19.65).abs() < 1e-9, "{sonnet}");

        // haiku: (1.5M uncached * 1.00) + (0.5M cached * 0.10) + (1M * 5.00) = 6.55
        let haiku = estimate_usage_cost_usd("claude-haiku-4-5", usage).expect("known price");
        assert!((haiku - 6.55).abs() < 1e-9, "{haiku}");

        let opus_usage = TokenUsage {
            input_tokens: 1_000_000,
            cached_input_tokens: 0,
            output_tokens: 1_000_000,
            reasoning_tokens: 0,
        };
        // opus: (1M * 15.00) + (1M * 75.00) = 90.0
        let opus = estimate_usage_cost_usd("claude-opus-4", opus_usage).expect("known price");
        assert!((opus - 90.0).abs() < 1e-9, "{opus}");
    }

    #[test]
    fn tier2_auto_compaction_preserves_real_call_index_offset() {
        let mut memory = Vec::new();
        for i in 0..5 {
            memory.push((
                "call".to_string(),
                format!("fs_read {{\"path\":\"f{i}.rs\"}}"),
            ));
            memory.push((
                "observe".to_string(),
                format!("content-{}", "x".repeat(400)),
            ));
        }
        let cfg = TieredContextConfig {
            model_context_tokens: 256,
            auto_compact_ratio: 0.25,
            ..TieredContextConfig::default()
        };
        let projected = project_memory("check files", &memory, &cfg);
        assert_eq!(projected.highest_tier, ToolOutputTier::Tier2Compacted);
        let retained_indices: Vec<usize> = projected
            .turns
            .iter()
            .filter_map(|t| match t {
                ProjectedTurn::ToolCall { call_index, .. } => Some(*call_index),
                _ => None,
            })
            .collect();
        assert_eq!(retained_indices, vec![3, 4]);
    }

    #[test]
    fn tiered_context_keeps_small_observations_full_under_threshold() {
        let mut memory: Vec<(String, String)> = Vec::new();
        // Small bounded fs_read (~1.7 KB, like Cargo.toml 1..150)
        let small_cargo = format!(
            "[workspace]\nmembers = [\"onyx-core\", \"open-onyx\"]\n{}",
            "# metadata line\n".repeat(100)
        );
        assert!(small_cargo.len() < DEFAULT_MIN_TIER1_SUMMARY_BYTES);
        memory.push((
            "call".to_string(),
            r#"fs_read {"path":"Cargo.toml","start_line":1,"end_line":150}"#.to_string(),
        ));
        memory.push(("observe".to_string(), small_cargo.clone()));

        // Small glob_files (9 files)
        let small_glob = (0..9)
            .map(|i| format!("crate_{i}/Cargo.toml"))
            .collect::<Vec<_>>()
            .join("\n");
        memory.push((
            "call".to_string(),
            r#"glob_files {"pattern":"**/Cargo.toml"}"#.to_string(),
        ));
        memory.push(("observe".to_string(), small_glob.clone()));

        // 12 newer calls push the first two past `keep_recent_tool_outputs = 10`
        for i in 0..12 {
            memory.push((
                "call".to_string(),
                format!(r#"fs_read {{"path":"src/m{i}.rs"}}"#),
            ));
            memory.push(("observe".to_string(), format!("1: pub fn m{i}() {{}}")));
        }

        let projected = project_memory(
            "inspect workspace",
            &memory,
            &TieredContextConfig::default(),
        );
        let observes: Vec<(&String, ToolOutputTier)> = projected
            .turns
            .iter()
            .filter_map(|t| match t {
                ProjectedTurn::ToolObserve { content, tier, .. } => Some((content, *tier)),
                _ => None,
            })
            .collect();

        assert_eq!(observes[0].1, ToolOutputTier::Tier0Full);
        assert_eq!(observes[0].0, &small_cargo);
        assert_eq!(observes[1].1, ToolOutputTier::Tier0Full);
        assert_eq!(observes[1].0, &small_glob);
    }

    #[test]
    fn tiered_context_summarizes_small_observations_under_budget_pressure() {
        let mut memory: Vec<(String, String)> = Vec::new();
        for i in 0..6 {
            memory.push((
                "call".to_string(),
                format!(r#"fs_read {{"path":"src/small_{i}.rs","start_line":1,"end_line":30}}"#),
            ));
            memory.push((
                "observe".to_string(),
                format!("1: fn small_{i}() {{}}\n{}", "// pad line\n".repeat(40)),
            ));
        }
        let cfg = TieredContextConfig {
            soft_char_budget: 1_200,
            ..TieredContextConfig::default()
        };
        let projected = project_memory("tight budget", &memory, &cfg);
        let summarized_count = projected
            .turns
            .iter()
            .filter(|t| {
                matches!(
                    t,
                    ProjectedTurn::ToolObserve {
                        tier: ToolOutputTier::Tier1Summary,
                        ..
                    }
                )
            })
            .count();
        assert!(
            summarized_count >= 1,
            "budget pressure must still degrade small observations to Tier 1"
        );
    }

    #[test]
    fn system_events_are_framed_and_separated_from_user_messages() {
        let memory = vec![
            ("say".to_string(), "initial reply".to_string()),
            (
                "system".to_string(),
                "[/fork] Branched snapshots into `.onyx/vault/s.fork-t5` (preserved).".to_string(),
            ),
            ("user".to_string(), "how many crates have?".to_string()),
        ];
        let projected = project_memory("test fork", &memory, &TieredContextConfig::default());
        let user_texts: Vec<&str> = projected
            .turns
            .iter()
            .skip(2) // skip Goal and AssistantText
            .filter_map(|t| match t {
                ProjectedTurn::User(s) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(user_texts.len(), 2, "expected system-event + user turns");
        // Even when a provider concatenates adjacent text parts directly (Gemini),
        // the double-newline boundary prevents fusing onto the user prompt.
        let concatenated = user_texts.concat();
        assert_eq!(
            concatenated,
            "[system-event]\n[/fork] Branched snapshots into `.onyx/vault/s.fork-t5` (preserved).\n[/system-event]\n\nhow many crates have?"
        );
        assert!(
            !concatenated.contains("preserved).how many"),
            "system notice must never fuse onto user text: {concatenated:?}"
        );
    }

    fn meter_agent_view(request: u64, props: Vec<(String, onyx_soul_agents::Value)>) -> AgentView {
        AgentView {
            agent: ConceptId(1),
            request,
            name: "test".to_string(),
            goal: "goal".to_string(),
            tools: vec!["shell_exec".to_string(), "fs_read".to_string()],
            memory: vec![
                ("user".to_string(), "hello".to_string()),
                ("say".to_string(), "answer".to_string()),
            ],
            pending_approval: None,
            props,
        }
    }

    #[test]
    fn meter_line_first_turn_uses_estimate_and_second_turn_reported_usage() {
        let req1 = meter_agent_view(1, Vec::new());
        let cfg = TieredContextConfig::for_model("gpt-4o");
        let proj1 = project_memory(&req1.goal, &req1.memory, &cfg);
        let line1 = meter_line_for(&req1, &proj1, "gpt-4o", &cfg);
        assert!(line1.starts_with("[meter] turn 1 "), "{line1}");
        assert!(line1.contains("ctx ~"), "{line1}");
        assert!(line1.contains("in 0 (cache 0)"), "{line1}");
        assert!(line1.contains("out 0"), "{line1}");
        assert!(line1.contains("cost 0"), "{line1}");

        let props = vec![
            (
                "agent.meter.reported".to_string(),
                onyx_soul_agents::Value::Bool(true),
            ),
            (
                "agent.meter.ctx".to_string(),
                onyx_soul_agents::Value::Int(12_000),
            ),
            (
                "agent.meter.input".to_string(),
                onyx_soul_agents::Value::Int(30_000),
            ),
            (
                "agent.meter.cached".to_string(),
                onyx_soul_agents::Value::Int(5_000),
            ),
            (
                "agent.meter.output".to_string(),
                onyx_soul_agents::Value::Int(2_000),
            ),
            (
                "agent.meter.cost_micros".to_string(),
                onyx_soul_agents::Value::Int(12_345),
            ),
            (
                "agent.meter.cost_known".to_string(),
                onyx_soul_agents::Value::Bool(true),
            ),
            (
                "agent.meter.elapsed_ms".to_string(),
                onyx_soul_agents::Value::Int(1_500),
            ),
        ];
        let req2 = meter_agent_view(2, props);
        let proj2 = project_memory(&req2.goal, &req2.memory, &cfg);
        let line2 = meter_line_for(&req2, &proj2, "gpt-4o", &cfg);
        assert!(line2.starts_with("[meter] turn 2 "), "{line2}");
        assert!(line2.contains("ctx 12000 ("), "{line2}");
        assert!(line2.contains("in 30000 (cache 5000)"), "{line2}");
        assert!(line2.contains("out 2000"), "{line2}");
        assert!(line2.contains("cost 0.012345"), "{line2}");
        assert!(line2.contains("1.50s"), "{line2}");
    }

    #[test]
    fn meter_is_appended_once_to_last_user_or_tool_message_and_not_to_system_or_tools() {
        use crate::anthropic::build_anthropic_request_body;
        use crate::gemini::build_request_body_with_context;
        use crate::openai::build_openai_request_body;
        use std::collections::HashMap;

        let req1 = meter_agent_view(1, Vec::new());
        let mut req2 = meter_agent_view(
            2,
            vec![
                (
                    "agent.meter.reported".to_string(),
                    onyx_soul_agents::Value::Bool(true),
                ),
                (
                    "agent.meter.ctx".to_string(),
                    onyx_soul_agents::Value::Int(1000),
                ),
                (
                    "agent.meter.input".to_string(),
                    onyx_soul_agents::Value::Int(1000),
                ),
                (
                    "agent.meter.cached".to_string(),
                    onyx_soul_agents::Value::Int(100),
                ),
                (
                    "agent.meter.output".to_string(),
                    onyx_soul_agents::Value::Int(50),
                ),
                (
                    "agent.meter.cost_micros".to_string(),
                    onyx_soul_agents::Value::Int(1000),
                ),
                (
                    "agent.meter.cost_known".to_string(),
                    onyx_soul_agents::Value::Bool(true),
                ),
                (
                    "agent.meter.elapsed_ms".to_string(),
                    onyx_soul_agents::Value::Int(1000),
                ),
            ],
        );
        req2.memory.push(("say".to_string(), "next".to_string()));
        let cfg = TieredContextConfig::default();
        let openai1 = build_openai_request_body(&req1, "gpt-4o", cfg, "", None, false, &[], &[]);
        let openai2 = build_openai_request_body(&req2, "gpt-4o", cfg, "", None, false, &[], &[]);
        let anth1 = build_anthropic_request_body(
            &req1,
            "claude-sonnet-4-5",
            cfg,
            "",
            true,
            &[],
            &HashMap::new(),
            None,
            &[],
        );
        let anth2 = build_anthropic_request_body(
            &req2,
            "claude-sonnet-4-5",
            cfg,
            "",
            true,
            &[],
            &HashMap::new(),
            None,
            &[],
        );
        let gem1 = build_request_body_with_context(
            &req1,
            &HashMap::new(),
            cfg,
            "",
            None,
            &[],
            &[],
            "gemini-2.5-flash",
        );
        let gem2 = build_request_body_with_context(
            &req2,
            &HashMap::new(),
            cfg,
            "",
            None,
            &[],
            &[],
            "gemini-2.5-flash",
        );

        for body in [&openai1, &anth1, &gem1] {
            let text = body.to_string();
            assert_eq!(text.matches("[meter]").count(), 1, "{text}");
            assert!(text.contains("[meter] turn 1 "), "{text}");
        }
        for body in [&openai2, &anth2, &gem2] {
            let text = body.to_string();
            assert_eq!(text.matches("[meter]").count(), 1, "{text}");
            assert!(text.contains("[meter] turn 2 "), "{text}");
        }
        // Anthropic cacheable blocks (system + tools) are byte-identical across turns.
        assert_eq!(
            serde_json::to_string(&anth1["system"]).unwrap(),
            serde_json::to_string(&anth2["system"]).unwrap()
        );
        assert_eq!(
            serde_json::to_string(&anth1["tools"]).unwrap(),
            serde_json::to_string(&anth2["tools"]).unwrap()
        );
        assert!(!anth1["system"].to_string().contains("[meter]"));
        assert!(!anth1["tools"].to_string().contains("[meter]"));
        assert!(
            !openai1["messages"][0]["content"]
                .to_string()
                .contains("[meter]")
        );
        assert!(!gem1["systemInstruction"].to_string().contains("[meter]"));
        assert!(!gem1["tools"].to_string().contains("[meter]"));
    }

    #[test]
    fn meter_ingress_is_recorded_and_replays_identical_graph_and_lines() {
        use onyx_soul_agents::{
            AgentHost, AgentSpec, METER_SOURCE, MeterReport, RecordingBridge, ReplayBridge, Reply,
            Responder, Transcript,
        };
        use std::sync::{Arc, Mutex};

        struct MeterResponder {
            pending: Vec<MeterReport>,
            lines: Arc<Mutex<Vec<String>>>,
        }
        impl Responder for MeterResponder {
            fn respond(&mut self, req: &AgentView) -> Option<Reply> {
                let cfg = TieredContextConfig::for_model("gpt-4o");
                let projected = project_memory_for_view(req, &cfg);
                self.lines
                    .lock()
                    .unwrap()
                    .push(meter_line_for(req, &projected, "gpt-4o", &cfg));
                let turn = req.request;
                self.pending.push(MeterReport {
                    agent: req.agent,
                    request: turn,
                    elapsed_ms: 1000 + turn * 100,
                    input_tokens: 1000 * turn,
                    cached_input_tokens: 100 * turn,
                    output_tokens: 50 * turn,
                    cost_micros: 1234 * turn,
                    cost_known: true,
                });
                match turn {
                    1 | 2 => Some(Reply::say(req.agent, turn, format!("say {turn}"))),
                    _ => Some(Reply::done(req.agent, turn, "done")),
                }
            }
            fn take_ingress_events(&mut self) -> Vec<(String, Vec<u8>)> {
                self.pending
                    .drain(..)
                    .map(|r| (METER_SOURCE.to_string(), r.encode()))
                    .collect()
            }
        }

        let lines = Arc::new(Mutex::new(Vec::new()));
        let mut host = AgentHost::builder(7).build().unwrap();
        host.spawn(
            &AgentSpec::new("a", "goal")
                .with_max_steps(10)
                .with_timeout_ticks(20),
        );
        let mut recording = RecordingBridge::new(
            host.vocab(),
            MeterResponder {
                pending: Vec::new(),
                lines: Arc::clone(&lines),
            },
        );
        assert!(host.run_until_settled(&mut recording, 32));
        let recorded_lines = lines.lock().unwrap().clone();
        assert_eq!(recorded_lines.len(), 3, "{recorded_lines:?}");
        assert!(recorded_lines[0].contains("turn 1 "), "{recorded_lines:?}");
        assert!(recorded_lines[1].contains("turn 2 "), "{recorded_lines:?}");
        assert!(
            recorded_lines[1].contains("in 1000 (cache 100)"),
            "{recorded_lines:?}"
        );
        assert!(recorded_lines[2].contains("turn 3 "), "{recorded_lines:?}");
        assert!(
            recorded_lines[2].contains("ctx 2000 ("),
            "{recorded_lines:?}"
        );

        let transcript = recording.transcript().clone();
        assert_eq!(transcript.meters.len(), 3);
        let bytes = transcript.to_bytes();
        assert!(bytes.starts_with(b"ONYXTR2\n"));
        let decoded = Transcript::from_bytes(&bytes).unwrap();
        assert_eq!(decoded, transcript);

        let mut replay_host = AgentHost::builder(7).build().unwrap();
        replay_host.spawn(
            &AgentSpec::new("a", "goal")
                .with_max_steps(10)
                .with_timeout_ticks(20),
        );
        let mut replay = ReplayBridge::new(decoded);
        assert!(replay_host.run_until_settled(&mut replay, 32));
        assert_eq!(replay_host.fingerprint(), host.fingerprint());
    }

    #[test]
    fn free_harness_uses_descriptive_prompt_and_only_shell_tool() {
        use crate::anthropic::build_anthropic_request_body_with_harness;
        use crate::gemini::{FREE_HARNESS_INSTRUCTION, build_request_body_with_harness};
        use crate::llm_profile::LlmHarness;
        use crate::openai::build_openai_request_body_with_harness;
        use std::collections::HashMap;

        let mut req = meter_agent_view(1, Vec::new());
        req.tools.push("context_edit".to_string());
        req.tools.push("fs_read".to_string());
        let cfg = TieredContextConfig::default();

        let free_openai = build_openai_request_body_with_harness(
            &req,
            "gpt-4o",
            cfg,
            "",
            None,
            false,
            &[],
            &[],
            LlmHarness::Free,
        );
        let free_anth = build_anthropic_request_body_with_harness(
            &req,
            "claude-sonnet-4-5",
            cfg,
            "",
            true,
            &[],
            &HashMap::new(),
            None,
            &[],
            LlmHarness::Free,
        );
        let free_gem = build_request_body_with_harness(
            &req,
            &HashMap::new(),
            cfg,
            "",
            None,
            &[],
            &[],
            "gemini-2.5-flash",
            LlmHarness::Free,
        );
        let free_system = free_openai["messages"][0]["content"].as_str().unwrap();
        assert_eq!(free_system, FREE_HARNESS_INSTRUCTION);
        assert!(
            !free_system.contains("Never use `shell_exec`"),
            "{free_system}"
        );
        assert!(
            free_system.contains("shell_exec") && free_system.contains("meter"),
            "{free_system}"
        );
        assert_eq!(
            free_anth["system"][0]["text"].as_str().unwrap(),
            FREE_HARNESS_INSTRUCTION
        );
        assert_eq!(
            free_gem["systemInstruction"]["parts"][0]["text"]
                .as_str()
                .unwrap(),
            FREE_HARNESS_INSTRUCTION
        );
        // Only shell_exec is declared, with the optional timeout_s parameter.
        for tools in [
            free_openai["tools"].as_array().unwrap(),
            free_anth["tools"].as_array().unwrap(),
            free_gem["tools"][0]["functionDeclarations"]
                .as_array()
                .unwrap(),
        ] {
            assert_eq!(tools.len(), 1, "{tools:?}");
            let text = serde_json::to_string(&tools[0]).unwrap();
            assert!(text.contains("\"shell_exec\""), "{text}");
            assert!(text.contains("timeout_s"), "{text}");
            assert!(!text.contains("\"fs_read\""), "{text}");
        }
        // Classic default keeps the current prompt and requested tool set.
        let classic = build_openai_request_body_with_harness(
            &req,
            "gpt-4o",
            cfg,
            "",
            None,
            false,
            &[],
            &[],
            LlmHarness::Classic,
        );
        let classic_system = classic["messages"][0]["content"].as_str().unwrap();
        assert!(classic_system.contains("Never use `shell_exec` to read"));
        let names: Vec<&str> = classic["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect();
        assert!(names.contains(&"shell_exec"), "{names:?}");
        assert!(names.contains(&"fs_read"), "{names:?}");
        assert!(names.contains(&"context_edit"), "{names:?}");
    }

    #[test]
    fn reported_tokens_trigger_compaction_at_ratio_of_profile_window() {
        // proposal2 task 1.1 / D-2: a 32 000-token profile window with ratio 0.8
        // (25 600) compacts when the last turn reported 25 000 input + 1 000 output.
        let mut memory = vec![
            ("user".to_string(), "fix bug".to_string()),
            ("say".to_string(), "locating".to_string()),
        ];
        for i in 0..4 {
            memory.push((
                "call".to_string(),
                format!("fs_read {{\"path\":\"f{i}.rs\"}}"),
            ));
            memory.push((
                "observe".to_string(),
                format!("content-{i} {}", "x".repeat(120)),
            ));
        }
        let cfg = TieredContextConfig::for_model_with_limits("qwen-local", Some(32_000), None);
        assert_eq!(cfg.model_context_tokens, 32_000);
        assert!(
            (cfg.model_context_tokens as f64 * cfg.auto_compact_ratio as f64 - 25_600.0).abs()
                < 1.0
        );

        let mut req = meter_agent_view(2, Vec::new());
        req.memory = memory;
        // Before any reported usage the small char estimate does not compact.
        let before = project_memory_for_view(&req, &cfg);
        assert_ne!(before.highest_tier, ToolOutputTier::Tier2Compacted);

        req.props = vec![
            (
                "agent.meter.reported".to_string(),
                onyx_soul_agents::Value::Bool(true),
            ),
            (
                "agent.meter.ctx_total".to_string(),
                onyx_soul_agents::Value::Int(26_000),
            ),
        ];
        let after = project_memory_for_view(&req, &cfg);
        assert_eq!(after.highest_tier, ToolOutputTier::Tier2Compacted);
        assert!(
            after
                .turns
                .iter()
                .any(|t| matches!(t, ProjectedTurn::User(s) if s.starts_with("[session_summary]"))),
            "{:?}",
            after.turns
        );
    }

    #[test]
    fn provider_specific_flash_models_are_not_priced_as_gemini_flash() {
        let usage = TokenUsage {
            input_tokens: 1_000_000,
            cached_input_tokens: 0,
            output_tokens: 500_000,
            reasoning_tokens: 0,
        };
        // `contains("flash")` used to price DeepSeek's Flash as Gemini Flash.
        assert_eq!(estimate_usage_cost_usd("deepseek-v4.1-flash", usage), None);
        assert!(!model_price_known("deepseek-v4.1-flash"));
        // Gemini Flash families stay known.
        let gemini_flash = estimate_usage_cost_usd("gemini-2.5-flash", usage)
            .expect("gemini flash must remain known");
        assert!(gemini_flash > 0.0);
        assert!(model_price_known("gemini-2.5-flash"));
        let gemini_lite = estimate_usage_cost_usd("gemini-2.5-flash-lite", usage)
            .expect("gemini flash-lite must remain known");
        assert!(gemini_lite < gemini_flash);
        // Telemetry/meter report unknown instead of a fabricated cost.
        let handle =
            SessionTelemetryHandle::new_with_limits("deepseek-v4.1-flash", false, None, None);
        handle.record_turn_for_with_pricing("deepseek-v4.1-flash", false, usage, None);
        assert_eq!(handle.snapshot().estimated_cost_usd, None);
    }

    #[test]
    fn unknown_model_cost_is_unknown_not_zero_and_window_is_flagged_assumed() {
        let handle = SessionTelemetryHandle::new_with_limits("acme-new-model-9", false, None, None);
        let usage = TokenUsage {
            input_tokens: 1_000,
            cached_input_tokens: 0,
            output_tokens: 200,
            reasoning_tokens: 0,
        };
        handle.record_turn_for_with_pricing("acme-new-model-9", false, usage, None);
        let snap = handle.snapshot();
        assert_eq!(snap.estimated_cost_usd, None);
        let bar = snap.format_status_bar();
        assert!(bar.contains("cost unknown"), "{bar}");
        assert!(!bar.contains("$0"), "{bar}");
        assert!(bar.contains("window assumed"), "{bar}");

        let cfg = TieredContextConfig::for_model_with_limits("acme-new-model-9", None, None);
        let req = meter_agent_view(
            2,
            vec![
                (
                    "agent.meter.reported".to_string(),
                    onyx_soul_agents::Value::Bool(true),
                ),
                (
                    "agent.meter.ctx".to_string(),
                    onyx_soul_agents::Value::Int(1_000),
                ),
                (
                    "agent.meter.cost_known".to_string(),
                    onyx_soul_agents::Value::Bool(false),
                ),
            ],
        );
        let projected = project_memory_for_view(&req, &cfg);
        let line = meter_line_for(&req, &projected, "acme-new-model-9", &cfg);
        assert!(line.contains("cost unknown"), "{line}");
    }

    #[test]
    fn profile_prices_override_builtins_and_explicit_zero_is_known() {
        let usage = TokenUsage {
            input_tokens: 1_000_000,
            cached_input_tokens: 500_000,
            output_tokens: 1_000_000,
            reasoning_tokens: 0,
        };
        // Custom prices: 10 in, 2 cached, 30 out → 0.5M*10 + 0.5M*2 + 1M*30 = 36.
        let pricing = ModelPricing::from_profile(Some(10.0), Some(2.0), Some(30.0)).unwrap();
        let custom = estimate_usage_cost_usd_with_pricing("gpt-4o", usage, Some(pricing)).unwrap();
        assert!((custom - 36.0).abs() < 1e-9, "{custom}");
        // price_cached_in defaults to price_in.
        let no_cache = ModelPricing::from_profile(Some(1.0), None, Some(2.0)).unwrap();
        assert_eq!(no_cache.cached_input_per_million, 1.0);

        // Explicit zero prices on a local model: cost is known 0 and no assumed warning.
        let zero = ModelPricing::from_profile(Some(0.0), None, Some(0.0)).unwrap();
        let cfg =
            TieredContextConfig::for_model_with_limits("qwen-local", Some(32_000), Some(zero));
        assert_eq!(cfg.model_context_tokens, 32_000);
        let handle =
            SessionTelemetryHandle::new_with_limits("qwen-local", true, Some(32_000), Some(zero));
        handle.record_turn_for_with_pricing("qwen-local", true, usage, Some(zero));
        let snap = handle.snapshot();
        assert_eq!(snap.estimated_cost_usd, Some(0.0));
        let bar = snap.format_status_bar();
        assert!(bar.contains("~$0.000"), "{bar}");
        assert!(!bar.contains("unknown"), "{bar}");
        assert!(!bar.contains("window assumed"), "{bar}");
    }

    #[test]
    fn first_turn_meter_marks_unknown_model_cost_unknown() {
        let cfg = TieredContextConfig::for_model_with_limits("acme-new-model-9", None, None);
        let req = meter_agent_view(1, Vec::new());
        let projected = project_memory_for_view(&req, &cfg);
        let line = meter_line_for(&req, &projected, "acme-new-model-9", &cfg);
        assert!(line.contains("cost unknown"), "{line}");
    }

    #[test]
    fn guided_prompt_changes_by_phase_with_byte_identical_tools() {
        use crate::gemini::GUIDED_HARNESS_INSTRUCTION;
        use crate::llm_profile::LlmHarness;
        use crate::openai::build_openai_request_body_with_harness;

        let base = meter_agent_view(1, Vec::new());
        let mut localise = base.clone();
        localise.props = vec![
            (
                "agent.harness".to_string(),
                onyx_soul_agents::Value::Text("guided".into()),
            ),
            (
                "agent.phase".to_string(),
                onyx_soul_agents::Value::Text("localise".into()),
            ),
        ];
        let mut repair = localise.clone();
        repair.props = vec![
            (
                "agent.harness".to_string(),
                onyx_soul_agents::Value::Text("guided".into()),
            ),
            (
                "agent.phase".to_string(),
                onyx_soul_agents::Value::Text("repair".into()),
            ),
        ];
        let cfg = TieredContextConfig::for_model("gpt-4o");
        let body_l = build_openai_request_body_with_harness(
            &localise,
            "gpt-4o",
            cfg,
            "",
            None,
            false,
            &[],
            &[],
            LlmHarness::Classic,
        );
        let body_r = build_openai_request_body_with_harness(
            &repair,
            "gpt-4o",
            cfg,
            "",
            None,
            false,
            &[],
            &[],
            LlmHarness::Classic,
        );
        assert_eq!(
            serde_json::to_string(&body_l["tools"]).unwrap(),
            serde_json::to_string(&body_r["tools"]).unwrap(),
            "tool definitions must be byte-identical across guided phases"
        );
        let prompt_l = body_l["messages"][0]["content"].as_str().unwrap();
        let prompt_r = body_r["messages"][0]["content"].as_str().unwrap();
        assert!(prompt_l.contains(GUIDED_HARNESS_INSTRUCTION), "{prompt_l}");
        assert!(prompt_l.contains("Current phase: localise"), "{prompt_l}");
        assert!(prompt_r.contains("Current phase: repair"), "{prompt_r}");
        assert_ne!(prompt_l, prompt_r);
        // Guided keeps the classic tool set (not only shell_exec).
        let names: Vec<&str> = body_l["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect();
        assert!(
            names.contains(&"fs_read") && names.contains(&"shell_exec"),
            "{names:?}"
        );
    }

    #[test]
    fn free_mode_renders_unoffered_tool_calls_as_plain_text_without_mutating_memory() {
        use crate::llm_profile::LlmHarness;
        use crate::openai::build_openai_request_body_with_harness;

        let mut req = meter_agent_view(
            2,
            vec![(
                "agent.harness".to_string(),
                onyx_soul_agents::Value::Text("free".into()),
            )],
        );
        req.memory = vec![
            ("user".to_string(), "fix it".to_string()),
            ("call".to_string(), r#"fs_read {"path":"a.rs"}"#.to_string()),
            ("observe".to_string(), "file contents here".to_string()),
        ];
        let before = req.memory.clone();
        let cfg = TieredContextConfig::for_model("gpt-4o");
        let body = build_openai_request_body_with_harness(
            &req,
            "gpt-4o",
            cfg,
            "",
            None,
            false,
            &[],
            &[],
            LlmHarness::Classic,
        );
        // Only the shell tool is offered in free mode.
        let tools = body["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "{tools:?}");
        let tool_text = serde_json::to_string(tools).unwrap();
        assert!(tool_text.contains("shell_exec"), "{tool_text}");
        assert!(!tool_text.contains("fs_read"), "{tool_text}");
        // Past fs_read call/result appears as plain text, not a structured tool call.
        let messages = serde_json::to_string(&body["messages"]).unwrap();
        assert!(messages.contains("[past tool call] fs_read"), "{messages}");
        assert!(
            messages.contains("[past tool result: fs_read]"),
            "{messages}"
        );
        assert!(messages.contains("file contents here"), "{messages}");
        assert!(!messages.contains("tool_calls"), "{messages}");
        assert!(!messages.contains("{\"role\":\"tool\"}"), "{messages}");
        // Projection never touches graph memory.
        assert_eq!(req.memory, before);
    }
}

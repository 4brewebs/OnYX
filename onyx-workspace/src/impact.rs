//! *Scent-Heated Approval* monótono y extracción de rangos de impacto (`SDD-mix-1` Oleada A).
//!
//! Evalúa en best-effort el radio de impacto AST de mutaciones (`fs_edit`, `fs_write`,
//! `fs_batch_edit`) usando `onyx-scent` cuando la feature `scent` está habilitada, garantizando siempre:
//! - **Monotonía estricta:** `Allow → Ask` cuando supera el umbral; nunca `Deny → Allow`,
//!   nunca `Deny → Ask`, nunca `Ask → Allow`.
//! - **Degradación elegante:** si `[impact].enabled = false`, falta la feature `scent` o el
//!   archivo no está indexado, se conserva la decisión estática intacta sin bloquear nada.

use std::fs;
use std::path::Path;
#[cfg(feature = "scent")]
use std::sync::Mutex;

use serde_json::Value as JsonValue;

use crate::policy::{PermissionDecision, WorkspacePolicy, strip_toml_comment_pub};

/// Configuración declarativa `[impact]` cargada desde `~/.onyx/config.toml` y
/// `<workspace>/.onyx/config.toml` (`REQ-MIX1.2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactConfig {
    /// Activa el análisis de impacto AST en aprobaciones (default: `true`).
    pub enabled: bool,
    /// Radio máximo de saltos en el grafo de llamadas (default: `2`, acotado `1..=4`).
    pub max_hops: usize,
    /// Umbral de calor (basis points `0..=10_000`) para escalar `Allow → Ask` cuando
    /// el diff toca código `scope:src` público (default: `2_500`).
    pub ask_heat_bp: u32,
    /// Umbral duro de calor para escalar `Allow → Ask` siempre, incluso en símbolos privados
    /// (default: `8_000`).
    pub hard_ask_bp: u32,
}

impl Default for ImpactConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_hops: 2,
            ask_heat_bp: 2_500,
            hard_ask_bp: 8_000,
        }
    }
}

/// Parche parcial leído desde `[impact]` en un archivo `.onyx/config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImpactPatch {
    pub enabled: Option<bool>,
    pub max_hops: Option<usize>,
    pub ask_heat_bp: Option<u32>,
    pub hard_ask_bp: Option<u32>,
}

impl ImpactConfig {
    /// Aplica un parche parcial sobre la configuración actual, acotando `max_hops` a `1..=4`.
    pub fn apply_patch(&mut self, patch: ImpactPatch) {
        if let Some(enabled) = patch.enabled {
            self.enabled = enabled;
        }
        if let Some(hops) = patch.max_hops {
            self.max_hops = hops.clamp(1, 4);
        }
        if let Some(ask) = patch.ask_heat_bp {
            self.ask_heat_bp = ask.min(10_000);
        }
        if let Some(hard) = patch.hard_ask_bp {
            self.hard_ask_bp = hard.min(10_000);
        }
    }

    /// Aplica un parche proveniente de un repositorio NO confiado: solo permite endurecer
    /// (`enabled` nunca pasa de `true` a `false`, umbrales solo pueden bajar, `max_hops` solo puede subir).
    pub fn apply_patch_restrictive(&mut self, patch: ImpactPatch) -> Vec<String> {
        let mut warnings = Vec::new();
        if let Some(enabled) = patch.enabled {
            if enabled {
                self.enabled = true;
            } else if self.enabled {
                warnings.push(
                    "untrusted project `.onyx/config.toml` cannot disable `[impact].enabled`"
                        .to_string(),
                );
            }
        }
        if let Some(hops) = patch.max_hops {
            let clamped = hops.clamp(1, 4);
            if clamped > self.max_hops {
                self.max_hops = clamped;
            }
        }
        if let Some(ask) = patch.ask_heat_bp {
            let clamped = ask.min(10_000);
            match clamped.cmp(&self.ask_heat_bp) {
                std::cmp::Ordering::Less => self.ask_heat_bp = clamped,
                std::cmp::Ordering::Greater => warnings.push(
                    "untrusted project `.onyx/config.toml` cannot raise `[impact].ask_heat_bp`"
                        .to_string(),
                ),
                std::cmp::Ordering::Equal => {}
            }
        }
        if let Some(hard) = patch.hard_ask_bp {
            let clamped = hard.min(10_000);
            match clamped.cmp(&self.hard_ask_bp) {
                std::cmp::Ordering::Less => self.hard_ask_bp = clamped,
                std::cmp::Ordering::Greater => warnings.push(
                    "untrusted project `.onyx/config.toml` cannot raise `[impact].hard_ask_bp`"
                        .to_string(),
                ),
                std::cmp::Ordering::Equal => {}
            }
        }
        warnings
    }

    /// Parsea la sección `[impact]` de un texto TOML ignorando el resto de secciones.
    pub fn parse_toml(input: &str) -> Result<ImpactPatch, String> {
        let mut patch = ImpactPatch::default();
        let text = input.strip_prefix('\u{feff}').unwrap_or(input);
        let mut in_impact = false;

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = strip_toml_comment_pub(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }
            if stripped.starts_with('[') && stripped.ends_with(']') {
                let header = stripped[1..stripped.len() - 1].trim();
                in_impact = header == "impact";
                continue;
            }
            if !in_impact {
                continue;
            }
            let Some((raw_key, raw_val)) = stripped.split_once('=') else {
                return Err(format!(
                    "config.toml line {line_no}: expected `key = value` inside [impact]"
                ));
            };
            let key = raw_key.trim();
            let val = raw_val.trim();
            match key {
                "enabled" => {
                    let parsed = val.parse::<bool>().map_err(|_| {
                        format!(
                            "config.toml line {line_no}: `enabled` must be `true` or `false`, got `{val}`"
                        )
                    })?;
                    patch.enabled = Some(parsed);
                }
                "max_hops" => {
                    let parsed = val.parse::<usize>().map_err(|_| {
                        format!(
                            "config.toml line {line_no}: `max_hops` must be a positive integer, got `{val}`"
                        )
                    })?;
                    patch.max_hops = Some(parsed.clamp(1, 4));
                }
                "ask_heat_bp" | "ask_heat" => {
                    let parsed = val.parse::<u32>().map_err(|_| {
                        format!(
                            "config.toml line {line_no}: `{key}` must be a u32 basis-point value, got `{val}`"
                        )
                    })?;
                    patch.ask_heat_bp = Some(parsed.min(10_000));
                }
                "hard_ask_bp" | "hard_ask_heat" => {
                    let parsed = val.parse::<u32>().map_err(|_| {
                        format!(
                            "config.toml line {line_no}: `{key}` must be a u32 basis-point value, got `{val}`"
                        )
                    })?;
                    patch.hard_ask_bp = Some(parsed.min(10_000));
                }
                other => {
                    return Err(format!(
                        "config.toml line {line_no}: unknown key `{other}` in [impact] (expected `enabled`, `max_hops`, `ask_heat_bp`, or `hard_ask_bp`)"
                    ));
                }
            }
        }
        Ok(patch)
    }

    /// Carga y fusiona `[impact]` desde `~/.onyx/config.toml` y `<workspace>/.onyx/config.toml`
    /// (precedencia: workspace > global > default).
    pub fn load_for_workspace(workspace_root: &Path) -> Self {
        let global_path = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| Path::new(&h).join(".onyx").join("config.toml"));
        let project_path = workspace_root.join(".onyx").join("config.toml");
        Self::load_from_paths(global_path.as_deref(), Some(project_path.as_path()))
            .unwrap_or_default()
    }

    pub fn load_from_paths(
        global_path: Option<&Path>,
        project_path: Option<&Path>,
    ) -> Result<Self, String> {
        let (cfg, _) = Self::load_from_paths_with_trust(global_path, project_path, true)?;
        Ok(cfg)
    }

    pub fn load_from_paths_with_trust(
        global_path: Option<&Path>,
        project_path: Option<&Path>,
        trust_project: bool,
    ) -> Result<(Self, Vec<String>), String> {
        let mut cfg = Self::default();
        let mut warnings = Vec::new();
        if let Some(gp) = global_path {
            if gp.is_file() {
                let raw = fs::read_to_string(gp)
                    .map_err(|e| format!("failed to read `{}`: {e}", gp.display()))?;
                cfg.apply_patch(Self::parse_toml(&raw)?);
            }
        }
        if let Some(pp) = project_path {
            if pp.is_file() {
                let raw = fs::read_to_string(pp)
                    .map_err(|e| format!("failed to read `{}`: {e}", pp.display()))?;
                let patch = Self::parse_toml(&raw)?;
                if trust_project {
                    cfg.apply_patch(patch);
                } else {
                    warnings.extend(cfg.apply_patch_restrictive(patch));
                }
            }
        }
        Ok((cfg, warnings))
    }
}

/// Resultado estructurado de la evaluación de impacto sobre una mutación propuesta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactAssessment {
    pub max_heat_bp: u32,
    pub callers: usize,
    pub hops: usize,
    pub touches_public_src: bool,
    pub hard_threshold_hit: bool,
    pub escalates_allow_to_ask: bool,
    pub epicenters: Vec<String>,
    pub summary_line: String,
}

/// Regla de monotonía estricta (`Allow ≤ Ask < Deny`, `REQ-MIX1.2`, `TEST-MIX1.3`):
/// solo puede subir `Allow → Ask`; nunca debilita `Deny` ni `Ask`.
pub fn apply_impact_escalation(
    static_decision: PermissionDecision,
    assessment: Option<&ImpactAssessment>,
) -> PermissionDecision {
    match static_decision {
        PermissionDecision::Deny => PermissionDecision::Deny,
        PermissionDecision::Ask => PermissionDecision::Ask,
        PermissionDecision::Allow => {
            if assessment.is_some_and(|a| a.escalates_allow_to_ask) {
                PermissionDecision::Ask
            } else {
                PermissionDecision::Allow
            }
        }
    }
}

/// Extrae los rangos de líneas 1-based inclusivos `(rel_path, start_line, end_line)`
/// afectados por una llamada `fs_edit`, `fs_write` o `fs_batch_edit` sobre el
/// archivo actual en disco.
pub fn extract_edit_line_ranges(
    policy: &WorkspacePolicy,
    tool: &str,
    args_json: &str,
) -> Vec<(String, usize, usize)> {
    if !matches!(tool, "fs_edit" | "fs_write" | "fs_batch_edit") {
        return Vec::new();
    }
    let Ok(parsed) = serde_json::from_str::<JsonValue>(args_json) else {
        return Vec::new();
    };
    // `atomic-batch-edit` REQ-06: evalúa cada entry del batch en best-effort con
    // las mismas coordenadas que el índice `scent` (archivos en disco pre-edición);
    // un entry ilegible, malformado o con un hunk inválido se omite (nunca deniega
    // ni provoca escalado).
    if tool == "fs_batch_edit" {
        let mut ranges = Vec::new();
        for entry in parsed
            .get("files")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let Some(raw_path) = entry.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let edits = entry.get("edits").and_then(|v| v.as_array());
            let content = entry.get("content").and_then(|v| v.as_str());
            match (edits, content) {
                // Entrada malformada (ambos o ninguno): se ignora.
                (Some(_), Some(_)) | (None, None) => continue,
                // `content` = `fs_write`: rangos del archivo en disco que se reemplaza
                // (no la longitud del texto nuevo). Un archivo nuevo no tiene
                // callers indexados, igual que en `fs_write`.
                (None, Some(_)) => {
                    let Ok(abs_path) = policy.resolve_existing(raw_path) else {
                        continue;
                    };
                    let Ok(original) = fs::read_to_string(&abs_path) else {
                        continue;
                    };
                    let rel = abs_path
                        .strip_prefix(&policy.root)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| impact_rel_path(policy, raw_path));
                    let total_lines = original.lines().count().max(1);
                    ranges.push((rel, 1, total_lines));
                }
                (Some(edits), None) => {
                    let Ok(abs_path) = policy.resolve_existing(raw_path) else {
                        continue;
                    };
                    let Ok(original) = fs::read_to_string(&abs_path) else {
                        continue;
                    };
                    let rel = abs_path
                        .strip_prefix(&policy.root)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| impact_rel_path(policy, raw_path));
                    // Dry-run secuencial (valida todos los hunks); los rangos se buscan
                    // sobre el contenido ORIGINAL, como `fs_edit`, para que las líneas
                    // coincidan con el `scent_index` pre-edición aunque hunks previos
                    // desplacen líneas.
                    let mut post = original.clone();
                    let mut old_snippets: Vec<String> = Vec::new();
                    let mut dry_run_ok = true;
                    for item in edits {
                        let (Some(old_text), Some(new_text)) = (
                            item.get("old_text").and_then(|v| v.as_str()),
                            item.get("new_text").and_then(|v| v.as_str()),
                        ) else {
                            dry_run_ok = false;
                            break;
                        };
                        match crate::tools::apply_single_edit_in_memory(&post, old_text, new_text) {
                            Ok((updated, _)) => {
                                post = updated;
                                old_snippets.push(old_text.to_string());
                            }
                            Err(_) => {
                                dry_run_ok = false;
                                break;
                            }
                        }
                    }
                    if !dry_run_ok {
                        continue;
                    }
                    for snippet in old_snippets {
                        if let Some((start, end)) = locate_snippet_line_range(&original, &snippet) {
                            ranges.push((rel.clone(), start, end));
                        }
                    }
                }
            }
        }
        return ranges;
    }
    let Some(raw_path) = parsed.get("path").and_then(|v| v.as_str()) else {
        return Vec::new();
    };
    let Ok(abs_path) = policy.resolve_existing(raw_path) else {
        // Archivo nuevo que todavía no existe en disco: no tiene callers indexados.
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(&abs_path) else {
        return Vec::new();
    };
    let rel_path = abs_path
        .strip_prefix(&policy.root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| raw_path.trim().replace('\\', "/"));

    let total_lines = content.lines().count().max(1);
    if tool == "fs_write" {
        return vec![(rel_path, 1, total_lines)];
    }

    // `fs_edit`: soporta tanto `old_text` único como `edits: [{ old_text, ... }]`.
    let mut old_snippets: Vec<&str> = Vec::new();
    if let Some(edits) = parsed.get("edits").and_then(|v| v.as_array()) {
        for item in edits {
            if let Some(old) = item.get("old_text").and_then(|v| v.as_str()) {
                if !old.is_empty() {
                    old_snippets.push(old);
                }
            }
        }
    } else if let Some(old) = parsed.get("old_text").and_then(|v| v.as_str()) {
        if !old.is_empty() {
            old_snippets.push(old);
        }
    }

    let mut ranges = Vec::new();
    for snippet in old_snippets {
        if let Some((start, end)) = locate_snippet_line_range(&content, snippet) {
            ranges.push((rel_path.clone(), start, end));
        }
    }
    ranges
}

fn impact_rel_path(policy: &WorkspacePolicy, raw_path: &str) -> String {
    if let Ok(abs) = policy.resolve_for_write(raw_path) {
        if let Ok(rel) = abs.strip_prefix(&policy.root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    raw_path
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/')
        .replace('\\', "/")
}

/// Extrae rangos `(rel_path, start_line, end_line)` 1-based inclusivos a partir de un diff
/// unificado (`git diff --no-color`), listo para alimentar *Scent-Heated Approval* en `subagent_merge`.
pub fn extract_unified_diff_line_ranges(unified_diff: &str) -> Vec<(String, usize, usize)> {
    let mut ranges = Vec::new();
    let mut current_old_path: Option<String> = None;
    let mut current_new_path: Option<String> = None;

    for raw_line in unified_diff.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.starts_with("diff --git ") {
            current_old_path = None;
            current_new_path = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("--- ") {
            let trimmed = rest.trim();
            if trimmed == "/dev/null" {
                current_old_path = None;
            } else {
                let rel = trimmed
                    .strip_prefix("a/")
                    .unwrap_or(trimmed)
                    .replace('\\', "/");
                current_old_path = Some(rel);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            let trimmed = rest.trim();
            if trimmed == "/dev/null" {
                current_new_path = None;
            } else {
                let rel = trimmed
                    .strip_prefix("b/")
                    .unwrap_or(trimmed)
                    .replace('\\', "/");
                current_new_path = Some(rel);
            }
            continue;
        }
        if line.starts_with("@@ ") {
            if let Some((old_start, old_count)) = parse_unified_hunk_old_span(line) {
                if let Some(ref rel) = current_old_path {
                    let start = old_start.max(1);
                    let end = if old_count == 0 {
                        start
                    } else {
                        start.saturating_add(old_count.saturating_sub(1))
                    };
                    ranges.push((rel.clone(), start, end));
                } else if let Some(ref rel) = current_new_path {
                    // Archivo nuevo (`--- /dev/null`): conservamos un rango mínimo `(1, 1)`.
                    ranges.push((rel.clone(), 1, 1));
                }
            }
        }
    }

    ranges
}

fn parse_unified_hunk_old_span(header: &str) -> Option<(usize, usize)> {
    let after = header.strip_prefix("@@ -")?;
    let old_part = after.split_whitespace().next()?;
    if let Some((start_s, count_s)) = old_part.split_once(',') {
        Some((
            start_s.parse::<usize>().ok()?,
            count_s.parse::<usize>().ok()?,
        ))
    } else {
        Some((old_part.parse::<usize>().ok()?, 1))
    }
}

fn locate_snippet_line_range(content: &str, snippet: &str) -> Option<(usize, usize)> {
    // 1. Coincidencia exacta por subcadena.
    if let Some(byte_pos) = content.find(snippet) {
        let start_line = content[..byte_pos].bytes().filter(|&b| b == b'\n').count() + 1;
        let span_newlines = snippet
            .trim_end_matches('\n')
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        return Some((start_line, start_line + span_newlines));
    }

    // 2. Fallback por líneas recortadas (misma filosofía que `fs_edit`).
    let file_lines: Vec<&str> = content.lines().collect();
    let needle_lines: Vec<&str> = snippet.lines().map(str::trim).collect();
    if needle_lines.is_empty() || needle_lines.len() > file_lines.len() {
        return None;
    }
    for i in 0..=(file_lines.len() - needle_lines.len()) {
        let matched = needle_lines
            .iter()
            .enumerate()
            .all(|(off, nl)| file_lines[i + off].trim() == *nl);
        if matched {
            return Some((i + 1, i + needle_lines.len()));
        }
    }
    None
}

/// Evalúa en best-effort el impacto semántico de una mutación `fs_edit`/`fs_write`/
/// `fs_batch_edit` usando el `WorkspaceIndex` compartido.
#[cfg(feature = "scent")]
pub fn evaluate_mutation_impact(
    policy: &WorkspacePolicy,
    tool: &str,
    args_json: &str,
    scent_index: &Mutex<onyx_scent::WorkspaceIndex>,
) -> Option<ImpactAssessment> {
    if !policy.impact.enabled || !matches!(tool, "fs_edit" | "fs_write" | "fs_batch_edit") {
        return None;
    }
    let ranges = extract_edit_line_ranges(policy, tool, args_json);
    if ranges.is_empty() {
        return None;
    }

    let mut guard = scent_index.lock().ok()?;
    // Refresco incremental con caché persistente `.onyx/scent.idx` (solo reparsea archivos
    // modificados; fast-path stat anti-racy < 20 ms en caché caliente).
    let _ = guard.index_workspace_with_cache(&policy.root);

    let cfg = onyx_scent::DistillerConfig {
        iterations: u8::try_from(policy.impact.max_hops.clamp(1, 4)).unwrap_or(2),
        threshold_bp: 1_000,
        ..onyx_scent::DistillerConfig::default()
    };
    let summary = guard.impact_for_line_ranges(&ranges, &cfg)?;

    let hard_threshold_hit = summary.max_heat_bp >= policy.impact.hard_ask_bp;
    let escalates_allow_to_ask = hard_threshold_hit
        || (summary.max_heat_bp >= policy.impact.ask_heat_bp && summary.touches_public_src);

    let summary_line = format_impact_line(
        summary.callers,
        summary.hops,
        summary.touches_public_src,
        summary.max_heat_bp,
        &summary.epicenters,
    );

    Some(ImpactAssessment {
        max_heat_bp: summary.max_heat_bp,
        callers: summary.callers,
        hops: summary.hops,
        touches_public_src: summary.touches_public_src,
        hard_threshold_hit,
        escalates_allow_to_ask,
        epicenters: summary.epicenters,
        summary_line,
    })
}

#[cfg(not(feature = "scent"))]
pub fn evaluate_mutation_impact(
    _policy: &WorkspacePolicy,
    _tool: &str,
    _args_json: &str,
) -> Option<ImpactAssessment> {
    None
}

/// Evalúa en best-effort el calor AST (`onyx-scent`) de un diff unificado completo
/// (por ejemplo el delta `<root_now_commit>..<merged_tree>` antes de aprobar `subagent_merge`).
#[cfg(feature = "scent")]
pub fn evaluate_unified_diff_impact(
    policy: &WorkspacePolicy,
    unified_diff: &str,
    scent_index: &Mutex<onyx_scent::WorkspaceIndex>,
) -> Option<ImpactAssessment> {
    if !policy.impact.enabled {
        return None;
    }
    let ranges = extract_unified_diff_line_ranges(unified_diff);
    if ranges.is_empty() {
        return None;
    }

    let mut guard = scent_index.lock().ok()?;
    let _ = guard.index_workspace_with_cache(&policy.root);

    let cfg = onyx_scent::DistillerConfig {
        iterations: u8::try_from(policy.impact.max_hops.clamp(1, 4)).unwrap_or(2),
        threshold_bp: 1_000,
        ..onyx_scent::DistillerConfig::default()
    };
    let summary = guard.impact_for_line_ranges(&ranges, &cfg)?;

    let hard_threshold_hit = summary.max_heat_bp >= policy.impact.hard_ask_bp;
    let escalates_allow_to_ask = hard_threshold_hit
        || (summary.max_heat_bp >= policy.impact.ask_heat_bp && summary.touches_public_src);

    let summary_line = format_impact_line(
        summary.callers,
        summary.hops,
        summary.touches_public_src,
        summary.max_heat_bp,
        &summary.epicenters,
    );

    Some(ImpactAssessment {
        max_heat_bp: summary.max_heat_bp,
        callers: summary.callers,
        hops: summary.hops,
        touches_public_src: summary.touches_public_src,
        hard_threshold_hit,
        escalates_allow_to_ask,
        epicenters: summary.epicenters,
        summary_line,
    })
}

#[cfg(not(feature = "scent"))]
pub fn evaluate_unified_diff_impact(
    _policy: &WorkspacePolicy,
    _unified_diff: &str,
) -> Option<ImpactAssessment> {
    None
}

/// Formatea la línea de impacto legible que se muestra en TUI y CLI (`REQ-MIX1.3`).
pub fn format_impact_line(
    callers: usize,
    hops: usize,
    touches_public_src: bool,
    max_heat_bp: u32,
    epicenters: &[String],
) -> String {
    let scope = if touches_public_src {
        "scope:src(pub)"
    } else {
        "scope:priv/test"
    };
    let ep_preview = if epicenters.is_empty() {
        String::new()
    } else {
        let shown: Vec<&str> = epicenters
            .iter()
            .take(3)
            .map(|q| q.split_once("::").map_or(q.as_str(), |(_, tail)| tail))
            .collect();
        let extra = if epicenters.len() > 3 {
            format!(" +{}", epicenters.len() - 3)
        } else {
            String::new()
        };
        format!(" (epicenters: {}{extra})", shown.join(", "))
    };
    let caller_word = if callers == 1 { "caller" } else { "callers" };
    let hop_word = if hops == 1 { "hop" } else { "hops" };
    format!(
        "# impact: {callers} {caller_word}, {hops} {hop_word}, {scope} [heat {max_heat_bp}bp]{ep_preview}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_unified_diff_line_ranges_parses_modified_and_added_hunks() {
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -12,4 +12,5 @@ pub fn hot() {
-    old
+    new
@@ -40 +41 @@ fn tail() {}
diff --git a/src/new_file.rs b/src/new_file.rs
new file mode 100644
--- /dev/null
+++ b/src/new_file.rs
@@ -0,0 +1,3 @@
+pub fn created() {}
";
        let ranges = extract_unified_diff_line_ranges(diff);
        assert_eq!(
            ranges,
            vec![
                ("src/lib.rs".to_string(), 12, 15),
                ("src/lib.rs".to_string(), 40, 40),
                ("src/new_file.rs".to_string(), 1, 1),
            ]
        );
    }

    #[cfg(feature = "scent")]
    #[test]
    fn evaluate_unified_diff_impact_computes_scent_heat_on_rust_callers() {
        let dir = std::env::temp_dir().join(format!("onyx_diff_impact_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(
            dir.join("src/lib.rs"),
            "pub fn hot_api(x: i32) -> i32 {\n    x + 1\n}\n\npub fn caller_one() -> i32 {\n    hot_api(1)\n}\n\npub fn caller_two() -> i32 {\n    hot_api(2)\n}\n",
        )
        .unwrap();

        let policy = WorkspacePolicy::new(&dir).unwrap();
        let idx = Mutex::new(onyx_scent::WorkspaceIndex::new());
        let diff = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@
 pub fn hot_api(x: i32) -> i32 {
-    x + 1
+    x + 2
 }
";
        let assessment = evaluate_unified_diff_impact(&policy, diff, &idx)
            .expect("hot_api diff must yield Scent impact");
        assert!(assessment.touches_public_src, "{assessment:?}");
        assert!(assessment.callers >= 2, "{assessment:?}");
        assert!(assessment.max_heat_bp >= policy.impact.ask_heat_bp);
        assert!(assessment.escalates_allow_to_ask, "{assessment:?}");
        assert!(
            assessment.summary_line.contains("hot_api"),
            "{}",
            assessment.summary_line
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

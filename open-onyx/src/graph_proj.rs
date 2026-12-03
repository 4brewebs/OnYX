//! SDD-12 Fase 1 — Proyección pura, determinista y de solo lectura del grafo EAV.
//!
//! Transforma un [`GraphView`] en:
//!
//! * una **topología JSON** compacta (`GraphTopologySnapshot`) para el SSE
//!   de `/graph` (~3–5 KB/tick): nodos con carril, etiqueta y badges, y
//!   aristas sin duplicados;
//! * un **detalle por concepto** (`GraphConceptDetail`) con las propiedades
//!   ya saneadas, para la caché RAM que servirá `GET /api/v1/graph/concept/{id}`.
//!
//! Garantías de determinismo (REQ-12.3, REQ-12.8b):
//!
//! * Sin reloj de pared ni `HashMap`: la salida depende solo del contenido
//!   del grafo. Nodos en orden ascendente de `ConceptId` (garantía de
//!   `query(&[])`), aristas en `BTreeSet` y propiedades en `BTreeMap`.
//! * Presupuesto estructural fijo: con más de [`MAX_BADGE_SCAN_CONCEPTS`]
//!   conceptos se omite el escaneo textual de `agent.mem.text` (badge
//!   `dedup_stub`) y la topología marca `degraded: true`. No hay umbral de
//!   tiempo: el mismo grafo produce siempre el mismo JSON.
//! * Orden de saneamiento obligatorio: cada `Value::Text` pasa primero por
//!   [`scrub_secrets`] y **después** se trunca a [`MAX_CONCEPT_TEXT_BYTES`]
//!   en frontera de carácter UTF-8. Truncar antes dejaría la mitad de un
//!   secreto en la caché RAM cuando el token cruza la frontera.
//! * No requiere `AttrRegistry` ni referencia mutable: `props` y `links`
//!   exponen los nombres ya resueltos y ordenados.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use onyx_soul_agents::{GraphView, Value};
use onyx_workspace::scrub_secrets;
use serde::Serialize;
use serde_json::Value as Json;

/// Versión del esquema de topología servida por SSE.
pub const GRAPH_TOPOLOGY_SCHEMA: &str = "onyx.graph.topology.v1";

/// Presupuesto estructural: por encima de este número de conceptos vivos se
/// omite el escaneo textual de badges sobre observaciones (`degraded: true`).
pub const MAX_BADGE_SCAN_CONCEPTS: usize = 2_000;

/// Presupuesto estructural: tamaño máximo en bytes de un campo de texto en
/// el detalle. El truncado ocurre siempre **después** de `scrub_secrets`.
pub const MAX_CONCEPT_TEXT_BYTES: usize = 16 * 1024;

/// Marcador `@TOON v1` inyectado por `fs_read` en observaciones deduplicadas.
const DEDUP_MARKER: &str = "unchanged_since_tick:";

/// Sufijo que marca un campo de texto truncado a [`MAX_CONCEPT_TEXT_BYTES`].
const TRUNCATED_SUFFIX: &str = "… [truncated]";

/// Tope en caracteres de la etiqueta de un nodo (una sola línea).
const LABEL_MAX_CHARS: usize = 64;

/// Topología ligera del grafo para un tick dado (`mode` `"live"` o
/// `"historical"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphTopologySnapshot {
    pub schema: &'static str,
    pub tick: u64,
    pub mode: &'static str,
    pub total_concepts: usize,
    /// `true` si `total_concepts > MAX_BADGE_SCAN_CONCEPTS` y el escaneo
    /// textual de `dedup_stub` se omitió de forma determinista.
    pub degraded: bool,
    /// Ordenado por `id` ascendente (garantía de `query(&[])`).
    pub nodes: Vec<GraphNodeSummary>,
    /// Sin duplicados, orden `(src, rel, dst)`.
    pub edges: Vec<GraphEdgeSummary>,
}

/// Resumen de un concepto para el lienzo. A cada nodo le corresponde a
/// lo sumo un badge (cada `kind` produce como máximo uno), por lo que el
/// orden fijo `"dirty"`, `"approval_pending"`, `"requires_approval"`,
/// `"dedup_stub"` se cumple por construcción.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphNodeSummary {
    pub id: u64,
    /// `"workspace"` | `"file"` | `"agent"` | `"tool"` | `"mem_call"` |
    /// `"mem_observe"` | `"other"`.
    pub kind: &'static str,
    /// Carril determinista: 0 (workspace/archivos), 1 (agentes),
    /// 2 (memoria/herramientas).
    pub lane: u8,
    /// Etiqueta de una línea, ya pasada por `scrub_secrets` (máx. 64 chars).
    pub label: String,
    /// Estado del agente (`agent.state`); solo para `kind == "agent"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Correlativo de memoria (`agent.mem.seq`); solo nodos de memoria.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_seq: Option<u64>,
    /// Tick de memoria (`agent.mem.tick`); solo nodos de memoria.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_tick: Option<u64>,
    /// Tick de origen del dedup (`unchanged_since_tick:<N>`); solo `mem_observe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedup_since_tick: Option<u64>,
    /// `"dirty"` | `"approval_pending"` | `"requires_approval"` | `"dedup_stub"`.
    pub badges: Vec<&'static str>,
}

/// Arista dirigida `(src, rel, dst)`. `Ord` para la deduplicación en `BTreeSet`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GraphEdgeSummary {
    pub src: u64,
    pub rel: String,
    pub dst: u64,
}

/// Detalle de un concepto: todas sus propiedades ya saneadas y truncadas,
/// más sus aristas salientes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphConceptDetail {
    pub id: u64,
    pub tick: u64,
    /// `true` si algún campo `Value::Text` se recortó a
    /// [`MAX_CONCEPT_TEXT_BYTES`].
    pub truncated: bool,
    /// Claves = nombres completos de atributo (orden lexicográfico).
    pub props: BTreeMap<String, Json>,
    /// Aristas salientes, orden `(rel, dst)`.
    pub links: Vec<GraphEdgeSummary>,
}

/// Resultado de [`project_graph`]: topología serializada y detalles por
/// concepto en `Arc<str>` (clonables baratas para los hilos SSE; el `Mutex`
/// de Fase 2 solo intercambia estos `Arc`).
#[derive(Debug, Clone)]
pub struct CachedGraphProjection {
    pub tick: u64,
    pub topology_json: Arc<str>,
    /// Detalle JSON pre-saneado y truncado, indexado por `ConceptId.0`.
    pub details: BTreeMap<u64, Arc<str>>,
}

/// Proyecta el grafo de forma pura y determinista.
///
/// Solo usa `query`, `props` y `links` de la vista de solo lectura: no muta
/// nada, no avanza ticks y no necesita `AttrRegistry`. `mode` es `"live"`
/// (tick actual del motor) o `"historical"` (snapshot en un grafo temporal).
pub fn project_graph(
    graph: &dyn GraphView,
    tick: u64,
    mode: &'static str,
) -> CachedGraphProjection {
    let ids = graph.query(&[]);
    let degraded = ids.len() > MAX_BADGE_SCAN_CONCEPTS;

    // Pasa 1: aristas de todos los nodos (una sola llamada `links` por nodo;
    // se conserva para el detalle y para deduplicar en `BTreeSet`).
    let mut links_by_id: Vec<(u64, Vec<GraphEdgeSummary>)> = Vec::with_capacity(ids.len());
    let mut edges: BTreeSet<(u64, String, u64)> = BTreeSet::new();
    for id in &ids {
        let links: Vec<GraphEdgeSummary> = graph
            .links(*id)
            .into_iter()
            .map(|(rel, dst)| GraphEdgeSummary {
                src: id.0,
                rel,
                dst: dst.0,
            })
            .collect();
        for e in &links {
            edges.insert((e.src, e.rel.clone(), e.dst));
        }
        links_by_id.push((id.0, links));
    }
    let approval_targets: BTreeSet<u64> = edges
        .iter()
        .filter(|(_, rel, _)| rel.as_str() == "agent.requires_approval")
        .map(|(_, _, dst)| *dst)
        .collect();
    let edge_list: Vec<GraphEdgeSummary> = edges
        .iter()
        .map(|(src, rel, dst)| GraphEdgeSummary {
            src: *src,
            rel: rel.clone(),
            dst: *dst,
        })
        .collect();

    // Pasa 2: nodos y detalles.
    // `links_by_id` se construyó en el mismo orden que `ids` (ascendente),
    // por lo que se recorren juntos sin búsqueda lineal.
    let mut nodes: Vec<GraphNodeSummary> = Vec::with_capacity(ids.len());
    let mut details: BTreeMap<u64, Arc<str>> = BTreeMap::new();
    for (id, (_, links)) in ids.iter().zip(&links_by_id) {
        let props = graph.props(*id);
        nodes.push(build_node(id.0, &props, degraded, &approval_targets));
        details.insert(id.0, build_detail(id.0, tick, &props, links));
    }

    let snapshot = GraphTopologySnapshot {
        schema: GRAPH_TOPOLOGY_SCHEMA,
        tick,
        mode,
        total_concepts: ids.len(),
        degraded,
        nodes,
        edges: edge_list,
    };
    let topology_json =
        serde_json::to_string(&snapshot).expect("la topología solo serializa JSON válido");
    CachedGraphProjection {
        tick,
        topology_json: Arc::from(topology_json),
        details,
    }
}

/// Clasifica un concepto por sus propiedades (nombres completos).
/// La prioridad es determinista y refleja el modelo real: el concepto de
/// archivo se distingue por `ws.file.path`, el de workspace por `ws.mode`,
/// `ws.plan.*`, `ws.services.*` o `ws.llm.*`, y los del soul de agentes por
/// sus prefijos `agent.`.
fn classify(props: &[(String, Value)]) -> (&'static str, u8) {
    if prop_is(props, "ws.file.path") {
        ("file", 0)
    } else if prop_is(props, "ws.mode")
        || has_prefix(props, "ws.plan.")
        || has_prefix(props, "ws.services.")
        || has_prefix(props, "ws.llm.")
    {
        ("workspace", 0)
    } else if prop_is(props, "agent.name") {
        ("agent", 1)
    } else if prop_is(props, "agent.tool.name") {
        ("tool", 2)
    } else {
        match prop_text(props, "agent.mem.kind") {
            Some("call") => ("mem_call", 2),
            Some("observe") => ("mem_observe", 2),
            // Otros tipos de memoria (`say`, `user`, `system`, …).
            Some(_) => ("other", 2),
            None => ("other", 0),
        }
    }
}

fn build_node(
    id: u64,
    props: &[(String, Value)],
    degraded: bool,
    approval_targets: &BTreeSet<u64>,
) -> GraphNodeSummary {
    let (kind, lane) = classify(props);
    let mut badges: Vec<&'static str> = Vec::new();
    let mut state = None;
    let mut mem_seq = None;
    let mut mem_tick = None;
    let mut dedup_since_tick = None;

    match kind {
        "file" => {
            if matches!(prop(props, "ws.file.dirty"), Some(Value::Bool(true))) {
                badges.push("dirty");
            }
        }
        "agent" => {
            if let Some(Value::Text(s)) = prop(props, "agent.state") {
                state = Some(s.clone());
            }
            if prop(props, "agent.pending_tool").is_some_and(is_non_empty) {
                badges.push("approval_pending");
            }
        }
        "tool" => {
            if approval_targets.contains(&id) {
                badges.push("requires_approval");
            }
        }
        "mem_call" | "mem_observe" => {
            if let Some(Value::Int(n)) = prop(props, "agent.mem.seq") {
                mem_seq = Some(u64::try_from(*n).unwrap_or(0));
            }
            if let Some(Value::Int(n)) = prop(props, "agent.mem.tick") {
                mem_tick = Some(u64::try_from(*n).unwrap_or(0));
            }
            // REQ-12.4: el escaneo textual solo se hace en `mem_observe` y
            // nunca cuando el grafo excede el presupuesto estructural.
            if !degraded && kind == "mem_observe" {
                if let Some(Value::Text(text)) = prop(props, "agent.mem.text") {
                    if let Some(since) = parse_dedup_tick(text) {
                        dedup_since_tick = Some(since);
                        badges.push("dedup_stub");
                    }
                }
            }
        }
        _ => {}
    }

    GraphNodeSummary {
        id,
        kind,
        lane,
        label: build_label(kind, props, id),
        state,
        mem_seq,
        mem_tick,
        dedup_since_tick,
        badges,
    }
}

fn build_label(kind: &str, props: &[(String, Value)], id: u64) -> String {
    let raw: String = match kind {
        "workspace" => "workspace".to_string(),
        "file" => prop_text(props, "ws.file.path")
            .map(|p| file_basename(p).to_string())
            .unwrap_or_else(|| "file".to_string()),
        "agent" => prop_text(props, "agent.name")
            .unwrap_or("agent")
            .to_string(),
        "tool" => prop_text(props, "agent.tool.name")
            .unwrap_or("tool")
            .to_string(),
        "mem_call" | "mem_observe" => {
            let prefix = if kind == "mem_call" {
                "call"
            } else {
                "observe"
            };
            let seq = prop(props, "agent.mem.seq").and_then(|v| match v {
                Value::Int(n) => Some(u64::try_from(*n).unwrap_or(0)),
                _ => None,
            });
            match seq {
                Some(s) => format!("{prefix} #{s}"),
                None => prefix.to_string(),
            }
        }
        _ => format!("concept #{id}"),
    };
    labelize(&raw)
}

/// Etiqueta de una línea: `scrub_secrets` → primera línea → máx. 64 chars.
fn labelize(raw: &str) -> String {
    let scrubbed = scrub_secrets(raw);
    let line = scrubbed.split(['\r', '\n']).next().unwrap_or("").trim_end();
    line.chars().take(LABEL_MAX_CHARS).collect()
}

/// Segmento final de una ruta (`/` o `\\`).
fn file_basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

/// Sanea un texto de detalle: primero `scrub_secrets`, luego truncado a
/// [`MAX_CONCEPT_TEXT_BYTES`] en frontera UTF-8. Devuelve `(texto, recortó)`.
fn sanitize_text(raw: &str) -> (String, bool) {
    let scrubbed = scrub_secrets(raw);
    if scrubbed.len() <= MAX_CONCEPT_TEXT_BYTES {
        return (scrubbed, false);
    }
    let mut end = MAX_CONCEPT_TEXT_BYTES;
    while end > 0 && !scrubbed.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = scrubbed[..end].to_string();
    out.push_str(TRUNCATED_SUFFIX);
    (out, true)
}

fn build_detail(
    id: u64,
    tick: u64,
    props: &[(String, Value)],
    links: &[GraphEdgeSummary],
) -> Arc<str> {
    let mut json_props: BTreeMap<String, Json> = BTreeMap::new();
    let mut truncated = false;
    for (name, value) in props {
        let json = match value {
            Value::Bool(b) => Json::Bool(*b),
            Value::Int(n) => Json::from(*n),
            Value::Float(f) => match serde_json::Number::from_f64(*f) {
                Some(n) => Json::Number(n),
                // JSON no admite NaN/±inf: se serializan como texto
                // determinista.
                None => Json::String(if f.is_nan() {
                    "NaN".to_string()
                } else if *f > 0.0 {
                    "inf".to_string()
                } else {
                    "-inf".to_string()
                }),
            },
            Value::Text(t) => {
                let (clean, was_cut) = sanitize_text(t);
                truncated = truncated || was_cut;
                Json::String(clean)
            }
            Value::Concept(c) => Json::from(c.0),
        };
        json_props.insert(name.clone(), json);
    }
    let detail = GraphConceptDetail {
        id,
        tick,
        truncated,
        props: json_props,
        links: links.to_vec(),
    };
    let json = serde_json::to_string(&detail).expect("el detalle solo serializa JSON válido");
    Arc::from(json)
}

/// Extrae `<N>` del primer marcador `unchanged_since_tick:<N>` (sin regex):
/// dígitos ASCII contiguos tras el prefijo literal. Sin dígitos o con
/// desborde de `u64`, no hay badge.
fn parse_dedup_tick(text: &str) -> Option<u64> {
    let rest = text.split_once(DEDUP_MARKER)?.1;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn prop<'a>(props: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    props
        .iter()
        .find(|(k, _)| k.as_str() == name)
        .map(|(_, v)| v)
}

fn prop_is(props: &[(String, Value)], name: &str) -> bool {
    prop(props, name).is_some()
}

fn prop_text<'a>(props: &'a [(String, Value)], name: &str) -> Option<&'a str> {
    match prop(props, name) {
        Some(Value::Text(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn has_prefix(props: &[(String, Value)], prefix: &str) -> bool {
    props.iter().any(|(k, _)| k.starts_with(prefix))
}

fn is_non_empty(value: &Value) -> bool {
    !matches!(value, Value::Text(s) if s.is_empty())
}

#[cfg(test)]
mod tests {
    //! Batería `TEST-12.4` (SDD-12 Fase 1): proyector puro.

    use onyx_soul_agents::{AgentGraph, AttrRegistry, Graph, Value};

    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum BuildOrder {
        A,
        B,
    }

    /// Grafo de ejemplo con el mismo contenido en ambos órdenes: los
    /// `ConceptId` son idénticos (mismo orden de `create`), pero el orden de
    /// registro de atributos, de `set` y de `relate` difiere.
    fn build_graph(order: BuildOrder) -> AgentGraph {
        let mut g = AgentGraph::new();
        // Los 11 nombres se registran en orden distinto en cada rama (cambia
        // la numeración de `Attr`), pero las bindings quedan en su posición
        // canónica: la vista se resuelve por nombre, no por número.
        let (
            name,
            state,
            pending,
            mem_kind,
            mem_text,
            mem_seq,
            mem_tick,
            tool_name,
            file_path,
            file_dirty,
            mode,
        ) = match order {
            BuildOrder::A => {
                let name = g.attr("agent.name");
                let state = g.attr("agent.state");
                let pending = g.attr("agent.pending_tool");
                let mem_kind = g.attr("agent.mem.kind");
                let mem_text = g.attr("agent.mem.text");
                let mem_seq = g.attr("agent.mem.seq");
                let mem_tick = g.attr("agent.mem.tick");
                let tool_name = g.attr("agent.tool.name");
                let file_path = g.attr("ws.file.path");
                let file_dirty = g.attr("ws.file.dirty");
                let mode = g.attr("ws.mode");
                (
                    name, state, pending, mem_kind, mem_text, mem_seq, mem_tick, tool_name,
                    file_path, file_dirty, mode,
                )
            }
            BuildOrder::B => {
                let mode = g.attr("ws.mode");
                let file_dirty = g.attr("ws.file.dirty");
                let file_path = g.attr("ws.file.path");
                let tool_name = g.attr("agent.tool.name");
                let mem_tick = g.attr("agent.mem.tick");
                let mem_seq = g.attr("agent.mem.seq");
                let mem_text = g.attr("agent.mem.text");
                let mem_kind = g.attr("agent.mem.kind");
                let pending = g.attr("agent.pending_tool");
                let state = g.attr("agent.state");
                let name = g.attr("agent.name");
                (
                    name, state, pending, mem_kind, mem_text, mem_seq, mem_tick, tool_name,
                    file_path, file_dirty, mode,
                )
            }
        };
        let r_tool = g.attr("agent.has_tool");
        let r_appr = g.attr("agent.requires_approval");
        let r_mem = g.attr("agent.has_memory");

        let agent = g.create();
        let tool = g.create();
        let mem = g.create();
        let file = g.create();
        let ws = g.create();

        match order {
            BuildOrder::A => {
                g.set(agent, name, Value::Text("main".into()));
                g.set(agent, state, Value::Text("waiting_approval".into()));
                g.set(agent, pending, Value::Text("shell_exec".into()));
                g.set(tool, tool_name, Value::Text("shell_exec".into()));
                g.set(mem, mem_kind, Value::Text("observe".into()));
                g.set(
                    mem,
                    mem_text,
                    Value::Text("fs_read: unchanged_since_tick:17".into()),
                );
                g.set(mem, mem_seq, Value::Int(3));
                g.set(mem, mem_tick, Value::Int(17));
                g.set(file, file_path, Value::Text("src/main.rs".into()));
                g.set(file, file_dirty, Value::Bool(true));
                g.set(ws, mode, Value::Text("build".into()));
            }
            BuildOrder::B => {
                g.set(ws, mode, Value::Text("build".into()));
                g.set(file, file_dirty, Value::Bool(true));
                g.set(file, file_path, Value::Text("src/main.rs".into()));
                g.set(mem, mem_tick, Value::Int(17));
                g.set(mem, mem_seq, Value::Int(3));
                g.set(
                    mem,
                    mem_text,
                    Value::Text("fs_read: unchanged_since_tick:17".into()),
                );
                g.set(mem, mem_kind, Value::Text("observe".into()));
                g.set(tool, tool_name, Value::Text("shell_exec".into()));
                g.set(agent, pending, Value::Text("shell_exec".into()));
                g.set(agent, state, Value::Text("waiting_approval".into()));
                g.set(agent, name, Value::Text("main".into()));
            }
        }
        match order {
            BuildOrder::A => {
                g.relate(agent, r_tool, tool);
                g.relate(agent, r_appr, tool);
                g.relate(agent, r_mem, mem);
            }
            BuildOrder::B => {
                g.relate(agent, r_mem, mem);
                g.relate(agent, r_appr, tool);
                g.relate(agent, r_tool, tool);
            }
        }
        g
    }

    /// Mirror de solo-test para inspeccionar la topología serializada.
    /// `GraphTopologySnapshot` solo deriva `Serialize` (Fase 2 solo la
    /// serializa y reparte como `Arc<str>`); el mirror usa `String` donde el
    /// tipo público usa `&'static str` (no deserializable).
    #[derive(serde::Deserialize)]
    struct TNode {
        id: u64,
        kind: String,
        lane: u8,
        label: String,
        #[serde(default)]
        state: Option<String>,
        #[serde(default)]
        mem_seq: Option<u64>,
        #[serde(default)]
        mem_tick: Option<u64>,
        #[serde(default)]
        dedup_since_tick: Option<u64>,
        #[serde(default)]
        badges: Vec<String>,
    }

    #[derive(serde::Deserialize)]
    struct TEdge {
        src: u64,
        rel: String,
        dst: u64,
    }

    #[derive(serde::Deserialize)]
    struct TSnap {
        schema: String,
        tick: u64,
        mode: String,
        total_concepts: usize,
        degraded: bool,
        nodes: Vec<TNode>,
        edges: Vec<TEdge>,
    }

    fn parse_topology(json: &str) -> TSnap {
        serde_json::from_str::<TSnap>(json).expect("topología JSON válida")
    }

    fn has_badge(n: &TNode, badge: &str) -> bool {
        n.badges.iter().any(|b| b == badge)
    }

    // TEST-12.4 (a) — Invariancia al orden de inserción (REQ-12.8b):
    // mismos `ConceptId`, `props` y `links` en distinto orden → JSON
    // idéntico byte a byte (topología y detalle).
    #[test]
    fn test_12_4a_insertion_order_invariance() {
        let a = build_graph(BuildOrder::A);
        let b = build_graph(BuildOrder::B);
        let pa = project_graph(&a, 17, "live");
        let pb = project_graph(&b, 17, "live");
        assert_eq!(pa.topology_json.as_ref(), pb.topology_json.as_ref());
        assert_eq!(pa.details.len(), 5);
        for (id, da) in &pa.details {
            let db = &pb.details[id];
            assert_eq!(
                da.as_ref(),
                db.as_ref(),
                "el detalle de {id} no es invariante al orden"
            );
        }
    }

    // TEST-12.4 (b) — `scrub_secrets` antes del truncado UTF-8 a 16 KiB
    // (REQ-12.3): un token `sk-…` colocado de modo que su cola cruce la
    // frontera de 16384 bytes. Si se truncara primero, quedaría una cola
    // de <16 caracteres que el scrubber no enmascara y se filtraría a la
    // caché RAM.
    #[test]
    fn test_12_4b_scrub_before_truncate_at_16kib_boundary() {
        let mut g = AgentGraph::new();
        let kind = g.attr("agent.mem.kind");
        let text = g.attr("agent.mem.text");
        let c = g.create();
        // 16378 'x' + "sk-" + cola de 16 alfanuméricos: raw = 16397 B;
        // tras el scrub = 16388 B (> 16384 → truncado en 16384).
        let raw = format!("{}sk-abcdef1234567890", "x".repeat(16378));
        g.set(c, kind, Value::Text("observe".into()));
        g.set(c, text, Value::Text(raw));

        let p = project_graph(&g, 1, "live");
        let detail = serde_json::from_str::<serde_json::Value>(p.details[&c.0].as_ref())
            .expect("detalle JSON válido");
        let field = detail["props"]["agent.mem.text"]
            .as_str()
            .expect("texto presente");
        assert!(
            !field.contains("abc"),
            "cola parcial del token filtrada: {field:?}"
        );
        assert!(
            !field.contains("abcdef1234567890"),
            "token completo filtrado"
        );
        assert!(
            field.ends_with(TRUNCATED_SUFFIX),
            "el campo debe truncarse a 16 KiB"
        );
        assert!(
            detail["truncated"].as_bool().unwrap(),
            "bandera `truncated`"
        );
    }

    // TEST-12.4 (c) — Detección exacta de `dedup_stub` (REQ-12.4):
    // solo en `mem_observe` con marcador `unchanged_since_tick:<N>` válido;
    // ni en `call`, ni con marcador sin dígitos.
    #[test]
    fn test_12_4c_dedup_stub_only_on_observe_with_marker() {
        let mut g = AgentGraph::new();
        let kind = g.attr("agent.mem.kind");
        let text = g.attr("agent.mem.text");
        let obs = g.create();
        g.set(obs, kind, Value::Text("observe".into()));
        g.set(
            obs,
            text,
            Value::Text("file unchanged; unchanged_since_tick:17".into()),
        );
        let call = g.create();
        g.set(call, kind, Value::Text("call".into()));
        g.set(
            call,
            text,
            Value::Text("shell_exec: unchanged_since_tick:17".into()),
        );
        let bare = g.create();
        g.set(bare, kind, Value::Text("observe".into()));
        g.set(
            bare,
            text,
            Value::Text("unchanged_since_tick: covered_by:1-20".into()),
        );

        let p = project_graph(&g, 18, "live");
        let snap = parse_topology(p.topology_json.as_ref());
        let node = |id: u64| {
            snap.nodes
                .iter()
                .find(|n| n.id == id)
                .expect("nodo presente")
        };
        let obs_n = node(obs.0);
        assert_eq!(obs_n.kind, "mem_observe");
        assert!(has_badge(obs_n, "dedup_stub"));
        assert_eq!(obs_n.dedup_since_tick, Some(17));
        let call_n = node(call.0);
        assert_eq!(call_n.kind, "mem_call");
        assert!(!has_badge(call_n, "dedup_stub"), "el `call` no tiene badge");
        assert_eq!(call_n.dedup_since_tick, None);
        let bare_n = node(bare.0);
        assert!(!has_badge(bare_n, "dedup_stub"), "sin dígitos no hay badge");
        assert_eq!(bare_n.dedup_since_tick, None);
    }

    // TEST-12.4 (d) — Degradación determinista (REQ-12.3): con más de
    // `MAX_BADGE_SCAN_CONCEPTS` conceptos, `degraded: true`, sin escaneo de
    // `dedup_stub` y JSON reproducible.
    #[test]
    fn test_12_4d_degraded_beyond_budget_is_deterministic() {
        let mut g = AgentGraph::new();
        let kind = g.attr("agent.mem.kind");
        let text = g.attr("agent.mem.text");
        for i in 0..=MAX_BADGE_SCAN_CONCEPTS as u64 {
            let c = g.create();
            g.set(c, kind, Value::Text("observe".into()));
            g.set(
                c,
                text,
                Value::Text(format!("unchanged_since_tick:{}", 100 + i)),
            );
        }
        let p1 = project_graph(&g, 1, "live");
        let p2 = project_graph(&g, 1, "live");
        assert_eq!(p1.topology_json.as_ref(), p2.topology_json.as_ref());
        let snap = parse_topology(p1.topology_json.as_ref());
        assert!(snap.degraded, "el presupuesto estructural debe degradar");
        assert_eq!(snap.total_concepts, MAX_BADGE_SCAN_CONCEPTS + 1);
        assert!(
            !snap.nodes.iter().any(|n| has_badge(n, "dedup_stub")),
            "degradado: sin escaneo textual de dedup"
        );
    }

    // Clasificación, carriles, badges y aristas del grafo de ejemplo.
    #[test]
    fn test_classification_lanes_badges_and_edges() {
        let g = build_graph(BuildOrder::A);
        let p = project_graph(&g, 17, "live");
        let snap = parse_topology(p.topology_json.as_ref());
        assert_eq!(snap.schema, GRAPH_TOPOLOGY_SCHEMA);
        assert_eq!(snap.tick, 17);
        assert_eq!(snap.mode, "live");
        assert!(!snap.degraded);
        assert_eq!(snap.nodes.len(), 5);
        assert_eq!(snap.edges.len(), 3);

        let by_kind = |k: &str| snap.nodes.iter().filter(|n| n.kind == k).count();
        assert_eq!(by_kind("workspace"), 1);
        assert_eq!(by_kind("file"), 1);
        assert_eq!(by_kind("agent"), 1);
        assert_eq!(by_kind("tool"), 1);
        assert_eq!(by_kind("mem_observe"), 1);

        let ws = snap.nodes.iter().find(|n| n.kind == "workspace").unwrap();
        assert_eq!((ws.lane, ws.label.as_str()), (0, "workspace"));
        let file = snap.nodes.iter().find(|n| n.kind == "file").unwrap();
        assert_eq!((file.lane, file.label.as_str()), (0, "main.rs"));
        assert!(has_badge(file, "dirty"));
        let agent = snap.nodes.iter().find(|n| n.kind == "agent").unwrap();
        assert_eq!(
            (agent.lane, agent.state.as_deref()),
            (1, Some("waiting_approval"))
        );
        assert!(has_badge(agent, "approval_pending"));
        let tool = snap.nodes.iter().find(|n| n.kind == "tool").unwrap();
        assert_eq!((tool.lane, tool.label.as_str()), (2, "shell_exec"));
        assert!(has_badge(tool, "requires_approval"));
        let mem = snap.nodes.iter().find(|n| n.kind == "mem_observe").unwrap();
        assert_eq!(
            (mem.lane, mem.mem_seq, mem.mem_tick),
            (2, Some(3), Some(17))
        );
        assert_eq!(mem.label, "observe #3");

        // Aristas sin duplicados, orden `(src, rel, dst)`.
        let rels: Vec<&str> = snap.edges.iter().map(|e| e.rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "agent.has_memory",
                "agent.has_tool",
                "agent.requires_approval"
            ]
        );
    }

    // Grafo vacío: topología nula coherente y sin detalles.
    #[test]
    fn test_empty_graph_projects_empty_topology() {
        let g = AgentGraph::new();
        let p = project_graph(&g, 0, "live");
        let snap = parse_topology(p.topology_json.as_ref());
        assert_eq!(snap.total_concepts, 0);
        assert!(!snap.degraded);
        assert!(snap.nodes.is_empty());
        assert!(snap.edges.is_empty());
        assert!(p.details.is_empty());
        assert_eq!(p.tick, 0);
    }

    // Mapeo de valores exóticos en el detalle: `Float` no finito como texto
    // determinista y `Concept` como número; reproducible entre proyecciones.
    #[test]
    fn test_detail_value_mapping_is_deterministic() {
        let mut g = AgentGraph::new();
        let a_f = g.attr("ws.effect.note");
        let a_c = g.attr("ws.ref");
        let c = g.create();
        let target = g.create();
        g.set(c, a_f, Value::Float(f64::NAN));
        g.set(c, a_c, Value::Concept(target));

        let p1 = project_graph(&g, 2, "historical");
        let d = serde_json::from_str::<serde_json::Value>(p1.details[&c.0].as_ref())
            .expect("detalle JSON válido");
        assert_eq!(d["props"]["ws.effect.note"], Json::String("NaN".into()));
        assert_eq!(d["props"]["ws.ref"], Json::from(target.0));
        assert_eq!(d["tick"], 2);
        let p2 = project_graph(&g, 2, "historical");
        assert_eq!(p1.details[&c.0].as_ref(), p2.details[&c.0].as_ref());
    }

    // Etiqueta de nodo: una línea, con secretos enmascarados y tope de 64 chars.
    #[test]
    fn test_label_is_single_line_scrubbed_and_capped() {
        let mut g = AgentGraph::new();
        let name = g.attr("agent.name");
        let c = g.create();
        let raw = format!("sk-abcdefghijklmnopqrst {}", "z".repeat(80));
        g.set(c, name, Value::Text(raw));

        let p = project_graph(&g, 1, "live");
        let snap = parse_topology(p.topology_json.as_ref());
        let n = snap.nodes.iter().find(|n| n.id == c.0).unwrap();
        assert_eq!(n.kind, "agent");
        assert!(!n.label.contains('\n') && !n.label.contains('\r'));
        assert_eq!(n.label.chars().count(), LABEL_MAX_CHARS);
        assert!(
            n.label.starts_with("[REDACTED]"),
            "el token debe enmascararse: {}",
            n.label
        );
        assert!(!n.label.contains("mnopqrst"));
    }
}

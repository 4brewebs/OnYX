//! Context edits, provider-rejection rollback, meter ingress and orphan repair
//! (proposal1 D-1..D-5).
//!
//! Memory stays in the graph: edits never delete or overwrite entries. `drop`
//! hides an entry with `mem_hidden = true` and its `mem_hidden_rev`; `replace`
//! hides the original the same way and appends a new entry carrying
//! `mem_replaces = seq` and `mem_added_rev`. Every accepted edit increments the
//! agent's `mem_rev`. Revert uses those revisions to restore visibility without
//! deleting anything.

use std::collections::{BTreeMap, VecDeque};

use onyx_core::{AttrRegistry, ConceptId, Ctx, GraphView, OnyxError, OnyxEvent, OnyxSystem, Value};

use crate::config::AgentConfig;
use crate::graph::append_agent_memory;
use crate::meter::{METER_SOURCE, MeterReport};
use crate::util::{current_tick, data, domain, fault, int, text};
use crate::vocab::{AgentState, Vocab};

pub const MEMORY_NAME: &str = "agent_memory";

/// Exact text of the synthetic result for a tool call left without a result.
pub const ORPHAN_TOOL_ERROR: &str =
    "error: no result (process stopped before the tool returned); re-run if still needed";

/// One structured memory edit (proposal1 D-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemoryOp {
    Drop { seq: i64 },
    Replace { seq: i64, text: String },
}

/// Builds the `AgentMemoryEdit` domain event. `subject` is the agent; ops are
/// encoded in order as `(mem_ops, mem_seq[, mem_text])` data entries.
pub fn memory_edit_event(v: &Vocab, agent: ConceptId, ops: &[MemoryOp]) -> OnyxEvent {
    let mut data = Vec::new();
    for op in ops {
        match op {
            MemoryOp::Drop { seq } => {
                data.push((v.mem_ops, Value::Text("drop".to_string())));
                data.push((v.mem_seq, Value::Int(*seq)));
            }
            MemoryOp::Replace { seq, text } => {
                data.push((v.mem_ops, Value::Text("replace".to_string())));
                data.push((v.mem_seq, Value::Int(*seq)));
                data.push((v.mem_text, Value::Text(text.clone())));
            }
        }
    }
    domain(v.ev_memory_edit, Some(agent), data)
}

/// Builds the `AgentMemoryRevert` domain event. `subject` is the agent and
/// `to_rev` travels in the `mem_rev` data slot.
pub fn memory_revert_event(v: &Vocab, agent: ConceptId, to_rev: i64) -> OnyxEvent {
    domain(
        v.ev_memory_revert,
        Some(agent),
        vec![(v.mem_rev, Value::Int(to_rev))],
    )
}

/// Plain memory entry view (2016 graph entry with edit metadata).
#[derive(Clone, Debug)]
pub(crate) struct MemEntry {
    pub id: ConceptId,
    pub seq: i64,
    pub kind: String,
    pub text: String,
    pub hidden: bool,
    pub replaces: Option<i64>,
}

pub(crate) fn load_entries<G: GraphView + ?Sized>(
    g: &G,
    v: &Vocab,
    agent: ConceptId,
) -> Vec<MemEntry> {
    g.related(agent, v.rel_memory)
        .into_iter()
        .map(|id| {
            let replaces = match g.get(id, v.mem_replaces) {
                Some(Value::Int(n)) => Some(n),
                _ => None,
            };
            MemEntry {
                id,
                seq: int(g, id, v.mem_seq).unwrap_or(0),
                kind: text(g, id, v.mem_kind).unwrap_or_default(),
                text: text(g, id, v.mem_text).unwrap_or_default(),
                hidden: matches!(g.get(id, v.mem_hidden), Some(Value::Bool(true))),
                replaces,
            }
        })
        .collect()
}

/// Resolves the chronological anchor of an entry through its `mem_replaces`
/// chain. Returns the entry index of the original entry.
fn anchor_index(entries: &[MemEntry], seq_to_idx: &BTreeMap<i64, usize>, mut idx: usize) -> usize {
    let mut steps = 0usize;
    while let Some(rep) = entries[idx].replaces {
        steps += 1;
        if steps > entries.len() {
            break;
        }
        let Some(&next) = seq_to_idx.get(&rep) else {
            break;
        };
        if next == idx {
            break;
        }
        idx = next;
    }
    idx
}

/// Visible entries in projection order: hidden entries are omitted and a
/// replacement takes the chronological position of the entry it replaces.
pub(crate) fn ordered_visible<G: GraphView + ?Sized>(
    g: &G,
    v: &Vocab,
    agent: ConceptId,
) -> Vec<MemEntry> {
    let entries = load_entries(g, v, agent);
    let mut seq_to_idx = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        if e.seq != 0 {
            seq_to_idx.insert(e.seq, i);
        }
    }
    let mut visible: Vec<(usize, usize)> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.hidden)
        .map(|(i, _)| (anchor_index(&entries, &seq_to_idx, i), i))
        .collect();
    visible.sort();
    visible
        .into_iter()
        .map(|(_, i)| entries[i].clone())
        .collect()
}

/// Projected memory for `AgentView.memory`: `(kind, text)` in visible order.
pub fn projected_memory<G: GraphView + ?Sized>(
    g: &G,
    v: &Vocab,
    agent: ConceptId,
) -> Vec<(String, String)> {
    ordered_visible(g, v, agent)
        .into_iter()
        .map(|e| (e.kind, e.text))
        .collect()
}

pub struct AgentMemorySystem {
    config: AgentConfig,
    vocab: Option<Vocab>,
    restore_pending: bool,
}

impl AgentMemorySystem {
    pub fn new(config: AgentConfig) -> Self {
        Self {
            config,
            vocab: None,
            restore_pending: false,
        }
    }
}

pub fn make_memory(spec: &onyx_core::SystemSpec) -> Result<Box<dyn OnyxSystem>, OnyxError> {
    Ok(Box::new(AgentMemorySystem::new(AgentConfig::from_params(
        &spec.params,
    )?)))
}

impl OnyxSystem for AgentMemorySystem {
    fn name(&self) -> &str {
        MEMORY_NAME
    }

    fn init(&mut self, attrs: &mut dyn AttrRegistry) -> Result<(), OnyxError> {
        self.vocab = Some(Vocab::resolve_with(attrs, &self.config.vocab_prefix));
        Ok(())
    }

    fn on_restore(&mut self, _graph: &dyn GraphView) {
        self.restore_pending = true;
    }

    fn run(&mut self, ctx: &mut Ctx) {
        let Some(v) = self.vocab else { return };
        let Some(now) = current_tick(ctx.inbox) else {
            return;
        };
        if self.restore_pending {
            self.restore_pending = false;
            repair_orphans(ctx, &v, now);
        }
        let inbox = ctx.inbox;
        for event in inbox {
            match event {
                OnyxEvent::Domain(d) if d.kind == v.ev_memory_edit => {
                    apply_edit_event(ctx, &v, now, d);
                }
                OnyxEvent::Domain(d) if d.kind == v.ev_memory_revert => {
                    apply_revert_event(ctx, &v, now, d);
                }
                OnyxEvent::Ingress(onyx_core::IngressEvent::Raw { source, bytes })
                    if source == METER_SOURCE =>
                {
                    if let Some(report) = MeterReport::decode(bytes) {
                        apply_meter_report(ctx, &v, &report);
                    }
                }
                _ => {}
            }
        }
    }
}

fn parse_edit_ops(
    v: &Vocab,
    data_items: &[(onyx_core::Attr, Value)],
) -> Result<Vec<MemoryOp>, String> {
    let mut ops: Vec<MemoryOp> = Vec::new();
    let mut current: Option<(String, Option<i64>, Option<String>)> = None;
    let flush = |cur: Option<(String, Option<i64>, Option<String>)>,
                 ops: &mut Vec<MemoryOp>|
     -> Result<(), String> {
        let Some((name, seq, txt)) = cur else {
            return Ok(());
        };
        let seq = seq.ok_or_else(|| format!("memory edit op `{name}` is missing its seq"))?;
        match name.as_str() {
            "drop" => ops.push(MemoryOp::Drop { seq }),
            "replace" => {
                let text = txt.ok_or_else(|| {
                    format!("memory edit replace op for seq {seq} is missing its text")
                })?;
                ops.push(MemoryOp::Replace { seq, text });
            }
            other => return Err(format!("unknown memory edit op `{other}`")),
        }
        Ok(())
    };
    for (key, value) in data_items {
        if *key == v.mem_ops {
            flush(current.take(), &mut ops)?;
            let name = match value {
                Value::Text(t) => t.clone(),
                _ => return Err("memory edit op name must be text".to_string()),
            };
            current = Some((name, None, None));
        } else if *key == v.mem_seq {
            let n = match value {
                Value::Int(n) => *n,
                _ => return Err("memory edit seq must be an integer".to_string()),
            };
            match current.as_mut() {
                Some((_, seq, _)) => *seq = Some(n),
                None => return Err("memory edit op data before op name".to_string()),
            }
        } else if *key == v.mem_text {
            let t = match value {
                Value::Text(t) => t.clone(),
                _ => return Err("memory edit text must be text".to_string()),
            };
            match current.as_mut() {
                Some((_, _, txt)) => *txt = Some(t),
                None => return Err("memory edit op data before op name".to_string()),
            }
        }
    }
    flush(current.take(), &mut ops)?;
    if ops.is_empty() {
        return Err("memory edit has no operations".to_string());
    }
    Ok(ops)
}

fn validate_edit<'a>(
    ops: &'a [MemoryOp],
    visible: &[MemEntry],
) -> Result<Vec<(usize, &'a MemoryOp)>, String> {
    // Duplicate seq is rejected before any lookup.
    let mut seen = BTreeMap::new();
    for (i, op) in ops.iter().enumerate() {
        let seq = match op {
            MemoryOp::Drop { seq } | MemoryOp::Replace { seq, .. } => *seq,
        };
        if seen.insert(seq, i).is_some() {
            return Err(format!("duplicate seq {seq} in memory edit"));
        }
    }
    // Latest visible user message cannot be edited.
    let latest_user_seq = visible
        .iter()
        .rev()
        .find(|e| e.kind == "user")
        .map(|e| e.seq);
    // Pair call entries with their result entries in visible order.
    let mut pairs: BTreeMap<i64, i64> = BTreeMap::new();
    let mut pending: Vec<i64> = Vec::new();
    for e in visible {
        if e.kind == "call" {
            pending.push(e.seq);
        } else if matches!(e.kind.as_str(), "observe" | "tool_error" | "denied") {
            if let Some(call_seq) = pending.pop() {
                pairs.insert(call_seq, e.seq);
                pairs.insert(e.seq, call_seq);
            }
        }
    }
    let mut resolved: Vec<(usize, &MemoryOp)> = Vec::with_capacity(ops.len());
    for op in ops {
        let seq = match op {
            MemoryOp::Drop { seq } | MemoryOp::Replace { seq, .. } => *seq,
        };
        if seq <= 0 {
            return Err(
                "cannot edit the goal (the goal is not an editable memory entry)".to_string(),
            );
        }
        let Some(entry) = visible.iter().find(|e| e.seq == seq) else {
            return Err(format!(
                "memory entry seq {seq} does not exist or is hidden"
            ));
        };
        if Some(seq) == latest_user_seq {
            return Err(format!("cannot edit the latest user message (seq {seq})"));
        }
        if entry.kind == "call" {
            match pairs.get(&seq) {
                Some(result_seq) => {
                    let paired_targeted = ops.iter().any(|o| match o {
                        MemoryOp::Drop { seq: s } | MemoryOp::Replace { seq: s, .. } => {
                            *s == *result_seq
                        }
                    });
                    if !paired_targeted {
                        return Err(format!(
                            "tool call seq {seq} and its result seq {result_seq} must be edited together"
                        ));
                    }
                }
                None => {
                    return Err(format!(
                        "tool call seq {seq} and its result must be edited together (no result found)"
                    ));
                }
            }
        } else if matches!(entry.kind.as_str(), "observe" | "tool_error" | "denied") {
            match pairs.get(&seq) {
                Some(call_seq) => {
                    let paired_targeted = ops.iter().any(|o| match o {
                        MemoryOp::Drop { seq: s } | MemoryOp::Replace { seq: s, .. } => {
                            *s == *call_seq
                        }
                    });
                    if !paired_targeted {
                        return Err(format!(
                            "tool result seq {seq} and its call seq {call_seq} must be edited together"
                        ));
                    }
                }
                None => {
                    return Err(format!(
                        "tool result seq {seq} and its call must be edited together (no call found)"
                    ));
                }
            }
        }
        let idx = visible
            .iter()
            .position(|e| e.seq == seq)
            .expect("found above");
        resolved.push((idx, op));
    }
    Ok(resolved)
}

fn pending_context_edit(ctx: &Ctx, v: &Vocab, agent: ConceptId) -> Option<(i64, Option<String>)> {
    if text(&*ctx.graph, agent, v.state).as_deref() != Some(AgentState::Acting.as_str()) {
        return None;
    }
    if text(&*ctx.graph, agent, v.pending_tool).as_deref() != Some("context_edit") {
        return None;
    }
    let request = int(&*ctx.graph, agent, v.pending).filter(|r| *r > 0)?;
    let call_id = text(&*ctx.graph, agent, v.pending_call_id).filter(|s| !s.is_empty());
    Some((request, call_id))
}

fn emit_context_edit_result(ctx: &mut Ctx, v: &Vocab, agent: ConceptId, ok: bool, body: String) {
    if let Some((request, call_id)) = pending_context_edit(ctx, v, agent) {
        let mut result_data = vec![
            (v.request, Value::Int(request)),
            (v.text, Value::Text(body)),
            (v.ok, Value::Bool(ok)),
        ];
        if let Some(cid) = call_id {
            result_data.push((v.call_id, Value::Text(cid)));
        }
        ctx.outbox
            .push(domain(v.ev_tool_result, Some(agent), result_data));
    } else if !ok {
        ctx.outbox
            .push(fault(format!("memory edit rejected: {body}")));
    }
}

fn apply_edit_event(ctx: &mut Ctx, v: &Vocab, now: u64, d: &onyx_core::DomainEvent) {
    let Some(agent) = d.subject else {
        ctx.outbox
            .push(fault("memory edit without agent".to_string()));
        return;
    };
    if !ctx.graph.exists(agent) {
        ctx.outbox
            .push(fault(format!("memory edit for unknown agent {}", agent.0)));
        return;
    }
    let ops = match parse_edit_ops(v, &d.data) {
        Ok(ops) => ops,
        Err(err) => {
            emit_context_edit_result(ctx, v, agent, false, err);
            return;
        }
    };
    let visible = ordered_visible(&*ctx.graph, v, agent);
    let resolved = match validate_edit(&ops, &visible) {
        Ok(r) => r,
        Err(err) => {
            emit_context_edit_result(ctx, v, agent, false, err);
            return;
        }
    };
    let prev_rev = int(&*ctx.graph, agent, v.mem_rev).unwrap_or(0);
    let next_rev = prev_rev.saturating_add(1);
    for (idx, op) in &resolved {
        let entry = &visible[*idx];
        match **op {
            MemoryOp::Drop { .. } => {
                ctx.graph.set(entry.id, v.mem_hidden, Value::Bool(true));
                ctx.graph
                    .set(entry.id, v.mem_hidden_rev, Value::Int(next_rev));
            }
            MemoryOp::Replace { seq, ref text } => {
                ctx.graph.set(entry.id, v.mem_hidden, Value::Bool(true));
                ctx.graph
                    .set(entry.id, v.mem_hidden_rev, Value::Int(next_rev));
                let kind = entry.kind.clone();
                let mem = append_agent_memory(&mut *ctx.graph, v, agent, &kind, text, now);
                ctx.graph.set(mem, v.mem_replaces, Value::Int(seq));
                ctx.graph.set(mem, v.mem_added_rev, Value::Int(next_rev));
            }
        }
    }
    ctx.graph.set(agent, v.mem_rev, Value::Int(next_rev));
    emit_context_edit_result(
        ctx,
        v,
        agent,
        true,
        format!(
            "applied {} memory edit(s) at revision {next_rev}",
            resolved.len()
        ),
    );
}

fn apply_revert_event(ctx: &mut Ctx, v: &Vocab, now: u64, d: &onyx_core::DomainEvent) {
    let Some(agent) = d.subject else {
        ctx.outbox
            .push(fault("memory revert without agent".to_string()));
        return;
    };
    if !ctx.graph.exists(agent) {
        ctx.outbox.push(fault(format!(
            "memory revert for unknown agent {}",
            agent.0
        )));
        return;
    }
    let Some(to_rev) = data(d, v.mem_rev).and_then(|val| match val {
        Value::Int(n) => Some(*n),
        _ => None,
    }) else {
        ctx.outbox
            .push(fault("memory revert without to_rev".to_string()));
        return;
    };
    let to_rev = to_rev.max(0);
    let current_rev = int(&*ctx.graph, agent, v.mem_rev).unwrap_or(0);
    if to_rev >= current_rev {
        return;
    }
    for mem in ctx.graph.related(agent, v.rel_memory) {
        let hidden_rev = int(&*ctx.graph, mem, v.mem_hidden_rev).unwrap_or(0);
        if hidden_rev > to_rev {
            ctx.graph.set(mem, v.mem_hidden, Value::Bool(false));
            ctx.graph.set(mem, v.mem_hidden_rev, Value::Int(0));
        }
        let added_rev = int(&*ctx.graph, mem, v.mem_added_rev).unwrap_or(0);
        if added_rev > to_rev {
            ctx.graph.set(mem, v.mem_hidden, Value::Bool(true));
        }
    }
    ctx.graph.set(agent, v.mem_rev, Value::Int(to_rev));
    append_agent_memory(
        &mut *ctx.graph,
        v,
        agent,
        "system",
        &format!("[memory] edit undone: memory reverted to revision {to_rev}."),
        now,
    );
    // If the provider rejected the request built from the edited memory, the
    // agent is still `Thinking` on that stale request. Put it back to `Idle` so
    // the next turn is projected from the reverted memory (plus the note).
    if text(&*ctx.graph, agent, v.state).as_deref() == Some(AgentState::Thinking.as_str()) {
        ctx.graph.set(agent, v.pending, Value::Int(0));
        ctx.graph.set(agent, v.remaining, Value::Int(0));
        ctx.graph.set(
            agent,
            v.state,
            Value::Text(AgentState::Idle.as_str().to_string()),
        );
    }
}

fn apply_meter_report(ctx: &mut Ctx, v: &Vocab, report: &MeterReport) {
    let agent = report.agent;
    if !ctx.graph.exists(agent) || ctx.graph.get(agent, v.state).is_none() {
        return;
    }
    let prev_input = int(&*ctx.graph, agent, v.meter_input).unwrap_or(0);
    let prev_cached = int(&*ctx.graph, agent, v.meter_cached).unwrap_or(0);
    let prev_output = int(&*ctx.graph, agent, v.meter_output).unwrap_or(0);
    let prev_cost = int(&*ctx.graph, agent, v.meter_cost_micros).unwrap_or(0);
    let prev_known = match ctx.graph.get(agent, v.meter_cost_known) {
        Some(Value::Bool(b)) => b,
        _ => true,
    };
    let to_i64 = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    ctx.graph.set(agent, v.meter_reported, Value::Bool(true));
    ctx.graph
        .set(agent, v.meter_ctx, Value::Int(to_i64(report.input_tokens)));
    ctx.graph.set(
        agent,
        v.meter_ctx_total,
        Value::Int(to_i64(
            report.input_tokens.saturating_add(report.output_tokens),
        )),
    );
    ctx.graph.set(
        agent,
        v.meter_input,
        Value::Int(prev_input.saturating_add(to_i64(report.input_tokens))),
    );
    ctx.graph.set(
        agent,
        v.meter_cached,
        Value::Int(prev_cached.saturating_add(to_i64(report.cached_input_tokens))),
    );
    ctx.graph.set(
        agent,
        v.meter_output,
        Value::Int(prev_output.saturating_add(to_i64(report.output_tokens))),
    );
    ctx.graph.set(
        agent,
        v.meter_cost_micros,
        Value::Int(prev_cost.saturating_add(to_i64(report.cost_micros))),
    );
    ctx.graph.set(
        agent,
        v.meter_cost_known,
        Value::Bool(prev_known && report.cost_known),
    );
    ctx.graph.set(
        agent,
        v.meter_elapsed_ms,
        Value::Int(to_i64(report.elapsed_ms)),
    );
}

fn repair_orphans(ctx: &mut Ctx, v: &Vocab, now: u64) {
    let agents = ctx.graph.query(&[v.state]);
    for agent in agents {
        let entries = load_entries(&*ctx.graph, v, agent);
        let mut pending_calls: VecDeque<&MemEntry> = VecDeque::new();
        for e in &entries {
            if e.kind == "call" {
                pending_calls.push_back(e);
            } else if matches!(e.kind.as_str(), "observe" | "tool_error" | "denied") {
                pending_calls.pop_front();
            }
        }
        if pending_calls.is_empty() {
            continue;
        }
        let count = pending_calls.len();
        for orphan in pending_calls {
            let _ = orphan;
            append_agent_memory(
                &mut *ctx.graph,
                v,
                agent,
                "tool_error",
                ORPHAN_TOOL_ERROR,
                now,
            );
        }
        let suffix = if count == 1 { "" } else { "s" };
        append_agent_memory(
            &mut *ctx.graph,
            v,
            agent,
            "system",
            &format!(
                "[recovery] repaired {count} orphan tool call{suffix} after restore: added an error result for each call without a result"
            ),
            now,
        );
        if text(&*ctx.graph, agent, v.state).as_deref() == Some(AgentState::Acting.as_str()) {
            ctx.graph
                .set(agent, v.pending_tool, Value::Text(String::new()));
            ctx.graph
                .set(agent, v.pending_args, Value::Text(String::new()));
            ctx.graph
                .set(agent, v.pending_call_id, Value::Text(String::new()));
            ctx.graph.set(agent, v.pending, Value::Int(0));
            ctx.graph.set(agent, v.remaining, Value::Int(0));
            ctx.graph.set(
                agent,
                v.state,
                Value::Text(AgentState::Idle.as_str().to_string()),
            );
        }
    }
}

/// Reads the per-agent memory revision from agent props (for adapters/tests).
pub fn memory_rev_of(view: &crate::policy::AgentView) -> i64 {
    view.props
        .iter()
        .find(|(name, _)| name.ends_with(".mem.rev"))
        .and_then(|(_, val)| match val {
            Value::Int(n) => Some(*n),
            _ => None,
        })
        .unwrap_or(0)
}

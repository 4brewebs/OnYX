//! Vocabulario del dominio de agentes.
//!
//! Los agentes no tienen tipos propios en el core: son conceptos del grafo EAV
//! con estos atributos y relaciones. `Vocab` resuelve los nombres a `Attr` una
//! sola vez por registro (en `OnyxSystem::init`) y es `Copy`.
//!
//! Todos los nombres cuelgan de un prefijo configurable (`AgentConfig::vocab_prefix`).
//! El modelo se extiende sin tocar este módulo: una app añade atributos
//! propios a un agente con `AgentSpec::with_extra`.

use onyx_core::{Attr, AttrRegistry};

use crate::config::DEFAULT_PREFIX;
use crate::operation::OperationLog;
use crate::root::RootSchema;

/// Estado de ejecución de un agente. Vive en el grafo como `Text`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AgentState {
    /// Listo para decidir su siguiente paso.
    Idle,
    /// Espera una decisión externa (la petición está proyectada en el grafo).
    Thinking,
    /// Espera aprobación humana antes de ejecutar una herramienta sensible.
    WaitingApproval,
    /// Espera la resolución determinista de uno o más subagentes hijos.
    WaitingChildren,
    /// Espera el resultado de una herramienta.
    Acting,
    /// Terminó con éxito. Estado terminal.
    Done,
    /// Terminó con error (timeout, presupuesto, fallo explícito). Terminal.
    Failed,
}

impl AgentState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Thinking => "thinking",
            Self::WaitingApproval => "waiting_approval",
            Self::WaitingChildren => "waiting_children",
            Self::Acting => "acting",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "idle" => Self::Idle,
            "thinking" => Self::Thinking,
            "waiting_approval" => Self::WaitingApproval,
            "waiting_children" => Self::WaitingChildren,
            "acting" => Self::Acting,
            "done" => Self::Done,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }
}

/// Atributos, relaciones y claves de eventos ya resueltos contra un registro.
#[derive(Copy, Clone, Debug)]
pub struct Vocab {
    // Propiedades del concepto agente.
    pub name: Attr,
    pub goal: Attr,
    pub state: Attr,
    pub policy: Attr,
    pub steps: Attr,
    pub max_steps: Attr,
    pub pending: Attr,
    pub pending_tool: Attr,
    pub pending_args: Attr,
    pub pending_call_id: Attr,
    pub remaining: Attr,
    pub timeout: Attr,
    pub born: Attr,
    pub result: Attr,
    /// proposal2 D-7: active harness mode (`guided` | `classic` | `free`).
    pub harness: Attr,
    /// A requested harness mode waiting for the current turn boundary.
    pub harness_pending: Attr,
    /// proposal2 D-6: guided phase (`localise` | `repair` | `validate`).
    pub phase: Attr,
    /// Event payload key for `AgentHarnessSet.mode`.
    pub mode: Attr,
    pub mem_count: Attr,
    /// Solo viaja en el evento de spawn: nombres de herramienta separados por coma.
    pub tools_csv: Attr,
    /// Solo viaja en el evento de spawn: herramientas que requieren aprobación humana.
    pub approval_tools_csv: Attr,

    // Relaciones salientes del agente.
    pub rel_tool: Attr,
    pub rel_approval_tool: Attr,
    pub rel_memory: Attr,
    pub rel_parent: Attr,

    // Conceptos herramienta y memoria.
    pub tool_name: Attr,
    pub mem_seq: Attr,
    pub mem_kind: Attr,
    pub mem_text: Attr,
    pub mem_tick: Attr,
    /// proposal1 D-1/D-2: hidden flag (dropped or replaced entry).
    pub mem_hidden: Attr,
    /// Revision at which the entry was hidden by an edit (D-3 undo rule).
    pub mem_hidden_rev: Attr,
    /// Replacement: sequence number of the entry this one replaces.
    pub mem_replaces: Attr,
    /// Revision at which a replacement was added (D-3 undo rule).
    pub mem_added_rev: Attr,
    /// Per-agent memory version (`mem.rev`), incremented per accepted edit.
    pub mem_rev: Attr,
    /// Event payload key naming each `AgentMemoryEdit` op (`drop`/`replace`).
    pub mem_ops: Attr,

    // proposal1 D-4: per-agent meter attributes (not stored in memory).
    pub meter_reported: Attr,
    pub meter_ctx: Attr,
    /// Input + output tokens reported for the last turn (proposal2 D-2).
    pub meter_ctx_total: Attr,
    pub meter_input: Attr,
    pub meter_cached: Attr,
    pub meter_output: Attr,
    pub meter_cost_micros: Attr,
    pub meter_cost_known: Attr,
    pub meter_elapsed_ms: Attr,

    // `DomainEvent::kind`.
    pub ev_spawn: Attr,
    pub ev_spawned: Attr,
    pub ev_rejected: Attr,
    pub ev_tool_call: Attr,
    pub ev_tool_result: Attr,
    pub ev_approval_requested: Attr,
    pub ev_approval_denied: Attr,
    pub ev_finished: Attr,
    pub ev_failed: Attr,
    /// Asks the spawner to create the execution root ([`crate::begin_event`]).
    pub ev_begin: Attr,
    /// Root created; `subject` is the root concept.
    pub ev_begun: Attr,
    /// Begin refused; `reason` carries [`crate::RootError::reason`].
    pub ev_begin_rejected: Attr,
    /// proposal1 D-1: `AgentMemoryEdit { agent, ops }` domain event.
    pub ev_memory_edit: Attr,
    /// proposal1 D-3: `AgentMemoryRevert { agent, to_rev }` domain event.
    pub ev_memory_revert: Attr,
    /// proposal2 D-7: `AgentHarnessSet { agent, mode }` domain event.
    pub ev_harness_set: Attr,

    // Claves de `DomainEvent::data`.
    pub request: Attr,
    pub call_id: Attr,
    pub tool: Attr,
    pub args: Attr,
    pub text: Attr,
    pub reason: Attr,
    /// `Bool` en `ev.tool_result`: `false` si la herramienta falló.
    pub ok: Attr,
    /// Independent tool-operation schema under the same vocabulary prefix.
    pub operations: OperationLog,
    /// Execution root and agent identity under fixed names, not under the prefix.
    pub root: RootSchema,
}

impl Vocab {
    /// Con el prefijo por defecto (`agent`).
    pub fn resolve(attrs: &mut dyn AttrRegistry) -> Self {
        Self::resolve_with(attrs, DEFAULT_PREFIX)
    }

    /// Registra (o recupera) todos los nombres bajo `prefix`. Idempotente.
    pub fn resolve_with(attrs: &mut dyn AttrRegistry, prefix: &str) -> Self {
        let mut a = |name: &str| attrs.attr(&format!("{prefix}.{name}"));
        Self {
            name: a("name"),
            goal: a("goal"),
            state: a("state"),
            policy: a("policy"),
            steps: a("steps"),
            max_steps: a("max_steps"),
            pending: a("pending"),
            pending_tool: a("pending_tool"),
            pending_args: a("pending_args"),
            pending_call_id: a("pending_call_id"),
            remaining: a("remaining"),
            timeout: a("timeout"),
            born: a("born"),
            result: a("result"),
            harness: a("harness"),
            harness_pending: a("harness_pending"),
            phase: a("phase"),
            mode: a("mode"),
            mem_count: a("mem_count"),
            tools_csv: a("tools_csv"),
            approval_tools_csv: a("approval_tools_csv"),

            rel_tool: a("has_tool"),
            rel_approval_tool: a("requires_approval"),
            rel_memory: a("has_memory"),
            rel_parent: a("parent"),

            tool_name: a("tool.name"),
            mem_seq: a("mem.seq"),
            mem_kind: a("mem.kind"),
            mem_text: a("mem.text"),
            mem_tick: a("mem.tick"),
            mem_hidden: a("mem.hidden"),
            mem_hidden_rev: a("mem.hidden_rev"),
            mem_replaces: a("mem.replaces"),
            mem_added_rev: a("mem.added_rev"),
            mem_rev: a("mem.rev"),
            mem_ops: a("mem.ops"),

            meter_reported: a("meter.reported"),
            meter_ctx: a("meter.ctx"),
            meter_ctx_total: a("meter.ctx_total"),
            meter_input: a("meter.input"),
            meter_cached: a("meter.cached"),
            meter_output: a("meter.output"),
            meter_cost_micros: a("meter.cost_micros"),
            meter_cost_known: a("meter.cost_known"),
            meter_elapsed_ms: a("meter.elapsed_ms"),

            ev_spawn: a("ev.spawn"),
            ev_spawned: a("ev.spawned"),
            ev_rejected: a("ev.spawn_rejected"),
            ev_tool_call: a("ev.tool_call"),
            ev_tool_result: a("ev.tool_result"),
            ev_approval_requested: a("ev.approval_requested"),
            ev_approval_denied: a("ev.approval_denied"),
            ev_finished: a("ev.finished"),
            ev_failed: a("ev.failed"),
            ev_begin: a("ev.begin_execution"),
            ev_begun: a("ev.execution_begun"),
            ev_begin_rejected: a("ev.execution_rejected"),
            ev_memory_edit: a("ev.memory_edit"),
            ev_memory_revert: a("ev.memory_revert"),
            ev_harness_set: a("ev.harness_set"),

            request: a("request"),
            call_id: a("call_id"),
            tool: a("tool"),
            args: a("args"),
            text: a("text"),
            reason: a("reason"),
            ok: a("ok"),
            operations: OperationLog::resolve_with(attrs, prefix),
            root: RootSchema::resolve(attrs),
        }
    }

    /// Atributos que gestiona este vocabulario: los del agente, los de
    /// herramientas y memoria (un agente no puede hacerse pasar por ellas),
    /// los diez campos de operación de su prefijo y los ocho atributos fijos de
    /// raíz e identidad (`onyx.agents.*`). Se ignoran al copiar extras en las
    /// dos vías de spawn; no bloquea otros prefijos ni las escrituras directas
    /// de `Graph`.
    pub fn is_reserved(&self, attr: Attr) -> bool {
        [
            self.name,
            self.goal,
            self.state,
            self.policy,
            self.steps,
            self.max_steps,
            self.pending,
            self.pending_tool,
            self.pending_args,
            self.pending_call_id,
            self.remaining,
            self.timeout,
            self.born,
            self.result,
            self.mem_count,
            self.tools_csv,
            self.approval_tools_csv,
            self.tool_name,
            self.mem_seq,
            self.mem_kind,
            self.mem_text,
            self.mem_tick,
            self.mem_hidden,
            self.mem_hidden_rev,
            self.mem_replaces,
            self.mem_added_rev,
            self.mem_rev,
            self.mem_ops,
            self.meter_reported,
            self.meter_ctx,
            self.meter_ctx_total,
            self.meter_input,
            self.meter_cached,
            self.meter_output,
            self.meter_cost_micros,
            self.meter_cost_known,
            self.meter_elapsed_ms,
        ]
        .contains(&attr)
            || self.operations.is_reserved(attr)
            || self.root.is_reserved(attr)
    }
}

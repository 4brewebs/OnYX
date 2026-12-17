//! Agent harness soul for OnYX.
//!
//! This is an implementation of the core ports, specialized for building
//! deterministic multi-agent applications.
//!
//! It depends only on `onyx-core`. Where a piece of `onyx-soul` fits (loader,
//! registry, bus, supervisor), this crate keeps its own copy instead of
//! depending on it, so souls stay decoupled. It adds the peculiarities that
//! agent harnesses need:
//!
//! - Tick-indexed snapshots (rewind to any tick)
//! - Agent-oriented graph helpers (spawn, relate tools/memory)
//! - External deciders with record/replay (`RecordingBridge` / `ReplayBridge`)
//! - A headless monitor (`HeadlessDriver` / `HeadlessHandle`) that survives `wrapping`
//! - `AgentHost`, which mounts the tick loop so an app does not wire core itself
//! - Deterministic in-brain tools (`ToolSystem` / `ToolExecutor`)
//! - Systems that only speak `OnyxEvent`
//! - An explicit execution root and restorable agent births ([`root`]); they
//!   do not enable external effects
//!
//! The application decides stages, systems, tools, and policies.
//! This soul closes the framework so the app can be written against it.

pub mod bridge;
pub mod bus;
pub mod config;
pub mod driver;
pub mod graph;
pub mod harness;
pub mod headless;
pub mod host;
pub mod loader;
pub mod memory;
pub mod meter;
pub mod operation;
pub mod policy;
pub mod registry;
pub mod reply;
pub mod root;
pub mod runtime;
pub mod snapshot;
pub mod spawner;
pub mod spec;
pub mod subagent;
pub mod supervisor;
pub mod tools;
pub mod vocab;

mod util;

pub use bridge::{
    Logged, LoggedCommand, LoggedMeter, RecordingBridge, ReplayBridge, Responder, Transcript,
    pending_approvals, pending_requests, pending_tool_calls,
};
pub use bus::AgentBus;
pub use config::{AgentConfig, DEFAULT_PREFIX};
pub use driver::{AgentDriver, AgentRequest};
pub use graph::{AgentGraph, append_agent_memory, continue_agent};
pub use harness::{
    FREE_ALLOWED_TOOL, GUIDED_VERIFY_TOOL, GuidedPhase, HarnessMode, LOCALISE_ALLOWED_TOOLS,
    allowed_tools_in_phase, apply_harness_set, apply_pending_harness_set, harness_event_mode,
    harness_mode_of, harness_set_event, off_harness_error, off_phase_error, pending_harness_of,
    phase_of, schedule_harness_set, tool_allowed_in_phase,
};
pub use headless::{HeadlessDriver, HeadlessHandle};
pub use host::{AgentHost, Fingerprint, HostBuilder, MemStore};
pub use loader::RustLoader;
pub use memory::{
    AgentMemorySystem, MEMORY_NAME, MemoryOp, ORPHAN_TOOL_ERROR, memory_edit_event,
    memory_revert_event, projected_memory,
};
pub use meter::{METER_SOURCE, MeterReport};
pub use operation::{
    ExecutionId, OperationError, OperationKey, OperationLog, OperationState, ToolDescriptor,
    ToolOperation, ToolOutcome,
};
pub use policy::{
    AgentView, ApprovalPolicy, Decision, DefaultMemory, MemoryEntry, MemoryPolicy, NeverApprove,
    PendingApproval, ScriptedPolicy, UniformTool,
};
pub use registry::{InMemorySystemRegistry, SystemFactory};
pub use reply::{REPLY_SOURCE, Reply, Verb};
pub use root::{
    AgentBirth, AgentIdentity, ExecutionConfig, ExecutionRoot, ROOT_NAMESPACE, RootError,
    RootSchema, begin_event, execution_root,
};
pub use runtime::{AgentRuntime, RUNTIME_NAME};
pub use snapshot::AgentSnapshotStore;
pub use spawner::{AgentSpawner, SPAWNER_NAME};
pub use spec::{AgentSpec, Policy, spawn_event};
pub use subagent::{SPAWN_AGENT_TOOL, SUBAGENT_NAME, SubagentSystem};
pub use supervisor::Supervisor;
pub use tools::{TOOLS_NAME, ToolCall, ToolCtx, ToolExecutor, ToolSystem};
pub use vocab::{AgentState, Vocab};

// Contratos de core que una aplicación necesita, reexportados para que la app
// dependa solo de este soul y no declare `onyx-core` en su `Cargo.toml`.
// Incluye los traits de los puertos (`EventBus`, `PlatformDriver`, `Graph`...):
// sin ellos la app no podría llamar a sus métodos.
// Los módulos `bus`, `driver` y `graph` de core no se reexportan con ese
// nombre porque este soul tiene los suyos; sus tipos sí van en la raíz.
pub use onyx_core::{
    Attr, AttrOnly, AttrRegistry, BlueprintLoader, ConceptId, Ctx, DetRng, DomainEvent, EntitySpec,
    EventBus, Graph, GraphView, IngressEvent, Key, KeyCode, Mods, OnyxError, OnyxEvent, OnyxSystem,
    PlatformDriver, ReadOnly, SnapshotStore, StageBlueprint, SurfaceBinding, SurfaceId,
    SystemEvent, SystemRegistry, SystemSpec, SystemState, Value,
};
pub use onyx_core::{detrng, event, surface, system, tick};

/// Lee la configuración de `spec.params` con [`AgentConfig::from_params`].
pub fn make_spawner(spec: &SystemSpec) -> Result<Box<dyn OnyxSystem>, OnyxError> {
    let config = AgentConfig::from_params(&spec.params)?;
    Ok(Box::new(AgentSpawner::new(config)))
}

/// Lee la misma configuración que el spawner para compartir prefijo.
pub fn make_runtime(spec: &SystemSpec) -> Result<Box<dyn OnyxSystem>, OnyxError> {
    let config = AgentConfig::from_params(&spec.params)?;
    Ok(Box::new(AgentRuntime::new(config)))
}

type Factory = fn(&SystemSpec) -> Result<Box<dyn OnyxSystem>, OnyxError>;

/// Fábricas para el loader. No incluye [`ToolSystem`]: sin ejecutores no
/// tiene efecto, y las herramientas las aporta la app.
pub const FACTORIES: [(&str, Factory); 3] = [
    (SPAWNER_NAME, make_spawner),
    (MEMORY_NAME, memory::make_memory),
    (RUNTIME_NAME, make_runtime),
];

/// Stage base con spawner y runtime, en ese orden, y la configuración por
/// defecto. La aplicación lo amplía o lo sustituye.
pub fn stage(name: &str) -> StageBlueprint {
    stage_with(name, &AgentConfig::default())
}

/// Como [`stage`], con `config` en los params de ambos sistemas para que
/// compartan prefijo y límites.
pub fn stage_with(name: &str, config: &AgentConfig) -> StageBlueprint {
    let spec = |kind: &str| SystemSpec {
        kind: kind.to_string(),
        params: config.to_params(),
        persistent: true,
    };
    StageBlueprint {
        name: name.to_string(),
        systems: vec![spec(SPAWNER_NAME), spec(MEMORY_NAME), spec(RUNTIME_NAME)],
        entities: Vec::new(),
    }
}

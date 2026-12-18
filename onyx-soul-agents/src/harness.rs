//! Guided harness phases and runtime harness switching (proposal2 D-6/D-7).
//!
//! The active mode lives on each agent as the graph attribute `harness`
//! (`guided` | `classic` | `free`) and is changed only through an
//! `AgentHarnessSet` domain event. The phase (`localise` | `repair` |
//! `validate`) also lives on the agent and survives both switches away from
//! `guided` and snapshots.

use onyx_core::{Attr, ConceptId, Graph, GraphView, OnyxEvent, Value};

use crate::util::{domain, text};
use crate::vocab::{AgentState, Vocab};

/// Internal pending-tool sentinel used by the runtime to ask the external
/// workspace bridge to run `[verify]` during the guided validate phase.
pub const GUIDED_VERIFY_TOOL: &str = "__guided_verify__";
/// The only tool the free harness may dispatch (enforced in the soul runtime).
pub const FREE_ALLOWED_TOOL: &str = "shell_exec";

/// Harness modes selectable by profile key or `/harness <mode>`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum HarnessMode {
    Guided,
    #[default]
    Classic,
    Free,
}

impl HarnessMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "guided" => Some(Self::Guided),
            "classic" => Some(Self::Classic),
            "free" => Some(Self::Free),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Guided => "guided",
            Self::Classic => "classic",
            Self::Free => "free",
        }
    }
}

/// Fixed phases of the guided harness.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GuidedPhase {
    Localise,
    Repair,
    Validate,
}

impl GuidedPhase {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "localise" => Some(Self::Localise),
            "repair" => Some(Self::Repair),
            "validate" => Some(Self::Validate),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Localise => "localise",
            Self::Repair => "repair",
            Self::Validate => "validate",
        }
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Localise => Some(Self::Repair),
            Self::Repair => Some(Self::Validate),
            Self::Validate => None,
        }
    }
}

/// Read-only inspection tools allowed during `localise`. Repair allows the
/// full tool set; validate is driven by the runtime verify step.
pub const LOCALISE_ALLOWED_TOOLS: &[&str] = &[
    "fs_read",
    "fs_list",
    "code_search",
    "glob_files",
    "git_status",
    "git_diff",
    "load_skill",
    "plan_update",
    "context_edit",
    "scent_outline",
    "scent_impact",
    "scent_references",
    "timeline_info",
    "subagent_status",
];

pub fn tool_allowed_in_phase(phase: GuidedPhase, tool: &str) -> bool {
    match phase {
        GuidedPhase::Localise => LOCALISE_ALLOWED_TOOLS.contains(&tool),
        GuidedPhase::Repair => true,
        GuidedPhase::Validate => false,
    }
}

pub fn allowed_tools_in_phase(phase: GuidedPhase) -> &'static [&'static str] {
    match phase {
        GuidedPhase::Localise => LOCALISE_ALLOWED_TOOLS,
        GuidedPhase::Repair | GuidedPhase::Validate => &[],
    }
}

/// One-line rejection naming the phase and allowed tools (proposal2 D-6).
pub fn off_phase_error(phase: GuidedPhase, tool: &str) -> String {
    let allowed = allowed_tools_in_phase(phase);
    let list = if allowed.is_empty() {
        "none".to_string()
    } else {
        allowed.join(", ")
    };
    let single_line = format!(
        "error: phase {} does not allow {}; allowed: {}",
        phase.as_str(),
        tool,
        list
    );
    single_line
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

/// Error correctivo (una línea) si la tool no está permitida por el harness/fase,
/// o `None` si puede despacharse. `Classic` permite todo; `Guided` aplica la
/// restricción de fase; `Free` solo permite [`FREE_ALLOWED_TOOL`].
pub fn off_harness_error(
    mode: HarnessMode,
    phase: Option<GuidedPhase>,
    tool: &str,
) -> Option<String> {
    match mode {
        HarnessMode::Classic => None,
        HarnessMode::Guided => {
            let phase = phase.unwrap_or(GuidedPhase::Localise);
            (!tool_allowed_in_phase(phase, tool)).then(|| off_phase_error(phase, tool))
        }
        HarnessMode::Free => (tool != FREE_ALLOWED_TOOL).then(|| {
            format!("error: free harness does not allow {tool}; allowed: {FREE_ALLOWED_TOOL}")
        }),
    }
}

/// Reads the requested-but-not-yet-applied harness mode, if any.
pub fn pending_harness_of<G: GraphView + ?Sized>(
    graph: &G,
    v: &Vocab,
    agent: ConceptId,
) -> Option<HarnessMode> {
    text(graph, agent, v.harness_pending).and_then(|raw| HarnessMode::parse(&raw))
}

/// Requests a harness change at the next safe turn boundary: applies immediately
/// only when the agent is Idle (or terminal) with no request/tool in flight;
/// otherwise stores the mode in `harness_pending` for the runtime to apply when
/// the current turn completes. This keeps in-flight replies/tool results under
/// the previous harness mode.
pub fn schedule_harness_set(graph: &mut dyn Graph, v: &Vocab, agent: ConceptId, mode: HarnessMode) {
    let state = text(graph, agent, v.state).and_then(|s| AgentState::parse(&s));
    if matches!(
        state,
        Some(AgentState::Idle | AgentState::Done | AgentState::Failed)
    ) {
        apply_harness_set(graph, v, agent, mode);
        graph.set(agent, v.harness_pending, Value::Text(String::new()));
    } else {
        graph.set(
            agent,
            v.harness_pending,
            Value::Text(mode.as_str().to_string()),
        );
    }
}

/// Applies a pending harness switch at a turn boundary and clears it.
pub fn apply_pending_harness_set(graph: &mut dyn Graph, v: &Vocab, agent: ConceptId) {
    if let Some(mode) = pending_harness_of(graph, v, agent) {
        apply_harness_set(graph, v, agent, mode);
        graph.set(agent, v.harness_pending, Value::Text(String::new()));
    }
}

pub fn harness_mode_of<G: GraphView + ?Sized>(
    graph: &G,
    v: &Vocab,
    agent: ConceptId,
) -> HarnessMode {
    text(graph, agent, v.harness)
        .and_then(|raw| HarnessMode::parse(&raw))
        .unwrap_or(HarnessMode::Classic)
}

pub fn phase_of<G: GraphView + ?Sized>(
    graph: &G,
    v: &Vocab,
    agent: ConceptId,
) -> Option<GuidedPhase> {
    text(graph, agent, v.phase).and_then(|raw| GuidedPhase::parse(&raw))
}

/// Applies an `AgentHarnessSet` payload to the graph. Entering `guided` without
/// a stored phase starts at `localise`; an existing phase is preserved (so
/// returning to guided resumes `repair`/`validate`). Leaving guided keeps the
/// phase attribute intact.
pub fn apply_harness_set(graph: &mut dyn Graph, v: &Vocab, agent: ConceptId, mode: HarnessMode) {
    graph.set(agent, v.harness, Value::Text(mode.as_str().to_string()));
    if mode == HarnessMode::Guided && phase_of(graph, v, agent).is_none() {
        graph.set(
            agent,
            v.phase,
            Value::Text(GuidedPhase::Localise.as_str().to_string()),
        );
    }
}

/// Builds the `AgentHarnessSet { agent, mode }` domain event.
pub fn harness_set_event(v: &Vocab, agent: ConceptId, mode: HarnessMode) -> OnyxEvent {
    domain(
        v.ev_harness_set,
        Some(agent),
        vec![(v.mode, Value::Text(mode.as_str().to_string()))],
    )
}

/// Extracts the mode from an `AgentHarnessSet` event's data slots.
pub fn harness_event_mode(v: &Vocab, data_items: &[(Attr, Value)]) -> Option<HarnessMode> {
    for (key, value) in data_items {
        if *key == v.mode || *key == v.harness || *key == v.text {
            if let Value::Text(raw) = value {
                if let Some(mode) = HarnessMode::parse(raw) {
                    return Some(mode);
                }
            }
        }
    }
    None
}

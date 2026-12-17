//! proposal1 soul-agents tests: context edits, validation, rollback and orphan repair.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use onyx_soul_agents::{
    AgentConfig, AgentGraph, AgentHost, AgentMemorySystem, AgentSpec, AgentState, AttrOnly,
    ConceptId, Ctx, DetRng, Graph, GraphView, HeadlessDriver, MemoryOp, ORPHAN_TOOL_ERROR,
    OnyxError, OnyxEvent, OnyxSystem, Reply, SnapshotStore, SystemEvent, ToolCall, ToolCtx,
    ToolExecutor, Value, Vocab, append_agent_memory, memory_edit_event, memory_revert_event,
    pending_requests, projected_memory,
};

fn run_memory_tick(
    sys: &mut AgentMemorySystem,
    g: &mut AgentGraph,
    n: u64,
    events: Vec<OnyxEvent>,
) -> Vec<OnyxEvent> {
    let mut inbox = vec![OnyxEvent::System(SystemEvent::Tick { n })];
    inbox.extend(events);
    let mut outbox = Vec::new();
    let mut rng = DetRng::from_seed_and_tick(1, n);
    sys.run(&mut Ctx {
        graph: g,
        inbox: &inbox,
        outbox: &mut outbox,
        rng: &mut rng,
    });
    outbox
}

fn setup_memory() -> (AgentGraph, Vocab, AgentMemorySystem, ConceptId) {
    let mut g = AgentGraph::new();
    let mut sys = AgentMemorySystem::new(AgentConfig::default());
    sys.init(&mut AttrOnly(&mut g)).unwrap();
    let v = Vocab::resolve(&mut g);
    let agent = g.spawn_agent(&v, "a", "goal");
    append_agent_memory(&mut g, &v, agent, "say", "one", 1); // seq 1
    append_agent_memory(&mut g, &v, agent, "user", "question", 1); // seq 2 (latest user)
    append_agent_memory(&mut g, &v, agent, "call", "echo hi", 1); // seq 3
    append_agent_memory(&mut g, &v, agent, "observe", "out", 1); // seq 4
    append_agent_memory(&mut g, &v, agent, "say", "keep", 1); // seq 5
    (g, v, sys, agent)
}

fn faults(out: &[OnyxEvent]) -> String {
    out.iter()
        .filter_map(|e| match e {
            OnyxEvent::System(SystemEvent::Fault(m)) => Some(m.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_of(g: &AgentGraph, v: &Vocab, agent: ConceptId, seq: i64) -> Option<String> {
    g.related(agent, v.rel_memory).into_iter().find_map(|m| {
        let s = match g.get(m, v.mem_seq) {
            Some(Value::Int(n)) => n,
            _ => return None,
        };
        (s == seq).then(|| match g.get(m, v.mem_text) {
            Some(Value::Text(t)) => t,
            _ => String::new(),
        })
    })
}

#[test]
fn drop_hides_entries_and_keeps_them_in_graph() {
    let (mut g, v, mut sys, agent) = setup_memory();
    // Drop call 3 and its result 4 together.
    let out = run_memory_tick(
        &mut sys,
        &mut g,
        2,
        vec![memory_edit_event(
            &v,
            agent,
            &[MemoryOp::Drop { seq: 3 }, MemoryOp::Drop { seq: 4 }],
        )],
    );
    assert!(faults(&out).is_empty(), "{}", faults(&out));
    let mem = projected_memory(&g, &v, agent);
    assert!(
        !mem.iter().any(|(_, t)| t == "echo hi" || t == "out"),
        "{mem:?}"
    );
    assert_eq!(mem.len(), 3, "{mem:?}");
    // The graph still holds the hidden entries with their original text.
    assert_eq!(text_of(&g, &v, agent, 3).as_deref(), Some("echo hi"));
    assert_eq!(text_of(&g, &v, agent, 4).as_deref(), Some("out"));
    let hidden = g
        .related(agent, v.rel_memory)
        .into_iter()
        .filter(|m| g.get(*m, v.mem_hidden) == Some(Value::Bool(true)))
        .count();
    assert_eq!(hidden, 2);
    assert_eq!(g.get(agent, v.mem_rev), Some(Value::Int(1)));
}

#[test]
fn replace_puts_new_text_in_place_and_keeps_original() {
    let (mut g, v, mut sys, agent) = setup_memory();
    let out = run_memory_tick(
        &mut sys,
        &mut g,
        2,
        vec![memory_edit_event(
            &v,
            agent,
            &[MemoryOp::Replace {
                seq: 1,
                text: "ONE".to_string(),
            }],
        )],
    );
    assert!(faults(&out).is_empty(), "{}", faults(&out));
    let mem = projected_memory(&g, &v, agent);
    assert_eq!(mem[0], ("say".to_string(), "ONE".to_string()), "{mem:?}");
    // Original entry 1 stays in the graph with text `one`, hidden.
    assert_eq!(text_of(&g, &v, agent, 1).as_deref(), Some("one"));
    let entries = g.related(agent, v.rel_memory);
    let orig = entries
        .iter()
        .copied()
        .find(|m| g.get(*m, v.mem_seq) == Some(Value::Int(1)))
        .unwrap();
    assert_eq!(g.get(orig, v.mem_hidden), Some(Value::Bool(true)));
    assert_eq!(g.get(orig, v.mem_hidden_rev), Some(Value::Int(1)));
    let replacement = entries
        .iter()
        .copied()
        .find(|m| g.get(*m, v.mem_replaces) == Some(Value::Int(1)))
        .unwrap();
    assert_eq!(
        g.get(replacement, v.mem_text),
        Some(Value::Text("ONE".to_string()))
    );
    assert_eq!(g.get(replacement, v.mem_added_rev), Some(Value::Int(1)));
}

#[test]
fn invalid_edits_are_rejected_whole_and_leave_graph_byte_identical() {
    let cases: Vec<(Vec<MemoryOp>, &str)> = vec![
        (vec![MemoryOp::Drop { seq: 99 }], "does not exist"),
        (vec![MemoryOp::Drop { seq: 0 }], "goal"),
        (vec![MemoryOp::Drop { seq: 2 }], "latest user"),
        (
            vec![
                MemoryOp::Drop { seq: 1 },
                MemoryOp::Replace {
                    seq: 1,
                    text: "dup".to_string(),
                },
            ],
            "duplicate",
        ),
        (vec![MemoryOp::Drop { seq: 4 }], "must be edited together"),
        (vec![MemoryOp::Drop { seq: 3 }], "must be edited together"),
    ];
    for (ops, needle) in cases {
        let (mut g, v, mut sys, agent) = setup_memory();
        let before = g.export();
        let out = run_memory_tick(
            &mut sys,
            &mut g,
            2,
            vec![memory_edit_event(&v, agent, &ops)],
        );
        assert_eq!(g.export(), before, "ops {ops:?} mutated the graph");
        let msg = faults(&out);
        assert!(
            msg.contains(needle),
            "ops {ops:?}: expected `{needle}` in `{msg}`"
        );
    }
}

#[test]
fn revert_unhides_and_hides_replacements_and_adds_note() {
    let (mut g, v, mut sys, agent) = setup_memory();
    run_memory_tick(
        &mut sys,
        &mut g,
        2,
        vec![memory_edit_event(
            &v,
            agent,
            &[MemoryOp::Replace {
                seq: 1,
                text: "ONE".to_string(),
            }],
        )],
    );
    assert_eq!(g.get(agent, v.mem_rev), Some(Value::Int(1)));
    let out = run_memory_tick(&mut sys, &mut g, 3, vec![memory_revert_event(&v, agent, 0)]);
    assert!(faults(&out).is_empty(), "{}", faults(&out));
    assert_eq!(g.get(agent, v.mem_rev), Some(Value::Int(0)));
    let mem = projected_memory(&g, &v, agent);
    assert_eq!(mem[0], ("say".to_string(), "one".to_string()), "{mem:?}");
    assert!(
        !mem.iter().any(|(_, t)| t == "ONE"),
        "replacement must be hidden: {mem:?}"
    );
    // Both entries remain in the graph, and a note says the edit was undone.
    assert!(text_of(&g, &v, agent, 1).as_deref() == Some("one"));
    let entries = g.related(agent, v.rel_memory);
    let replacement = entries
        .iter()
        .copied()
        .find(|m| g.get(*m, v.mem_replaces) == Some(Value::Int(1)))
        .unwrap();
    assert_eq!(g.get(replacement, v.mem_hidden), Some(Value::Bool(true)));
    assert_ne!(g.get(replacement, v.mem_hidden_rev), Some(Value::Int(1)));
    assert!(
        mem.iter()
            .any(|(k, t)| k == "system" && t.contains("undone") && t.contains("revision 0")),
        "{mem:?}"
    );
}

// --- save / restore / continue -------------------------------------------------

#[derive(Clone, Default)]
struct SharedStore(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl SnapshotStore for SharedStore {
    fn save(&mut self, key: &str, bytes: &[u8]) -> Result<(), OnyxError> {
        self.0
            .lock()
            .unwrap()
            .insert(key.to_string(), bytes.to_vec());
        Ok(())
    }
    fn load(&self, key: &str) -> Result<Vec<u8>, OnyxError> {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or(OnyxError::Missing)
    }
}

struct Echo;
impl ToolExecutor for Echo {
    fn name(&self) -> &str {
        "echo"
    }
    fn call(&mut self, call: &ToolCall, _ctx: &mut ToolCtx) -> Result<String, String> {
        Ok(call.args.clone())
    }
}

fn host_with_store(seed: u64, store: SharedStore, with_echo: bool) -> AgentHost {
    let mut builder = AgentHost::builder(seed).store(Box::new(store));
    if with_echo {
        builder = builder.tool(Box::new(Echo));
    }
    builder.build().unwrap()
}

fn spawn_external(host: &mut AgentHost, tools: &[&str]) -> ConceptId {
    host.spawn(
        &AgentSpec::new("agent", "goal")
            .with_tools(tools.iter().copied())
            .with_max_steps(20)
            .with_timeout_ticks(30),
    );
    host.step(&mut HeadlessDriver::new());
    host.agents()[0]
}

fn inject_reply(host: &mut AgentHost, reply: Reply) {
    host.push(reply.to_event());
    host.step(&mut HeadlessDriver::new());
}

#[test]
fn save_restore_and_continue_with_applied_edit_matches_uninterrupted() {
    let store = SharedStore::default();
    let mut base = host_with_store(1, store.clone(), true);
    let agent = spawn_external(&mut base, &["echo"]);
    // Request 1: call echo (memory seq1 = call).
    inject_reply(&mut base, Reply::call_structured(agent, 1, "echo", "hi"));
    // ToolSystem emits tool_result on the next tick; runtime applies it next.
    base.step(&mut HeadlessDriver::new());
    base.step(&mut HeadlessDriver::new());
    // Request 3 is now pending (`Thinking`).
    assert_eq!(base.agent_state(agent), Some(AgentState::Thinking));
    let req = pending_requests(base.graph(), &base.vocab())[0].request;
    assert_eq!(req, 2);
    inject_reply(&mut base, Reply::say(agent, req, "hello"));
    let req = pending_requests(base.graph(), &base.vocab())[0].request;
    assert_eq!(req, 3);

    // Apply an edit (drop call seq1 and result seq2) while the request is pending.
    let vocab = base.vocab();
    base.push(memory_edit_event(
        &vocab,
        agent,
        &[MemoryOp::Drop { seq: 1 }, MemoryOp::Drop { seq: 2 }],
    ));
    base.step(&mut HeadlessDriver::new());
    let edited_view = pending_requests(base.graph(), &vocab)[0].clone();
    assert!(
        !edited_view
            .memory
            .iter()
            .any(|(_, t)| t == r#"echo {"raw":"hi"}"# || t == "hi"),
        "{:?}",
        edited_view.memory
    );

    // Save the edited state.
    base.request_snapshot("cut");
    base.step(&mut HeadlessDriver::new());
    let saved_ticks = base.ticks();

    // Restore on a fresh host and continue both with the same reply.
    let mut restored = host_with_store(1, store.clone(), true);
    restored.request_restore("cut");
    restored.step(&mut HeadlessDriver::new());
    restored.set_tick(saved_ticks);
    assert_eq!(
        pending_requests(restored.graph(), &restored.vocab())[0].memory,
        edited_view.memory
    );

    inject_reply(&mut base, Reply::say(agent, req, "after"));
    inject_reply(&mut restored, Reply::say(agent, req, "after"));
    let base_req = pending_requests(base.graph(), &vocab)[0].clone();
    let restored_req = pending_requests(restored.graph(), &restored.vocab())[0].clone();
    assert_eq!(restored_req.memory, base_req.memory);
    assert_eq!(
        restored_req.memory.last(),
        Some(&("say".to_string(), "after".to_string()))
    );
    assert_eq!(restored.fingerprint(), base.fingerprint());
}

#[test]
fn orphan_tool_call_is_repaired_after_restore() {
    let store = SharedStore::default();
    let mut base = host_with_store(1, store.clone(), false);
    let agent = spawn_external(&mut base, &["ghost"]);
    inject_reply(&mut base, Reply::call_structured(agent, 1, "ghost", "x"));
    assert_eq!(base.agent_state(agent), Some(AgentState::Acting));
    // Snapshot between call and result (no executor emitted a result).
    base.request_snapshot("orphan");
    base.step(&mut HeadlessDriver::new());

    let mut restored = host_with_store(1, store.clone(), false);
    restored.request_restore("orphan");
    restored.step(&mut HeadlessDriver::new());
    let vocab = restored.vocab();
    // First tick after restore repairs the orphan before the next request.
    restored.step(&mut HeadlessDriver::new());
    let view = pending_requests(restored.graph(), &vocab)
        .into_iter()
        .next()
        .expect("next request pending");
    assert!(
        view.memory
            .iter()
            .any(|(k, t)| k == "tool_error" && t == ORPHAN_TOOL_ERROR),
        "{:?}",
        view.memory
    );
    let notes: Vec<&String> = view
        .memory
        .iter()
        .filter(|(k, t)| k == "system" && t.contains("repaired 1 orphan tool call"))
        .map(|(_, t)| t)
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", view.memory);
}

#[test]
fn restore_without_orphans_adds_no_repair_note() {
    let store = SharedStore::default();
    let mut base = host_with_store(1, store.clone(), true);
    let agent = spawn_external(&mut base, &["echo"]);
    inject_reply(&mut base, Reply::call_structured(agent, 1, "echo", "ok"));
    base.step(&mut HeadlessDriver::new());
    base.step(&mut HeadlessDriver::new());
    assert_eq!(base.agent_state(agent), Some(AgentState::Thinking));
    let memory_before = base.view(agent).memory;
    base.request_snapshot("clean");
    base.step(&mut HeadlessDriver::new());

    let mut restored = host_with_store(1, store.clone(), true);
    restored.request_restore("clean");
    restored.step(&mut HeadlessDriver::new());
    let vocab = restored.vocab();
    restored.step(&mut HeadlessDriver::new());
    let mem = projected_memory(restored.graph(), &vocab, agent);
    assert_eq!(mem, memory_before);
    assert!(
        !mem.iter()
            .any(|(_, t)| t == ORPHAN_TOOL_ERROR || t.contains("[recovery]")),
        "{mem:?}"
    );
}

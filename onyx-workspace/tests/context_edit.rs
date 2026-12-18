//! proposal1 context_edit tool end-to-end through WorkspaceToolBridge + soul-agents.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use onyx_soul_agents::{
    AgentHost, AgentSpec, GraphView, RecordingBridge, ReplayBridge, Reply, Value, pending_requests,
};
use onyx_workspace::{WorkspacePolicy, WorkspaceToolBridge, WorkspaceTools};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "onyx_ctx_edit_{tag}_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn spec() -> AgentSpec {
    AgentSpec::new("a", "goal")
        .with_tools(["context_edit"])
        .with_max_steps(20)
        .with_timeout_ticks(30)
}

#[test]
fn context_edit_replaces_entry_and_replays_identically() {
    let dir = temp_dir("replace");
    let policy = WorkspacePolicy::new(&dir).unwrap();
    let mut host = AgentHost::builder(1).build().unwrap();
    host.spawn(&spec());
    let ws_bridge = WorkspaceToolBridge::new(host.vocab(), WorkspaceTools::new(policy.clone()));
    let mut driver =
        RecordingBridge::new(
            host.vocab(),
            |req: &onyx_soul_agents::AgentView| match req.request {
                1 => Some(Reply::say(req.agent, req.request, "hello")),
                2 => Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "context_edit",
                    r#"{"ops":[{"op":"replace","seq":1,"text":"edited"}]}"#,
                )),
                _ => Some(Reply::done(req.agent, req.request, "ok")),
            },
        )
        .wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 64));
    let agent = host.agents()[0];
    let mem = host.view(agent).memory;
    assert_eq!(mem[0], ("say".to_string(), "edited".to_string()), "{mem:?}");
    assert!(
        mem.iter()
            .any(|(k, t)| k == "observe" && t.contains("applied 1 memory edit(s) at revision 1")),
        "{mem:?}"
    );
    // Original entry stays in the graph with original text, hidden.
    let vocab = host.vocab();
    let original = host
        .graph()
        .related(agent, vocab.rel_memory)
        .into_iter()
        .find(|m| host.graph().get(*m, vocab.mem_seq) == Some(Value::Int(1)))
        .unwrap();
    assert_eq!(
        host.graph().get(original, vocab.mem_text),
        Some(Value::Text("hello".to_string()))
    );
    assert_eq!(
        host.graph().get(original, vocab.mem_hidden),
        Some(Value::Bool(true))
    );
    assert_eq!(host.graph().get(agent, vocab.mem_rev), Some(Value::Int(1)));

    // Replay from the recorded transcript reproduces the same graph (the edit is
    // re-proposed by the replayed tool call and applied by the memory system).
    let transcript = driver.transcript().clone();
    let mut replay_host = AgentHost::builder(1).build().unwrap();
    replay_host.spawn(&spec());
    let replay_bridge = WorkspaceToolBridge::new(replay_host.vocab(), WorkspaceTools::new(policy));
    let mut replay = ReplayBridge::new(transcript).wrapping(replay_bridge);
    assert!(replay_host.run_until_settled(&mut replay, 64));
    assert_eq!(replay_host.fingerprint(), host.fingerprint());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn context_edit_rejection_returns_error_and_keeps_memory_unchanged() {
    let dir = temp_dir("reject");
    let policy = WorkspacePolicy::new(&dir).unwrap();
    let mut host = AgentHost::builder(1).build().unwrap();
    host.spawn(&spec());
    let ws_bridge = WorkspaceToolBridge::new(host.vocab(), WorkspaceTools::new(policy));
    let mut driver =
        RecordingBridge::new(
            host.vocab(),
            |req: &onyx_soul_agents::AgentView| match req.request {
                1 => Some(Reply::say(req.agent, req.request, "hello")),
                2 => Some(Reply::call_structured(
                    req.agent,
                    req.request,
                    "context_edit",
                    r#"{"ops":[{"op":"drop","seq":99}]}"#,
                )),
                _ => Some(Reply::done(req.agent, req.request, "ok")),
            },
        )
        .wrapping(ws_bridge);
    assert!(host.run_until_settled(&mut driver, 64));
    let agent = host.agents()[0];
    let mem = host.view(agent).memory;
    assert!(
        mem.iter()
            .any(|(k, t)| k == "tool_error" && t.contains("does not exist")),
        "{mem:?}"
    );
    let vocab = host.vocab();
    let original = host
        .graph()
        .related(agent, vocab.rel_memory)
        .into_iter()
        .find(|m| host.graph().get(*m, vocab.mem_seq) == Some(Value::Int(1)))
        .unwrap();
    assert_eq!(
        host.graph().get(original, vocab.mem_text),
        Some(Value::Text("hello".to_string()))
    );
    assert_ne!(
        host.graph().get(original, vocab.mem_hidden),
        Some(Value::Bool(true))
    );
    assert!(matches!(
        host.graph().get(agent, vocab.mem_rev),
        None | Some(Value::Int(0))
    ));
    // Keep the pending_requests helper referenced for parity with the tool flow.
    assert!(pending_requests(host.graph(), &vocab).is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

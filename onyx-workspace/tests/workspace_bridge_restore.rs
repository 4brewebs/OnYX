//! `WorkspaceToolBridge` y su conjunto `dispatched` tras un restore sobre el MISMO bridge
//! (`FIX-01`: reset en `present()` al cambiar la época del host, `bridge.rs`).
//!
//! Contrato: las respuestas en vuelo no forman parte del snapshot
//! (`AgentHost::request_restore`). Tras el restore, el contador `request` del agente se
//! rebobina; una tool call NUEVA del turno nuevo reutiliza el par `(agent, request)` de una
//! tool call ya ejecutada antes del restore y debe ejecutarse (es un `/rewind` en vivo de
//! `openonyx`, que conserva el mismo bridge).
//!
//! El «modelo» se simula con `HeadlessHandle::push_event`, para no depender del
//! `dispatched` de `RecordingBridge` (FIX-31). Solo API pública.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use onyx_soul_agents::{
    AgentConfig, AgentHost, AgentSpec, AgentState, HeadlessHandle, OnyxError, Reply, SnapshotStore,
};
use onyx_workspace::{WorkspacePolicy, WorkspaceToolBridge, WorkspaceTools};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "onyx_wsb_{prefix}_{}_{n}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct Store(Rc<RefCell<BTreeMap<String, Vec<u8>>>>);

impl SnapshotStore for Store {
    fn save(&mut self, key: &str, bytes: &[u8]) -> Result<(), OnyxError> {
        self.0.borrow_mut().insert(key.into(), bytes.to_vec());
        Ok(())
    }
    fn load(&self, key: &str) -> Result<Vec<u8>, OnyxError> {
        self.0.borrow().get(key).cloned().ok_or(OnyxError::Missing)
    }
}

fn new_host(store: Store) -> AgentHost {
    let mut host = AgentHost::builder(11)
        .config(AgentConfig::default())
        .store(Box::new(store))
        .build()
        .unwrap();
    host.spawn(
        &AgentSpec::new("writer", "write a.txt")
            .with_tools(WorkspaceTools::all_tool_names().iter().copied())
            .with_max_steps(10)
            .with_timeout_ticks(10_000),
    );
    host
}

fn bridge(root: &Path, host: &AgentHost, model: &HeadlessHandle) -> WorkspaceToolBridge {
    let tools = WorkspaceTools::new(WorkspacePolicy::new(root).unwrap());
    // `FIX-01`: igual que `chat`/`serve` en `open-onyx`, el bridge recibe la época
    // del host; al cambiar tras un restore, `present()` limpia `dispatched` y
    // `handled_approvals` para que la tool call nueva reutilice `(agent, request)`.
    WorkspaceToolBridge::new(host.vocab(), tools)
        .with_restore_epoch(host.restore_epoch_handle())
        .wrapping(model.driver())
}

fn step_until_thinking(host: &mut AgentHost, drv: &mut WorkspaceToolBridge, max: usize) -> bool {
    for _ in 0..max {
        if let Some(&agent) = host.agents().first() {
            if host.agent_state(agent) == Some(AgentState::Thinking) {
                return true;
            }
        }
        host.step(drv);
    }
    false
}

fn write_call(agent: onyx_soul_agents::ConceptId, request: u64, content: &str) -> Reply {
    Reply::call_structured(
        agent,
        request,
        "fs_write",
        format!(r#"{{"path":"a.txt","content":"{content}"}}"#),
    )
}

/// Primera sesión: snapshot «cut» antes de la tool call; `fs_write a.txt = one` en la
/// petición 1; observe; `done` en la petición 2.
fn first_session(
    root: &Path,
    store: &Store,
    model: &HeadlessHandle,
) -> (AgentHost, WorkspaceToolBridge) {
    let mut host = new_host(store.clone());
    let mut drv = bridge(root, &host, model);
    host.request_snapshot("cut");
    host.step(&mut drv);
    assert!(store.0.borrow().contains_key("cut"));
    assert!(step_until_thinking(&mut host, &mut drv, 20));
    let agent = host.agents()[0];

    model.push_event(write_call(agent, 1, "one").to_event());
    host.step(&mut drv);
    host.step(&mut drv);
    assert!(step_until_thinking(&mut host, &mut drv, 20));
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "one");

    model.push_event(Reply::done(agent, 2, "ok").to_event());
    host.step(&mut drv);
    assert_eq!(host.agent_state(agent), Some(AgentState::Done));
    (host, drv)
}

/// Turno nuevo tras el restore: la tool call `fs_write a.txt = two` vuelve a ser la
/// petición 1. Devuelve si el agente recibió el resultado (volvió a `Thinking`).
fn second_turn(
    host: &mut AgentHost,
    drv: &mut WorkspaceToolBridge,
    model: &HeadlessHandle,
) -> bool {
    let agent = host.agents()[0];
    host.request_restore("cut");
    host.step(drv);
    assert_ne!(host.agent_state(agent), Some(AgentState::Done));
    assert!(step_until_thinking(host, drv, 20));
    model.push_event(write_call(agent, 1, "two").to_event());
    host.step(drv);
    host.step(drv);
    step_until_thinking(host, drv, 20)
}

/// Control: con un bridge NUEVO tras el restore, la tool call del turno nuevo se ejecuta.
#[test]
fn restore_with_fresh_bridge_executes_new_tool_call() {
    let ws = TempDir::new("fresh");
    let store = Store::default();
    let model = HeadlessHandle::new();
    let (mut host, old) = first_session(ws.path(), &store, &model);
    drop(old);
    let mut fresh = bridge(ws.path(), &host, &model);
    assert!(second_turn(&mut host, &mut fresh, &model));
    assert_eq!(fs::read_to_string(ws.path().join("a.txt")).unwrap(), "two");
}

/// Rewind en vivo: mismo `WorkspaceToolBridge` cableado con la época del host
/// (contrato FIX-01). La tool call nueva `(agent, 1)` debe ejecutarse y su
/// resultado llegar al agente.
#[test]
fn restore_with_same_bridge_executes_new_tool_call() {
    let ws = TempDir::new("same");
    let store = Store::default();
    let model = HeadlessHandle::new();
    let (mut host, mut drv) = first_session(ws.path(), &store, &model);
    let got_result = second_turn(&mut host, &mut drv, &model);
    assert_eq!(
        fs::read_to_string(ws.path().join("a.txt")).unwrap(),
        "two",
        "the new fs_write after restore must run"
    );
    assert!(got_result, "the agent must receive the tool result");
}

/// Paridad con `RecordingBridge` (`FIX-01`): incluso si el caller construye
/// `WorkspaceToolBridge` sin `with_restore_epoch`, la poda de `dispatched` en
/// `present()` evita que las claves de la línea anterior bloqueen el turno nuevo.
#[test]
fn restore_with_same_bridge_without_epoch_executes_new_tool_call() {
    let ws = TempDir::new("same_no_epoch");
    let store = Store::default();
    let model = HeadlessHandle::new();
    let mut host = new_host(store.clone());
    let tools = WorkspaceTools::new(WorkspacePolicy::new(ws.path()).unwrap());
    let mut drv = WorkspaceToolBridge::new(host.vocab(), tools).wrapping(model.driver());

    host.request_snapshot("cut");
    host.step(&mut drv);
    assert!(store.0.borrow().contains_key("cut"));
    assert!(step_until_thinking(&mut host, &mut drv, 20));
    let agent = host.agents()[0];

    model.push_event(write_call(agent, 1, "one").to_event());
    host.step(&mut drv);
    host.step(&mut drv);
    assert!(step_until_thinking(&mut host, &mut drv, 20));
    assert_eq!(fs::read_to_string(ws.path().join("a.txt")).unwrap(), "one");

    model.push_event(Reply::done(agent, 2, "ok").to_event());
    host.step(&mut drv);
    assert_eq!(host.agent_state(agent), Some(AgentState::Done));

    let got_result = second_turn(&mut host, &mut drv, &model);
    assert_eq!(
        fs::read_to_string(ws.path().join("a.txt")).unwrap(),
        "two",
        "the new fs_write after restore must run even without restore_epoch"
    );
    assert!(got_result, "the agent must receive the tool result");
}

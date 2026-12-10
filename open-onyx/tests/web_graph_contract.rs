//! Black-box contract tests for `/api/v1/graph/events` (`harden-graph-sse-stream`: R-G6..R-G8, R-G10).

mod common;
mod common_web;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use common::{FINISH_STOP, FakeOpenAi, Step, delta, json_string};
use common_web::{ServeGuard, ServeOpts, build_request};

fn step_text(msg: &str) -> Step {
    Step::Sse {
        events: vec![delta(msg), FINISH_STOP.to_string()],
        done: true,
    }
}

fn step_tool(name: &str, args: serde_json::Value) -> Step {
    let chunk = serde_json::json!({
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "function": {
                        "name": name,
                        "arguments": args.to_string()
                    }
                }]
            },
            "finish_reason": null
        }]
    })
    .to_string();
    let finish = serde_json::json!({
        "choices": [{
            "index": 0,
            "delta": {},
            "finish_reason": "tool_calls"
        }]
    })
    .to_string();
    Step::Sse {
        events: vec![chunk, finish],
        done: true,
    }
}

fn post_cmd(srv: &ServeGuard, cmd: &str) {
    let body = format!("{{\"command\":{}}}", json_string(cmd));
    let r = srv.post(
        "/api/v1/command",
        &[
            ("Authorization", &srv.bearer()),
            ("Sec-Fetch-Site", "same-origin"),
        ],
        &body,
    );
    assert_eq!(r.status, 200, "command `{cmd}` failed: {}", r.text());
}

fn open_graph_sse(srv: &ServeGuard, auth: (&str, &str)) -> (TcpStream, String, Vec<u8>) {
    let mut s = srv.connect();
    s.write_all(build_request("GET", "/api/v1/graph/events", &[auth], None).as_bytes())
        .unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(10);
    while common_web::find(&buf, b"\r\n\r\n").is_none() && Instant::now() < deadline {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    let split = common_web::find(&buf, b"\r\n\r\n").expect("graph SSE response headers");
    let head = String::from_utf8_lossy(&buf[..split]).into_owned();
    let rest = buf[split + 4..].to_vec();
    (s, head, rest)
}

fn next_sse_frame(s: &mut TcpStream, pending: &mut Vec<u8>, limit: Duration) -> Option<String> {
    let deadline = Instant::now() + limit;
    s.set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();
    let mut chunk = [0u8; 8192];
    loop {
        if let Some(i) = common_web::find(pending, b"\n\n") {
            let frame = String::from_utf8_lossy(&pending[..i]).into_owned();
            pending.drain(..i + 2);
            return Some(frame);
        }
        if Instant::now() >= deadline {
            return None;
        }
        match s.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
            Err(_) => {}
        }
    }
}

fn frame_event_name(frame: &str) -> Option<&str> {
    frame
        .lines()
        .find_map(|l| l.strip_prefix("event: ").map(str::trim))
}

fn frame_data(frame: &str) -> Option<&str> {
    frame.lines().find_map(|l| l.strip_prefix("data: "))
}

#[test]
fn graph_sse_sends_retry_3000_first() {
    let srv = ServeGuard::start("graph_retry");
    let bearer = srv.bearer();
    let (mut s, head, mut pending) = open_graph_sse(&srv, ("Authorization", &bearer));
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(
        head.to_ascii_lowercase()
            .contains("content-type: text/event-stream"),
        "{head}"
    );

    let first = next_sse_frame(&mut s, &mut pending, Duration::from_secs(5))
        .expect("expected initial retry frame");
    assert_eq!(first.trim(), "retry: 3000");

    // Next frames must not repeat `retry:`.
    let second = next_sse_frame(&mut s, &mut pending, Duration::from_secs(5))
        .expect("expected initial milestones frame");
    assert!(!second.contains("retry:"), "{second}");
    assert_eq!(frame_event_name(&second), Some("milestones"), "{second}");
}

#[test]
fn graph_sse_429_has_json_body_and_retry_after_header() {
    let srv = ServeGuard::start("graph_429");
    let bearer = srv.bearer();
    let mut held = Vec::new();
    for i in 0..4 {
        let (s, head, _pending) = open_graph_sse(&srv, ("Authorization", &bearer));
        assert!(
            head.starts_with("HTTP/1.1 200 OK"),
            "subscriber #{i} failed: {head}"
        );
        held.push(s);
    }

    let fifth = srv.get("/api/v1/graph/events", &[("Authorization", &bearer)]);
    assert_eq!(fifth.status, 429, "{}", fifth.text());
    assert_eq!(fifth.header("retry-after"), Some("3"));
    assert_eq!(
        fifth.header("content-type"),
        Some("application/json; charset=utf-8")
    );
    let body = fifth.json();
    assert_eq!(body["error"], "too_many_subscribers");
    assert_eq!(body["retry_after"], 3);
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|m| !m.trim().is_empty()),
        "{body}"
    );
    drop(held);
}

#[test]
fn graph_sse_sends_milestones_on_connect_and_on_change() {
    let llm = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "note.txt", "content": "hi\n" }),
        ),
        step_text("done"),
    ]);
    let base_url = llm.base_url();

    let srv = ServeGuard::start_with(
        "graph_ms_change",
        ServeOpts {
            api_base: Some(&base_url),
            extra_args: &[
                "--snapshot-dir",
                "snaps",
                "--snapshot-every",
                "1",
                "--auto-approve",
                "--sandbox",
                "off",
            ],
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();

    let (mut s, head, mut pending) = open_graph_sse(&srv, ("Authorization", &bearer));
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");

    // 1. retry: 3000
    let f0 = next_sse_frame(&mut s, &mut pending, Duration::from_secs(5)).expect("retry");
    assert_eq!(f0.trim(), "retry: 3000");

    // 2. Initial `event: milestones` matches GET /api/v1/graph/milestones.
    let f1 = next_sse_frame(&mut s, &mut pending, Duration::from_secs(5)).expect("milestones");
    assert_eq!(frame_event_name(&f1), Some("milestones"), "{f1}");
    let init_data = frame_data(&f1).expect("milestones data");
    let http_ms = srv.get("/api/v1/graph/milestones", &[("Authorization", &bearer)]);
    assert_eq!(http_ms.status, 200);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(init_data).unwrap(),
        http_ms.json()
    );
    let initial_count = http_ms.json()["milestones"].as_array().unwrap().len();

    // 3. Submit a goal that writes a file and triggers new milestones.
    post_cmd(&srv, "write note.txt");

    // 4. Wait for an updated `event: milestones` with strictly more milestones.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut updated_count = initial_count;
    while Instant::now() < deadline {
        let Some(frame) = next_sse_frame(&mut s, &mut pending, Duration::from_secs(2)) else {
            continue;
        };
        if frame_event_name(&frame) == Some("milestones") {
            let payload: serde_json::Value =
                serde_json::from_str(frame_data(&frame).unwrap()).unwrap();
            let count = payload["milestones"].as_array().unwrap().len();
            if count > initial_count {
                updated_count = count;
                break;
            }
        }
    }
    assert!(
        updated_count > initial_count,
        "expected updated milestones event (initial={initial_count}, got={updated_count})"
    );
}

#[test]
fn graph_sse_skips_identical_frames() {
    let srv = ServeGuard::start("graph_dedup");
    let bearer = srv.bearer();
    let (mut s, head, mut pending) = open_graph_sse(&srv, ("Authorization", &bearer));
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");

    // Drain initial retry + milestones + first topology frame, then ensure no duplicate
    // byte-identical topology frame arrives while the session is idle at the same tick.
    let mut seen_topologies: Vec<String> = Vec::new();
    let deadline = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < deadline {
        if let Some(frame) = next_sse_frame(&mut s, &mut pending, Duration::from_millis(200)) {
            if frame_event_name(&frame) == Some("topology") {
                let data = frame_data(&frame).unwrap_or("").to_string();
                if let Some(prev) = seen_topologies.last() {
                    assert_ne!(
                        prev, &data,
                        "received duplicate byte-identical topology frame on SSE stream"
                    );
                }
                seen_topologies.push(data);
            }
        }
    }
    assert!(
        !seen_topologies.is_empty(),
        "expected at least one initial topology frame on connect"
    );
}

#[test]
fn graph_stream_event_names_are_topology_ping_milestones_only() {
    let llm = FakeOpenAi::start(vec![
        step_tool(
            "fs_write",
            serde_json::json!({ "path": "allowlist.txt", "content": "ok\n" }),
        ),
        step_text("all set"),
    ]);
    let base_url = llm.base_url();

    let srv = ServeGuard::start_with(
        "graph_allowlist",
        ServeOpts {
            api_base: Some(&base_url),
            extra_args: &[
                "--snapshot-dir",
                "snaps",
                "--snapshot-every",
                "1",
                "--auto-approve",
                "--sandbox",
                "off",
            ],
            ..ServeOpts::default()
        },
    );
    let bearer = srv.bearer();
    let (mut s, head, mut pending) = open_graph_sse(&srv, ("Authorization", &bearer));
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");

    post_cmd(&srv, "write allowlist.txt");

    let mut seen_topology = false;
    let mut seen_milestones = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let Some(frame) = next_sse_frame(&mut s, &mut pending, Duration::from_millis(500)) else {
            if seen_topology && seen_milestones {
                break;
            }
            continue;
        };
        if let Some(ev) = frame_event_name(&frame) {
            assert!(
                matches!(ev, "topology" | "ping" | "milestones"),
                "disallowed graph SSE event name `{ev}` in frame:\n{frame}"
            );
            if ev == "topology" {
                seen_topology = true;
            }
            if ev == "milestones" {
                seen_milestones = true;
            }
        }
    }
    assert!(seen_topology, "expected at least one topology event");
    assert!(seen_milestones, "expected at least one milestones event");
}

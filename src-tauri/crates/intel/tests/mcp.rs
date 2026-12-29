//! The MCP surface: nothing before approval, only what was granted, and no host's identity or raw data ever.

use serde_json::{json, Value};
use sshvault_intel::history::History;
use sshvault_intel::mcp::{Note, Permission, Reply, Sessions, View, CALLS_PER_MINUTE, MAX_SESSIONS, OPENS_PER_MINUTE, TOOLS};
use sshvault_intel::rules::{Counts, HostFacts, Reading};
use sshvault_intel::settings::Shared;
use uuid::Uuid;

const NOW: u64 = 1_800_000_000_000;
const ALL: [Permission; 7] = [Permission::Hosts, Permission::Health, Permission::Metrics, Permission::Containers, Permission::Services, Permission::Topology, Permission::Snapshots];

struct World {
    hosts: Vec<(Uuid, HostFacts)>,
    history: History,
    jumps: Vec<(Uuid, Uuid)>,
}

impl World {
    fn new() -> Self {
        let facts = |disk: f64| HostFacts {
            reading: Reading::Ok,
            cpu_pct: Some(42.3),
            disk_pct: Some(disk),
            containers: Some(Counts { total: 3, running: 2, failing: 1, restarting: 0 }),
            age_secs: 120,
            ..HostFacts::default()
        };
        let hosts: Vec<_> = (0..3).map(|_| (Uuid::new_v4(), facts(97.0))).collect();
        let mut history = History::default();
        history.push(hosts[0].0, NOW - 7_200_000, facts(10.0), 7);
        history.push(hosts[0].0, NOW - 60_000, facts(97.0), 7);
        let jumps = vec![(hosts[0].0, hosts[1].0), (hosts[1].0, hosts[2].0)];
        Self { hosts, history, jumps }
    }

    fn view(&self, figures: bool) -> View<'_> {
        let shared = Shared { cpu: true, memory: true, disk: true, load: true, containers: true, services: true, findings: true };
        View { hosts: &self.hosts, history: Some(&self.history), jumps: &self.jumps, shared, figures }
    }
}

fn parsed(reply: &Reply) -> Value {
    serde_json::from_str(&reply.line).unwrap()
}

fn hello(s: &mut Sessions, w: &World) -> Uuid {
    let id = s.open("claude", NOW).unwrap();
    let line = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Test <script>\u{202e}","version":"1"}}}).to_string();
    let reply = s.handle(id, &line, &w.view(true), NOW);
    assert_eq!(reply.note, Some(Note::Requested));
    assert_eq!(parsed(&reply)["result"]["protocolVersion"], "2025-06-18");
    id
}

fn call(s: &mut Sessions, w: &World, id: Uuid, tool: &str, args: Value, figures: bool) -> Value {
    let line = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool,"arguments":args}}).to_string();
    parsed(&s.handle(id, &line, &w.view(figures), NOW))["result"].clone()
}

fn refusal(result: &Value) -> &str {
    assert_eq!(result["isError"], true, "{result}");
    result["content"][0]["text"].as_str().unwrap()
}

#[test]
fn nothing_answers_before_approval_and_the_client_name_is_cleaned() {
    let (w, mut s) = (World::new(), Sessions::default());
    let id = hello(&mut s, &w);
    for tool in &TOOLS {
        assert!(refusal(&call(&mut s, &w, id, tool.name, json!({}), true)).contains("Waiting for approval"));
    }
    let view = &s.views()[0];
    assert!(!view.approved);
    assert_eq!(view.name, "Test script");
}

#[test]
fn each_tool_needs_its_permissions_and_returns_only_granted_hosts() {
    let w = World::new();
    for tool in &TOOLS {
        let mut s = Sessions::default();
        let id = hello(&mut s, &w);
        let others: Vec<_> = ALL.into_iter().filter(|p| !tool.permissions.contains(p)).collect();
        assert!(s.approve(id, &others, &[w.hosts[0].0], 60, NOW));
        assert!(refusal(&call(&mut s, &w, id, tool.name, json!({}), true)).contains("not given permission"), "{}", tool.name);
    }
    let mut s = Sessions::default();
    let id = hello(&mut s, &w);
    s.approve(id, &ALL, &[w.hosts[0].0, w.hosts[1].0], 60, NOW);
    let list = call(&mut s, &w, id, "list_visible_hosts", json!({}), true);
    assert_eq!(list["structuredContent"]["hosts"].as_array().unwrap().len(), 2);
    // The third host is out of scope, so is the link to it.
    let graph = call(&mut s, &w, id, "get_safe_dependency_graph", json!({}), true);
    assert_eq!(graph["structuredContent"]["edges"].as_array().unwrap().len(), 1);
}

#[test]
fn results_hold_references_and_rounded_figures_only() {
    let (w, mut s) = (World::new(), Sessions::default());
    let id = hello(&mut s, &w);
    s.approve(id, &ALL, &w.hosts.iter().map(|h| h.0).collect::<Vec<_>>(), 60, NOW);
    let first = call(&mut s, &w, id, "list_visible_hosts", json!({}), true)["structuredContent"]["hosts"][0]["host"].clone();
    let mut everything = String::new();
    for tool in &TOOLS {
        let args = if tool.name == "compare_safe_snapshots" { json!({ "host": first, "hours": 1 }) } else { json!({}) };
        let result = call(&mut s, &w, id, tool.name, args, true);
        assert_eq!(result["isError"], false, "{}: {result}", tool.name);
        everything.push_str(&result.to_string());
    }
    for (host, _) in &w.hosts {
        assert!(!everything.contains(&host.to_string()), "a record id leaked");
    }
    assert!(!everything.contains("42.3"));
    let cpu = call(&mut s, &w, id, "get_cpu_summary", json!({ "host": first }), true);
    assert_eq!(cpu["structuredContent"]["hosts"], json!([{ "host": first, "cpu_percent": 40, "age_minutes": 2 }]));
    // The strict profile shares no figures.
    let strict = call(&mut s, &w, id, "get_cpu_summary", json!({ "host": first }), false);
    assert_eq!(strict["structuredContent"]["hosts"], json!([{ "host": first, "age_minutes": 2 }]));
}

#[test]
fn findings_and_figures_follow_the_permissions() {
    let (w, mut s) = (World::new(), Sessions::default());
    let id = hello(&mut s, &w);
    s.approve(id, &[Permission::Health, Permission::Snapshots], &[w.hosts[0].0], 60, NOW);
    let findings = call(&mut s, &w, id, "get_infrastructure_findings", json!({}), true).to_string();
    assert!(findings.contains("disk_full") && !findings.contains("container_unhealthy"), "{findings}");
    let trends = call(&mut s, &w, id, "get_health_trends", json!({ "hours": 24 }), true).to_string();
    assert!(trends.contains("disk_full") && !trends.contains("containers"), "{trends}");
}

#[test]
fn bad_input_is_refused() {
    let (w, mut s) = (World::new(), Sessions::default());
    let id = hello(&mut s, &w);
    s.approve(id, &ALL, &[w.hosts[0].0], 60, NOW);
    for args in [json!({"command": "id"}), json!({"host": "host_00000000"}), json!({"host": 1}), json!({"host": w.hosts[0].0})] {
        assert_eq!(call(&mut s, &w, id, "get_cpu_summary", args.clone(), true)["isError"], true, "{args}");
    }
    assert_eq!(call(&mut s, &w, id, "get_health_trends", json!({"hours": 100000}), true)["isError"], true);
    assert_eq!(call(&mut s, &w, id, "compare_safe_snapshots", json!({}), true)["isError"], true);
    let view = w.view(true);
    let code = |s: &mut Sessions, line: &str| parsed(&s.handle(id, line, &view, NOW))["error"]["code"].clone();
    assert_eq!(code(&mut s, "not json"), -32700);
    assert_eq!(code(&mut s, "[]"), -32600);
    assert_eq!(code(&mut s, &"x".repeat(70_000)), -32600);
    assert_eq!(code(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"resources/read"}"#), -32601);
    assert_eq!(code(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"execute_command"}}"#), -32602);
    assert_eq!(s.handle(id, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &view, NOW).line, "");
}

#[test]
fn sessions_expire_are_revoked_limited_and_capped() {
    let (w, mut s) = (World::new(), Sessions::default());
    let id = hello(&mut s, &w);
    assert!(!s.approve(id, &[], &[w.hosts[0].0], 60, NOW) && !s.approve(id, &ALL, &[], 60, NOW));
    s.approve(id, &ALL, &[w.hosts[0].0], 60, NOW);
    for _ in 0..CALLS_PER_MINUTE {
        assert_eq!(call(&mut s, &w, id, "list_visible_hosts", json!({}), true)["isError"], false);
    }
    assert!(refusal(&call(&mut s, &w, id, "list_visible_hosts", json!({}), true)).contains("Too many"));
    let line = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_visible_hosts"}}).to_string();
    let late = parsed(&s.handle(id, &line, &w.view(true), NOW + 61 * 60_000));
    assert!(refusal(&late["result"]).contains("expired"));
    assert!(s.revoke(id));
    assert_eq!(parsed(&s.handle(id, &line, &w.view(true), NOW))["error"]["code"], -32001);
    for _ in 0..MAX_SESSIONS {
        assert!(s.open("x", NOW).is_some());
    }
    assert!(s.open("x", NOW).is_none());
    // Reconnecting in a loop is limited too.
    let mut s = Sessions::default();
    let opened = (0..100).filter_map(|_| s.open("x", NOW).map(|id| s.revoke(id))).count();
    assert_eq!(opened, OPENS_PER_MINUTE);
}

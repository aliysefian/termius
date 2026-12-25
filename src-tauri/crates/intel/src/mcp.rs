//! What an external MCP client may ask, and what it gets. Read-only tools over facts the app already holds: nothing here
//! connects to a host, runs anything or writes anything. A session does nothing until a person approves it in the app,
//! and then only for the permissions and hosts they chose, until it expires.
//!
//! The client only ever sees [`contract`](crate::contract) types and random host references, under the same privacy
//! profile as AI requests. Its own messages are untrusted: they are parsed here and nothing in them is kept except a
//! sanitised name shown in the approval dialog.

use std::collections::{BTreeSet, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::contract::{SafeContext, SafeHost};
use crate::history::{Change, History};
use crate::identity::{HostRef, IdentityMap};
use crate::rules::{assess, HostFacts, Reading, RuleId};
use crate::settings::Shared;

/// The revision of the protocol this speaks. The older ones listed behave the same for a server with only tools.
pub const PROTOCOL: &str = "2025-11-25";
const ALSO: [&str; 2] = ["2025-06-18", "2025-03-26"];
pub const MAX_LINE: usize = 64 * 1024;
const MAX_RESULT: usize = 256 * 1024;
pub const MAX_SESSIONS: usize = 8;
pub const CALLS_PER_MINUTE: usize = 30;
/// New connections in a minute, so that reconnecting cannot flood the approval list or the audit log.
pub const OPENS_PER_MINUTE: usize = 20;
pub const DEFAULT_MINUTES: u32 = 60;
pub const MAX_MINUTES: u32 = 24 * 60;
const MAX_EVENTS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "hosts:discover")]
    Hosts,
    #[serde(rename = "health:read")]
    Health,
    #[serde(rename = "metrics:read")]
    Metrics,
    #[serde(rename = "containers:read")]
    Containers,
    #[serde(rename = "services:read")]
    Services,
    #[serde(rename = "topology:read")]
    Topology,
    #[serde(rename = "snapshots:read")]
    Snapshots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Args {
    None,
    /// An optional `host`.
    MaybeHost,
    /// An optional `host` and `hours`.
    Trends,
    /// A required `host` and optional `hours`.
    Compare,
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// All of these are needed.
    pub permissions: &'static [Permission],
    args: Args,
    /// The top-level members of the result.
    output: &'static [&'static str],
}

use Permission as P;

/// The whole registry. There is no tool that writes, runs or reads a file.
pub const TOOLS: [Tool; 11] = [
    Tool { name: "list_visible_hosts", description: "Opaque references of the hosts this session may see.", permissions: &[P::Hosts], args: Args::None, output: &["hosts"] },
    Tool { name: "get_host_health", description: "Health status of hosts from their last check, and how old that check is.", permissions: &[P::Health], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_cpu_summary", description: "CPU use and load per CPU, rounded.", permissions: &[P::Metrics], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_memory_summary", description: "Memory and swap use, rounded.", permissions: &[P::Metrics], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_disk_summary", description: "Use of each host's fullest filesystem, rounded.", permissions: &[P::Metrics], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_container_health", description: "Counts of containers by state. No names or images.", permissions: &[P::Containers], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_service_health", description: "Counts of system services by state. No unit names.", permissions: &[P::Services], args: Args::MaybeHost, output: &["hosts"] },
    Tool { name: "get_infrastructure_findings", description: "Problems found by SSHVault's fixed rules.", permissions: &[P::Health], args: Args::MaybeHost, output: &["findings"] },
    Tool { name: "get_health_trends", description: "Changes seen between saved checks. Order does not show cause.", permissions: &[P::Snapshots, P::Health], args: Args::Trends, output: &["events"] },
    Tool { name: "compare_safe_snapshots", description: "One host's newest check beside an earlier one.", permissions: &[P::Snapshots, P::Health], args: Args::Compare, output: &["then", "now"] },
    Tool { name: "get_safe_dependency_graph", description: "Which hosts are reached through which, by saved jump hosts only.", permissions: &[P::Topology], args: Args::None, output: &["edges"] },
];

/// What the app holds at the moment of a call.
pub struct View<'a> {
    pub hosts: &'a [(Uuid, HostFacts)],
    pub history: Option<&'a History>,
    /// (jump host, host reached through it).
    pub jumps: &'a [(Uuid, Uuid)],
    pub shared: Shared,
    /// Whether the privacy profile lets figures go with the statuses.
    pub figures: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// A client introduced itself and is waiting for approval.
    Requested,
    Called(&'static str),
    Refused(&'static str, &'static str),
}

#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    /// One line of JSON, or empty when the protocol has nothing to say.
    pub line: String,
    pub note: Option<Note>,
}

struct Session {
    id: Uuid,
    name: String,
    /// The program that opened the connection, as the operating system names it.
    program: String,
    created_at_ms: u64,
    /// Set by approval.
    grant: Option<Grant>,
    calls: VecDeque<u64>,
    /// Set once the limit has been noted, so a client hammering it writes one audit entry.
    limited: bool,
    identities: IdentityMap,
}

struct Grant {
    permissions: BTreeSet<Permission>,
    hosts: HashSet<Uuid>,
    expires_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub id: Uuid,
    pub name: String,
    pub program: String,
    pub created_at_ms: u64,
    pub approved: bool,
    pub permissions: Vec<Permission>,
    pub hosts: Vec<Uuid>,
    pub expires_at_ms: Option<u64>,
}

/// Open connections, approved or waiting. Held in memory only.
#[derive(Default)]
pub struct Sessions {
    list: Vec<Session>,
    opens: VecDeque<u64>,
}

/// Count one more event, unless `max` happened in the last minute.
fn within(times: &mut VecDeque<u64>, max: usize, now_ms: u64) -> bool {
    while times.front().is_some_and(|t| t + 60_000 <= now_ms) {
        times.pop_front();
    }
    if times.len() >= max {
        return false;
    }
    times.push_back(now_ms);
    true
}

/// Text from the client that will be shown to a person.
fn clean(text: &str) -> String {
    let kept: String = text.chars().filter(|c| c.is_ascii_alphanumeric() || " ._-".contains(*c)).take(64).collect();
    if kept.trim().is_empty() {
        "unnamed".into()
    } else {
        kept.trim().into()
    }
}

impl Sessions {
    /// A new connection. `None` when there are too many.
    pub fn open(&mut self, program: &str, now_ms: u64) -> Option<Uuid> {
        if self.list.len() >= MAX_SESSIONS || !within(&mut self.opens, OPENS_PER_MINUTE, now_ms) {
            return None;
        }
        let id = Uuid::new_v4();
        self.list.push(Session { id, name: String::new(), program: clean(program), created_at_ms: now_ms, grant: None, calls: VecDeque::new(), limited: false, identities: IdentityMap::default() });
        Some(id)
    }

    pub fn approve(&mut self, id: Uuid, permissions: &[Permission], hosts: &[Uuid], minutes: u32, now_ms: u64) -> bool {
        let Some(s) = self.list.iter_mut().find(|s| s.id == id) else { return false };
        if permissions.is_empty() || hosts.is_empty() {
            return false;
        }
        s.grant = Some(Grant {
            permissions: permissions.iter().copied().collect(),
            hosts: hosts.iter().copied().collect(),
            expires_at_ms: now_ms + u64::from(minutes.clamp(1, MAX_MINUTES)) * 60_000,
        });
        true
    }

    /// Forget a session: it can ask for nothing more. Also how a request is denied.
    pub fn revoke(&mut self, id: Uuid) -> bool {
        let before = self.list.len();
        self.list.retain(|s| s.id != id);
        self.list.len() != before
    }

    pub fn revoke_all(&mut self) {
        self.list.clear();
    }

    /// Those that have introduced themselves.
    pub fn views(&self) -> Vec<SessionView> {
        self.list
            .iter()
            .filter(|s| !s.name.is_empty())
            .map(|s| SessionView {
                id: s.id,
                name: s.name.clone(),
                program: s.program.clone(),
                created_at_ms: s.created_at_ms,
                approved: s.grant.is_some(),
                permissions: s.grant.iter().flat_map(|g| g.permissions.iter().copied()).collect(),
                hosts: s.grant.iter().flat_map(|g| g.hosts.iter().copied()).collect(),
                expires_at_ms: s.grant.as_ref().map(|g| g.expires_at_ms),
            })
            .collect()
    }

    /// One line from a client. A session that is gone gets an error for everything.
    pub fn handle(&mut self, id: Uuid, line: &str, view: &View, now_ms: u64) -> Reply {
        if line.len() > MAX_LINE {
            return error(Value::Null, -32600, "message too long");
        }
        let Ok(message) = serde_json::from_str::<Value>(line) else { return error(Value::Null, -32700, "not JSON") };
        let Some(message) = message.as_object() else { return error(Value::Null, -32600, "one request object per line") };
        let method = message.get("method").and_then(Value::as_str);
        // No id: a notification. No method: a response, which nothing here asked for.
        let (Some(request), Some(method)) = (message.get("id").filter(|v| v.is_string() || v.is_number()), method) else {
            return Reply::default();
        };
        let request = request.clone();
        let Some(session) = self.list.iter_mut().find(|s| s.id == id) else {
            return error(request, -32001, "this session was revoked in SSHVault");
        };
        let params = message.get("params").and_then(Value::as_object);
        match method {
            "initialize" => {
                let first = session.name.is_empty();
                session.name = clean(params.and_then(|p| p.get("clientInfo")?.get("name")?.as_str()).unwrap_or_default());
                let asked = params.and_then(|p| p.get("protocolVersion")?.as_str()).unwrap_or_default();
                let version = ALSO.iter().find(|v| **v == asked).copied().unwrap_or(PROTOCOL);
                let mut reply = result(
                    request,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "sshvault", "version": env!("CARGO_PKG_VERSION") },
                        "instructions": "Read-only infrastructure health. A person must approve this session in SSHVault before any tool answers. Hosts appear as random references."
                    }),
                );
                reply.note = first.then_some(Note::Requested);
                reply
            }
            "ping" => result(request, json!({})),
            "tools/list" => result(request, json!({ "tools": TOOLS.iter().map(describe).collect::<Vec<_>>() })),
            "tools/call" => {
                // Every call counts, approved or not, known tool or not.
                if !within(&mut session.calls, CALLS_PER_MINUTE, now_ms) {
                    let mut reply = result(request, json!({ "content": [{ "type": "text", "text": explain("rate_limited") }], "isError": true }));
                    reply.note = (!session.limited).then_some(Note::Refused("any", "rate_limited"));
                    session.limited = true;
                    return reply;
                }
                session.limited = false;
                let name = params.and_then(|p| p.get("name")?.as_str()).unwrap_or_default();
                let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
                    let mut reply = error(request, -32602, "no such tool");
                    reply.note = Some(Note::Refused("unknown", "unknown_tool"));
                    return reply;
                };
                let empty = Map::new();
                let args = match params.and_then(|p| p.get("arguments")) {
                    None | Some(Value::Null) => &empty,
                    Some(Value::Object(a)) => a,
                    Some(_) => return refused(request, tool, "bad_arguments"),
                };
                match call(session, tool, args, view, now_ms) {
                    Ok(value) => {
                        let text = value.to_string();
                        if text.len() > MAX_RESULT {
                            return refused(request, tool, "too_large");
                        }
                        let mut reply = result(request, json!({ "content": [{ "type": "text", "text": text }], "structuredContent": value, "isError": false }));
                        reply.note = Some(Note::Called(tool.name));
                        reply
                    }
                    Err(code) => refused(request, tool, code),
                }
            }
            _ => error(request, -32601, "not supported"),
        }
    }
}

fn line_of(value: Value) -> Reply {
    Reply { line: value.to_string(), note: None }
}

fn result(id: Value, value: Value) -> Reply {
    line_of(json!({ "jsonrpc": "2.0", "id": id, "result": value }))
}

fn error(id: Value, code: i32, message: &str) -> Reply {
    line_of(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
}

fn explain(code: &str) -> &'static str {
    match code {
        "not_approved" => "Waiting for approval. Ask the person to approve this session in SSHVault under Insights, then try again.",
        "expired" => "The approval expired. Reconnect to ask again.",
        "not_permitted" => "This session was not given permission for that tool.",
        "rate_limited" => "Too many calls. Wait a minute.",
        "no_history" => "Health history is switched off in SSHVault.",
        "unknown_host" => "No such host in this session.",
        "bad_arguments" => "The arguments do not match the tool's input schema.",
        "too_large" => "The result is too large. Ask about one host.",
        _ => "Refused.",
    }
}

fn refused(id: Value, tool: &'static Tool, code: &'static str) -> Reply {
    let mut reply = result(id, json!({ "content": [{ "type": "text", "text": explain(code) }], "isError": true }));
    reply.note = Some(Note::Refused(tool.name, code));
    reply
}

fn describe(tool: &Tool) -> Value {
    let host = json!({ "type": "string", "pattern": "^host_[0-9a-f]{8}$" });
    let hours = json!({ "type": "integer", "minimum": 1, "maximum": 720 });
    let (properties, required) = match tool.args {
        Args::None => (json!({}), json!([])),
        Args::MaybeHost => (json!({ "host": host }), json!([])),
        Args::Trends => (json!({ "host": host, "hours": hours }), json!([])),
        Args::Compare => (json!({ "host": host, "hours": hours }), json!(["host"])),
    };
    let output: Map<String, Value> = tool.output.iter().map(|k| (k.to_string(), if tool.args == Args::Compare { json!({ "type": ["object", "null"] }) } else { json!({ "type": "array" }) })).collect();
    json!({
        "name": tool.name,
        "description": tool.description,
        "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
        "outputSchema": { "type": "object", "properties": output, "required": tool.output },
        "annotations": { "readOnlyHint": true, "destructiveHint": false, "openWorldHint": false },
    })
}

fn call(session: &mut Session, tool: &Tool, args: &Map<String, Value>, view: &View, now_ms: u64) -> Result<Value, &'static str> {
    let grant = session.grant.as_ref().ok_or("not_approved")?;
    if now_ms >= grant.expires_at_ms {
        return Err("expired");
    }
    if !tool.permissions.iter().all(|p| grant.permissions.contains(p)) {
        return Err("not_permitted");
    }
    let allowed: &[&str] = match tool.args {
        Args::None => &[],
        Args::MaybeHost => &["host"],
        Args::Trends | Args::Compare => &["host", "hours"],
    };
    if args.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err("bad_arguments");
    }
    let hours = match args.get("hours") {
        None => 24,
        Some(v) => v.as_u64().filter(|h| (1..=720).contains(h)).ok_or("bad_arguments")?,
    };
    // Only hosts in the grant exist, as far as this session can tell.
    let scope: Vec<(Uuid, HostFacts)> = view.hosts.iter().filter(|(id, _)| grant.hosts.contains(id)).copied().collect();
    let refs: Vec<_> = scope.iter().map(|(id, f)| (*id, session.identities.reference(*id), *f)).collect();
    let chosen = match args.get("host") {
        None if tool.args == Args::Compare => return Err("bad_arguments"),
        None => None,
        Some(v) => {
            let text = v.as_str().ok_or("bad_arguments")?;
            Some(refs.iter().find(|(_, r, _)| r.as_str() == text).ok_or("unknown_host")?.0)
        }
    };
    let wanted: Vec<_> = refs.iter().filter(|(id, _, _)| chosen.is_none_or(|c| c == *id)).collect();
    let may = |p| grant.permissions.contains(&p);
    // Figures need their own permission on top of the privacy profile.
    let figures = Shared {
        cpu: view.shared.cpu && may(P::Metrics),
        memory: view.shared.memory && may(P::Metrics),
        disk: view.shared.disk && may(P::Metrics),
        load: view.shared.load && may(P::Metrics),
        containers: view.shared.containers && may(P::Containers),
        services: view.shared.services && may(P::Services),
        findings: false,
    };
    // Findings come with health:read; those about containers and services need those permissions too.
    let findings = Shared {
        containers: view.shared.containers && may(P::Containers),
        services: view.shared.services && may(P::Services),
        findings: view.shared.findings && may(P::Health),
        ..view.shared
    };
    let visible = |rule: RuleId| findings.findings && findings.allows(rule.category());
    let safe = |facts: HostFacts, r: &HostRef, shared: &Shared| SafeContext::build([(r.clone(), facts, assess(&facts))], shared, view.figures);
    let age = |f: &HostFacts| (f.reading != Reading::NotCollected).then_some(f.age_secs / 60);
    // Each tool names the members of a host it returns; nothing else gets through.
    let hosts = |members: &[&str]| -> Value {
        let list: Vec<Value> = wanted
            .iter()
            .map(|(_, r, f)| {
                let context = safe(*f, r, &figures);
                let mut out = pick(context.hosts.first(), members);
                out.insert("host".into(), json!(r));
                out.insert("age_minutes".into(), json!(age(f)));
                Value::Object(out)
            })
            .collect();
        json!({ "hosts": list })
    };

    Ok(match tool.name {
        "list_visible_hosts" => json!({ "hosts": wanted.iter().map(|(_, r, _)| json!({ "host": r })).collect::<Vec<_>>() }),
        "get_host_health" => hosts(&["status"]),
        "get_cpu_summary" => hosts(&["cpu_percent", "load_per_cpu_percent"]),
        "get_memory_summary" => hosts(&["memory_percent", "swap_percent"]),
        "get_disk_summary" => hosts(&["fullest_disk_percent"]),
        "get_container_health" => hosts(&["containers"]),
        "get_service_health" => hosts(&["services"]),
        "get_infrastructure_findings" => json!({ "findings": wanted.iter().flat_map(|(_, r, f)| safe(*f, r, &findings).findings).collect::<Vec<_>>() }),
        "get_health_trends" => {
            let history = view.history.ok_or("no_history")?;
            let since = now_ms.saturating_sub(hours * 3_600_000);
            let events: Vec<Value> = history
                .events(since)
                .into_iter()
                .filter(|e| match e.change {
                    Change::Status { .. } => true,
                    Change::Appeared { rule } | Change::Resolved { rule } => visible(rule),
                    Change::Containers { .. } => figures.containers && view.figures,
                    Change::Services { .. } => figures.services && view.figures,
                })
                .filter_map(|e| {
                    let (_, r, _) = wanted.iter().find(|(id, _, _)| *id == e.host_id)?;
                    Some(json!({ "host": r, "hours_ago": now_ms.saturating_sub(e.at_ms) / 3_600_000, "change": e.change }))
                })
                .take(MAX_EVENTS)
                .collect();
            json!({ "events": events })
        }
        "compare_safe_snapshots" => {
            let history = view.history.ok_or("no_history")?;
            let (host, r, _) = wanted.first().ok_or("unknown_host")?;
            let side = |point: Option<crate::history::Point>| -> Value {
                point.map_or(Value::Null, |p| json!({ "hours_ago": now_ms.saturating_sub(p.at_ms) / 3_600_000, "host": safe(p.facts, r, &figures).hosts.first() }))
            };
            json!({ "then": side(history.at(*host, now_ms.saturating_sub(hours * 3_600_000))), "now": side(history.points(*host).last().copied()) })
        }
        "get_safe_dependency_graph" => {
            let name = |id: &Uuid| refs.iter().find(|(h, _, _)| h == id).map(|(_, r, _)| r);
            json!({ "edges": view.jumps.iter().filter_map(|(a, b)| Some(json!({ "from": name(a)?, "to": name(b)?, "kind": "jump" }))).collect::<Vec<_>>() })
        }
        _ => return Err("unknown_tool"),
    })
}

fn pick(host: Option<&SafeHost>, members: &[&str]) -> Map<String, Value> {
    let all = host.and_then(|h| serde_json::to_value(h).ok()).unwrap_or_default();
    members.iter().filter_map(|m| Some((m.to_string(), all.get(m)?.clone()))).collect()
}

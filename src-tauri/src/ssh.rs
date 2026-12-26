//! SSH terminal engine built on `russh`.
//!
//! One [`SshManager`] lives in app state. Each terminal pane owns exactly one
//! SSH session, keyed by the pane id the frontend generates. The session runs
//! as a tokio task: PTY output flows out through a [`TermSink`], and
//! keystrokes / resizes flow in through an mpsc command channel.
//!
//! This module knows nothing about Tauri, so it can be compiled and exercised
//! on its own; `commands.rs` adapts it to IPC channels and events.

use std::collections::HashMap;
use std::future::Future;
use std::ops::Deref;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::known_hosts::learn_known_hosts_path;
use russh::keys::{
    self, check_known_hosts_path, HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate,
};
use russh::{ChannelMsg, Disconnect};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::models::AuthMethod;
use crate::sudofill::waiting::{self, Waiting};
use crate::sudofill::{Secret, Watch};

const TERM: &str = "xterm-256color";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Signing in, once the connection is up (a key on a hardware token may wait for a touch).
const AUTH_TIMEOUT: Duration = Duration::from_secs(60);
/// Opening the shell channel, asking for a terminal and starting the shell.
const SETUP_TIMEOUT: Duration = Duration::from_secs(30);
const KEEPALIVE: Duration = Duration::from_secs(30);
/// Keystrokes and resizes remembered while a connection is still being made.
const MAX_EARLY_COMMANDS: usize = 1024;
/// Longest jump chain we will follow (a sanity bound against misconfiguration).
pub const MAX_JUMPS: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum SshError {
    #[error("{}", crate::algorithms::explain(.0))]
    Ssh(#[from] russh::Error),

    #[error("key error: {0}")]
    Key(#[from] keys::Error),

    #[error("{}", crate::neterr::connect_text(.addr, .source))]
    Connect {
        addr: String,
        #[source]
        source: std::io::Error,
    },

    #[error("connection to {0} timed out")]
    Timeout(String),

    #[error("authentication failed for {user}@{host} ({method})")]
    AuthFailed {
        user: String,
        host: String,
        method: &'static str,
    },

    #[error("host key for {host} has CHANGED (fingerprint {fingerprint}). Possible man-in-the-middle; the connection was stopped")]
    HostKeyChanged {
        host: String,
        port: u16,
        fingerprint: String,
    },

    #[error("proxy {proxy}: {reason}")]
    Proxy { proxy: String, reason: String },

    #[error("{host} is not a trusted host yet (key {fingerprint}); the connection was stopped")]
    HostKeyUnknown { host: String, fingerprint: String },

    #[error("could not check the host key of {host}: {reason}")]
    HostKeyStore { host: String, reason: String },

    #[error("via jump host {host}: {source}")]
    Jump {
        host: String,
        #[source]
        source: Box<SshError>,
    },

    #[error("jump host {jump} could not reach {addr}: {reason}")]
    JumpUnreachable {
        jump: String,
        addr: String,
        reason: String,
    },

    #[error("port knocking failed: {0}")]
    Knock(String),

    #[error("jump chain is longer than {MAX_JUMPS} hops")]
    JumpChainTooLong,

    #[error("could not use key {path}: {reason}")]
    KeyFile { path: String, reason: String },

    #[error("no ssh-agent available: {0}")]
    NoAgent(String),

    #[error("ssh-agent holds no usable keys")]
    AgentNoKeys,

    /// The agent holds keys but would not sign with any the server could have accepted: a security key nobody
    /// touched, a token that is unplugged, a request that was denied.
    #[error("the ssh-agent would not sign with {keys}. If it is a hardware key, check that it is plugged in and touch it when it blinks")]
    AgentRefused { keys: String },

    #[error("a session for this pane already exists")]
    AlreadyConnected,

    #[error("no session for this pane")]
    NotConnected,

    #[error("session task is gone")]
    Gone,
}

/// Where terminal bytes and lifecycle notices go. Implemented over a Tauri
/// channel in production and over an mpsc in tests.
pub trait TermSink: Send + Sync + 'static {
    fn data(&self, bytes: &[u8]);
    fn status(&self, status: SessionStatus);
}

/// Lifecycle notices for one pane.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionStatus {
    Connecting,
    /// Emitted once per host (target or jump) whose key is seen for the first
    /// time and recorded.
    NewHostKey {
        host: String,
        fingerprint: String,
    },
    Connected,
    /// The remote shell exited or the connection dropped. `code` is the exit
    /// status when the server reported one. `ended` is true when the other end
    /// finished the session itself (the shell exited or the server closed the
    /// channel, with or without a status) and false when the link died under
    /// it, which is the only case worth reconnecting.
    Disconnected {
        code: Option<u32>,
        #[serde(default)]
        ended: bool,
    },
    /// A pinned host key no longer matches. Carries enough for the UI to
    /// offer a deliberate "trust the new key" action.
    HostKeyChanged {
        host: String,
        port: u16,
        fingerprint: String,
    },
    Error {
        message: String,
    },
}

impl SshError {
    /// The changed-host-key error inside this one, looking through jump
    /// wrappers.
    pub fn host_key_changed(&self) -> Option<(&str, u16, &str)> {
        match self {
            SshError::HostKeyChanged {
                host,
                port,
                fingerprint,
                ..
            } => Some((host, *port, fingerprint)),
            SshError::Jump { source, .. } => source.host_key_changed(),
            _ => None,
        }
    }
}

/// Where to connect and how to log in. Shared by terminals, SFTP and
/// port forwarding.
#[derive(Clone)]
pub struct Target {
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub auth: AuthMethod,
    /// Where trusted host keys live and who to ask about new or changed ones.
    pub host_keys: HostKeyPolicy,
    /// Optional bastion to tunnel through (like OpenSSH `ProxyJump`). May
    /// itself have a jump, forming a chain; the outermost hop is dialled
    /// directly.
    pub jump: Option<Box<Target>>,
    /// Let the remote shell use this computer's ssh-agent (`ssh -A`). Only
    /// honoured for the final hop's interactive session.
    pub forward_agent: bool,
    /// Serve forwarded agent requests from this backend (the vault agent)
    /// instead of the system's ssh-agent.
    pub agent_backend: Option<Arc<dyn crate::agent::Backend>>,
    /// Show the host's graphical programs on this computer's X server
    /// (`ssh -X`). Only honoured for the final hop's interactive session.
    pub forward_x11: bool,
    /// How to reach this hop when it's dialled directly (the outermost hop).
    pub proxy: Option<crate::models::ProxySpec>,
    /// Keep-alive interval (OpenSSH `ServerAliveInterval`); default 30 s.
    pub keepalive_secs: Option<u32>,
    /// Also offer older algorithms to this host (see `algorithms`). Off unless the host asks for it.
    pub legacy_algorithms: bool,
    /// Lets the person switch agent forwarding off or on for a time while the session runs, and sees each signature
    /// the remote host asks for. Only meaningful with `forward_agent`; none means forwarding runs as it always has.
    pub agent_gate: Option<Arc<crate::agentgate::AgentGate>>,
    /// Secret for answering a server's one-time-code prompt. None unless the person switched two-factor codes on for
    /// this computer and the credential has a secret; see `totp`.
    pub totp: Option<crate::totp::Totp>,
    /// Port knocking to send right before this hop is dialled from this computer. Not used for a hop reached
    /// through a jump host: the firewall would see the jump host, not this computer.
    pub knock: Option<crate::portknock::Knock>,
    /// Tells the person what the login is waiting for, such as a touch on a security key. None: nothing is said.
    pub notice: Option<crate::sysagent::Notice>,
}

impl Target {
    /// Say what a login is waiting for, for this hop and every jump behind it.
    pub fn set_notice(&mut self, notice: crate::sysagent::Notice) {
        if let Some(j) = self.jump.as_mut() {
            j.set_notice(Arc::clone(&notice));
        }
        self.notice = Some(notice);
    }

    /// Report knock progress for this hop and every jump behind it (the hops that are knocked, and the ones
    /// skipped with a notice).
    pub fn set_knock_notify(&mut self, notify: crate::portknock::KnockNotify) {
        if let Some(k) = self.knock.as_mut() {
            k.notify = Some(Arc::clone(&notify));
        }
        if let Some(j) = self.jump.as_mut() {
            j.set_knock_notify(notify);
        }
    }
}

/// A host key recorded for the first time during a connection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LearnedKey {
    pub host: String,
    pub fingerprint: String,
}

/// What is known about one hop of a connection (a jump host, or the final host), for showing the route.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HopInfo {
    /// `host` or `host:port`, as the rest of the app names it.
    pub label: String,
    pub host: String,
    pub port: u16,
    /// SHA-256 fingerprint and algorithm of the host key it presented.
    pub fingerprint: Option<String>,
    pub algorithm: Option<String>,
    /// Time to dial (through the hop before it, if any), exchange keys and log in.
    pub connect_ms: u64,
    /// Unix seconds when the hop was ready.
    pub connected_at: u64,
}

/// The round trip to each hop, measured now. `None` where a hop did not answer in time.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HopRtt {
    /// This computer to the hop, through every hop before it.
    pub total_ms: Option<u64>,
    /// The part this hop's own link adds: `total_ms` minus the previous hop's, never below zero. For the first hop
    /// it is the whole round trip. `None` if either end of the link did not answer.
    pub segment_ms: Option<u64>,
}

/// What a command run on the host wrote and how it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// The exit status, if the server reported one.
    pub code: Option<u32>,
    /// More was written than `max_output` allows; the rest was dropped.
    pub truncated: bool,
}

/// A live, authenticated connection plus any jump-host connections it is
/// tunnelled through. Derefs to the final hop's russh handle.
pub struct Client {
    handle: Handle<ClientHandler>,
    /// Outermost first. Must outlive `handle`, which rides on their channels.
    jumps: Vec<(String, Handle<ClientHandler>)>,
    /// X11 forwarding state when requested, or why it couldn't be set up.
    x11: Option<Result<Arc<crate::x11::X11Setup>, String>>,
    /// Shared with the final hop's handler; see `ClientHandler::agent_requested`. Jump hops never request.
    agent_requested: Arc<std::sync::atomic::AtomicBool>,
    /// One per hop: the jump hosts outermost first, then the final host.
    hops: Vec<HopInfo>,
}

impl Deref for Client {
    type Target = Handle<ClientHandler>;
    fn deref(&self) -> &Self::Target {
        &self.handle
    }
}

impl Client {
    /// True if the final hop or any jump in front of it has gone away.
    pub fn is_closed(&self) -> bool {
        self.handle.is_closed() || self.jumps.iter().any(|(_, j)| j.is_closed())
    }

    /// Names of the jump hosts, outermost first.
    pub fn jump_hosts(&self) -> Vec<String> {
        self.jumps.iter().map(|(h, _)| h.clone()).collect()
    }

    /// Run one command on the host on a channel of its own, feeding it `stdin` (then closing its input), and collect
    /// what it writes. Gives up after `limit`; output beyond `max_output` bytes (each stream) is dropped. This is how
    /// the file panes ask a host for a checksum or an owner, or write through `sudo`: the command is the caller's to
    /// build, and every value in it must be quoted.
    pub async fn exec(&self, command: &str, stdin: Option<&[u8]>, limit: Duration, max_output: usize) -> Result<ExecOutput, SshError> {
        let run = async {
            let mut channel = self.channel_open_session().await?;
            channel.exec(true, command.as_bytes()).await?;
            if let Some(input) = stdin {
                channel.data(input).await?;
            }
            channel.eof().await?;
            let mut out = ExecOutput::default();
            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { data } => {
                        let room = max_output.saturating_sub(out.stdout.len());
                        out.truncated |= data.len() > room;
                        out.stdout.extend_from_slice(&data[..data.len().min(room)]);
                    }
                    ChannelMsg::ExtendedData { data, .. } => {
                        let room = max_output.saturating_sub(out.stderr.len());
                        out.truncated |= data.len() > room;
                        out.stderr.extend_from_slice(&data[..data.len().min(room)]);
                    }
                    ChannelMsg::ExitStatus { exit_status } => out.code = Some(exit_status),
                    ChannelMsg::Close => break,
                    _ => {}
                }
            }
            Ok::<_, SshError>(out)
        };
        tokio::time::timeout(limit, run).await.map_err(|_| SshError::Timeout(format!("the command `{}`", command.chars().take(40).collect::<String>())))?
    }

    /// Start a command on a channel of its own and hand the channel back, for the caller to feed and read as it goes
    /// (a pipe between two hosts). Unlike [`Client::exec`] nothing is collected here.
    pub async fn exec_channel(&self, command: &str) -> Result<russh::Channel<client::Msg>, SshError> {
        let channel = self.channel_open_session().await?;
        channel.exec(true, command.as_bytes()).await?;
        Ok(channel)
    }

    /// What is known of each hop: the jump hosts outermost first, then the final host.
    pub fn hops(&self) -> &[HopInfo] {
        &self.hops
    }

    /// Measure the round trip to every hop at once: open a session channel on each hop's own connection and wait
    /// for the answer, then close it. A hop's number includes the hops in front of it, since its connection rides
    /// through them; the difference between neighbours is what each link adds.
    pub async fn probe_hops(&self) -> Vec<HopRtt> {
        const LIMIT: Duration = Duration::from_secs(3);
        async fn one(handle: &Handle<ClientHandler>) -> Option<u64> {
            let start = std::time::Instant::now();
            let channel = tokio::time::timeout(LIMIT, handle.channel_open_session()).await.ok()?.ok()?;
            let ms = start.elapsed().as_millis() as u64;
            let _ = channel.close().await;
            Some(ms)
        }
        let handles: Vec<&Handle<ClientHandler>> = self.jumps.iter().map(|(_, h)| h).chain(std::iter::once(&self.handle)).collect();
        let totals = futures_util::future::join_all(handles.into_iter().map(one)).await;
        let mut out = Vec::with_capacity(totals.len());
        let mut previous: Option<u64> = Some(0);
        for total in totals {
            let segment = match (total, previous) {
                (Some(t), Some(p)) => Some(t.saturating_sub(p)),
                _ => None,
            };
            out.push(HopRtt { total_ms: total, segment_ms: segment });
            previous = total;
        }
        out
    }

    /// Disconnect the final hop, then each jump from the inside out.
    pub async fn close(&self) {
        let _ = self
            .handle
            .disconnect(Disconnect::ByApplication, "", "en")
            .await;
        for (_, j) in self.jumps.iter().rev() {
            let _ = j.disconnect(Disconnect::ByApplication, "", "en").await;
        }
    }
}

/// Everything needed to open one interactive shell.
pub struct ConnectParams {
    pub target: Target,
    pub cols: u32,
    pub rows: u32,
    /// Looks out for sudo's password prompt. None: nothing is looked for and no saved password can be sent.
    pub sudo: Option<Arc<Watch>>,
}

impl Target {
    /// Every place this connection passes, from the target outwards: hosts, then the proxy the outermost is dialled
    /// through. The same as [`Route::places`](crate::keymanager::Route::places) while the saved route is unchanged.
    pub(crate) fn route(&self) -> Vec<String> {
        let mut places = Vec::new();
        let mut hop = self;
        loop {
            places.push(place(&hop.hostname, hop.port));
            match &hop.jump {
                Some(next) => hop = next,
                None => break,
            }
        }
        places.extend(hop.proxy.as_ref().map(proxy_place));
        places
    }
}

pub(crate) fn proxy_place(proxy: &crate::models::ProxySpec) -> String {
    use crate::models::ProxySpec;
    match proxy {
        ProxySpec::Socks5 { host, port, .. } | ProxySpec::Http { host, port, .. } => format!("proxy {}", place(host, *port)),
        ProxySpec::Command { command, .. } => format!("command {command}"),
    }
}

pub(crate) fn place(hostname: &str, port: u16) -> String {
    format!("{hostname}:{port}")
}

/// Remote-forward table: server-side bound port -> local destination.
/// Consulted when the server opens a `forwarded-tcpip` channel to us.
pub type RemoteForwards = Arc<Mutex<HashMap<u32, (String, u16)>>>;

/// Messages from the UI into a running session.
#[derive(Debug)]
pub enum Cmd {
    Write(Vec<u8>),
    Resize { cols: u32, rows: u32 },
    /// Answer sudo offer `offer` with a saved password. `done` hears whether it was sent.
    FillSecret { offer: u64, secret: Secret, done: oneshot::Sender<bool> },
    Close,
}

struct SessionHandle {
    tx: mpsc::Sender<Cmd>,
    /// The live connection, once there is one, for questions that need a channel of their own.
    client: Arc<std::sync::OnceLock<Arc<Client>>>,
    lookups: Arc<crate::completion::Lookups>,
    /// Agent forwarding control for this session, if it forwards the agent under one.
    gate: Option<Arc<crate::agentgate::AgentGate>>,
    sudo: Option<SudoSession>,
}

/// The saved host, and how this terminal got to it.
pub(crate) struct SudoHost {
    pub id: Uuid,
    pub route: Vec<String>,
    pub login: String,
    /// With a one-time login there may have been no saved identity to compare with.
    pub had_login_identity: bool,
}

/// Keep the watch and sender together so a pending fill request stays with the session it checked.
#[derive(Clone)]
pub(crate) struct SudoSession {
    pub host: Arc<SudoHost>,
    pub watch: Arc<Watch>,
    pub tx: mpsc::Sender<Cmd>,
    pub client: Arc<std::sync::OnceLock<Arc<Client>>>,
}

impl SudoSession {
    /// Ask the host whether sudo itself is waiting in this session's terminal (see [`waiting`]).
    pub async fn waiting(&self) -> Waiting {
        let Some(client) = self.client.get() else { return Waiting::Unknown };
        match client.exec(waiting::command(), None, waiting::TIMEOUT, waiting::MAX_OUTPUT).await {
            Ok(out) if !out.truncated => waiting::parse(&out.stdout),
            _ => Waiting::Unknown,
        }
    }

    /// Hand the session an answer to `offer`. `secret` runs once there is room to send it. False if it was not sent.
    pub async fn fill<E>(self, offer: u64, secret: impl FnOnce(&SudoHost) -> Result<Secret, E>) -> Result<bool, E> {
        let Self { host, watch, tx, .. } = self;
        let Ok(permit) = tx.reserve_owned().await else { return Ok(false) };
        if !watch.ready(offer) {
            return Ok(false);
        }
        let (done, sent) = oneshot::channel();
        // No sender is kept: if the session ends now, the channel goes with it, and the password and `done` with that.
        drop(permit.send(Cmd::FillSecret { offer, secret: secret(&host)?, done }));
        Ok(sent.await.unwrap_or(false))
    }
}

/// Registry of live sessions keyed by pane id.
#[derive(Default)]
pub struct SshManager {
    sessions: Mutex<HashMap<String, SessionHandle>>,
}

impl SshManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawn a session task for `pane_id`. Must be called from within a tokio
    /// runtime. Returns as soon as the task is registered; connection progress
    /// is reported through `sink`.
    pub fn connect(
        self: &Arc<Self>,
        pane_id: String,
        params: ConnectParams,
        sink: Arc<dyn TermSink>,
    ) -> Result<(), SshError> {
        self.connect_saved(pane_id, params, sink, None, || {})
    }

    /// As [`connect`](Self::connect), for a saved host whose sudo prompts can be answered. `on_registered` runs once
    /// the pane is taken and before the session can report anything.
    pub(crate) fn connect_saved(
        self: &Arc<Self>,
        pane_id: String,
        params: ConnectParams,
        sink: Arc<dyn TermSink>,
        host: Option<SudoHost>,
        on_registered: impl FnOnce(),
    ) -> Result<(), SshError> {
        let (tx, rx) = mpsc::channel::<Cmd>(256);
        let client_cell: Arc<std::sync::OnceLock<Arc<Client>>> = Arc::default();
        let sudo = host.zip(params.sudo.as_ref()).map(|(host, watch)| SudoSession {
            host: Arc::new(host),
            watch: watch.clone(),
            tx: tx.clone(),
            client: client_cell.clone(),
        });
        {
            let mut sessions = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
            if sessions.contains_key(&pane_id) {
                return Err(SshError::AlreadyConnected);
            }
            sessions.insert(
                pane_id.clone(),
                SessionHandle { tx, client: Arc::clone(&client_cell), lookups: Arc::new(crate::completion::Lookups::new()), gate: params.target.agent_gate.clone(), sudo },
            );
        }
        on_registered();

        let manager = Arc::clone(self);
        // spawn-ok: only called from the async ssh_connect and ssh_connect_adhoc commands
        tokio::spawn(async move {
            sink.status(SessionStatus::Connecting);
            let outcome = run_session(params, rx, sink.as_ref(), client_cell).await;
            // Release the pane before saying so: whoever hears "disconnected" may reconnect it at once.
            manager
                .sessions
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&pane_id);
            match outcome {
                Ok(end) => sink.status(SessionStatus::Disconnected { code: end.code, ended: end.ended }),
                Err(e) => match e.host_key_changed() {
                    Some((host, port, fingerprint)) => sink.status(SessionStatus::HostKeyChanged {
                        host: host.to_string(),
                        port,
                        fingerprint: fingerprint.to_string(),
                    }),
                    None => sink.status(SessionStatus::Error {
                        message: e.to_string(),
                    }),
                },
            }
        });
        Ok(())
    }

    fn sender(&self, pane_id: &str) -> Result<mpsc::Sender<Cmd>, SshError> {
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(pane_id)
            .map(|s| s.tx.clone())
            .ok_or(SshError::NotConnected)
    }

    pub(crate) fn sudo_session(&self, pane_id: &str) -> Option<SudoSession> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner()).get(pane_id)?.sudo.clone()
    }

    /// Ask the pane's host a question over an extra channel of the pane's connection (see `completion`).
    /// A pane that isn't an SSH session, or isn't connected yet, answers `Refused`, quietly.
    pub async fn lookup(
        &self,
        pane_id: &str,
        request: &crate::completion::Request,
    ) -> Result<crate::completion::Reply, crate::completion::LookupError> {
        let (client, lookups) = {
            let sessions = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
            let s = sessions.get(pane_id).ok_or(crate::completion::LookupError::Refused)?;
            (s.client.get().cloned(), Arc::clone(&s.lookups))
        };
        let client = client.ok_or(crate::completion::LookupError::Refused)?;
        lookups.lookup(&client, request).await
    }

    /// Look for tmux and screen sessions on the pane's host, over an extra channel (see `multiplexer`). A pane that
    /// isn't a connected SSH session, or a host that won't run commands, answers `None`.
    pub async fn probe_multiplexer(&self, pane_id: &str) -> Option<String> {
        let client = self.client_of(pane_id)?;
        crate::multiplexer::probe(&client).await
    }

    /// The agent-forwarding gate of a session, if it has one.
    pub fn agent_gate(&self, pane_id: &str) -> Option<Arc<crate::agentgate::AgentGate>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner()).get(pane_id)?.gate.clone()
    }

    pub fn client_of(&self, pane_id: &str) -> Option<Arc<Client>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner()).get(pane_id)?.client.get().cloned()
    }

    /// The route of a connected session: its hops, outermost first, ending with the host itself. Empty until the
    /// session is connected (and for a pane that isn't an SSH session).
    pub fn hops(&self, pane_id: &str) -> Vec<HopInfo> {
        self.client_of(pane_id).map(|c| c.hops().to_vec()).unwrap_or_default()
    }

    /// A fresh round-trip measurement of every hop of a connected session.
    pub async fn probe_hops(&self, pane_id: &str) -> Vec<HopRtt> {
        match self.client_of(pane_id) {
            Some(c) => c.probe_hops().await,
            None => Vec::new(),
        }
    }

    pub async fn write(&self, pane_id: &str, bytes: Vec<u8>) -> Result<(), SshError> {
        self.sender(pane_id)?
            .send(Cmd::Write(bytes))
            .await
            .map_err(|_| SshError::Gone)
    }

    pub async fn resize(&self, pane_id: &str, cols: u32, rows: u32) -> Result<(), SshError> {
        self.sender(pane_id)?
            .send(Cmd::Resize { cols, rows })
            .await
            .map_err(|_| SshError::Gone)
    }

    /// Ask the session to close. A pane that is not connected is not an error,
    /// because the UI calls this unconditionally on unmount.
    pub async fn disconnect(&self, pane_id: &str) {
        if let Ok(tx) = self.sender(pane_id) {
            let _ = tx.send(Cmd::Close).await;
        }
    }

    pub fn is_connected(&self, pane_id: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(pane_id)
    }

    /// Stop looking for sudo prompts in every open session. Offers end, and a password on its way is not sent.
    pub(crate) fn end_sudo(&self) {
        for session in self.sessions.lock().unwrap_or_else(|p| p.into_inner()).values() {
            if let Some(sudo) = &session.sudo { sudo.watch.end(); }
        }
    }

    /// Close every session, e.g. when the vault is locked.
    pub async fn disconnect_all(&self) {
        // At once: a stalled connection may take a while to reach its Close, and a queued password must not go first.
        self.end_sudo();
        let senders: Vec<_> = self
            .sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .map(|s| s.tx.clone())
            .collect();
        for tx in senders {
            let _ = tx.send(Cmd::Close).await;
        }
    }
}

// ---------------------------------------------------------------------------
// Host key verification
// ---------------------------------------------------------------------------

/// A server's host key as presented during the handshake.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PresentedKey {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub fingerprint: String,
    /// OpenSSH public key line (`ssh-ed25519 AAAA...`).
    pub public_key: String,
}

impl PresentedKey {
    pub fn new(host: &str, port: u16, key: &PublicKey) -> Result<Self, keys::ssh_key::Error> {
        Ok(Self {
            host: host.to_string(),
            port,
            algorithm: key.algorithm().to_string(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            public_key: PublicKey::new(key.key_data().clone(), "").to_openssh()?,
        })
    }
}

/// The key that was trusted before a change.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreviousKey {
    pub algorithm: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyStatus {
    Trusted,
    /// Never seen: needs an explicit "trust" from the user.
    Unknown,
    /// A different key was trusted for this host. Possible attack.
    Changed { previous: PreviousKey },
}

/// Where trusted host keys are kept: the vault in the app, a file in tests.
pub trait HostKeyStore: Send + Sync {
    fn check(&self, key: &PresentedKey) -> Result<HostKeyStatus, String>;
    /// Trust `key` for its host, replacing any earlier key.
    fn trust(&self, key: &PresentedKey) -> Result<(), String>;
}

/// What the user is asked when a key is new or has changed.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HostKeyQuestion {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub fingerprint: String,
    /// Set when the key CHANGED: the one trusted before.
    pub previous: Option<PreviousKey>,
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Asks the user to trust a host key. `true` = trust (or replace).
pub trait HostKeyPrompter: Send + Sync {
    fn ask(&self, question: HostKeyQuestion) -> BoxFuture<bool>;
}

#[derive(Clone)]
pub struct HostKeyPolicy {
    pub store: Arc<dyn HostKeyStore>,
    /// `None` refuses unknown and changed keys without asking.
    pub prompter: Option<Arc<dyn HostKeyPrompter>>,
}

/// OpenSSH-format `known_hosts` file. Used by tests and by tools that
/// check against the user's own `~/.ssh/known_hosts`.
pub struct FileHostKeys(pub PathBuf);

impl HostKeyStore for FileHostKeys {
    fn check(&self, key: &PresentedKey) -> Result<HostKeyStatus, String> {
        let pk = PublicKey::from_openssh(&key.public_key).map_err(|e| e.to_string())?;
        match check_known_hosts_path(&key.host, key.port, &pk, &self.0) {
            Ok(true) => Ok(HostKeyStatus::Trusted),
            Ok(false) => Ok(HostKeyStatus::Unknown),
            Err(keys::Error::KeyChanged { line }) => {
                let token = crate::knownhosts::host_token(&key.host, key.port);
                let previous = crate::knownhosts::list(&self.0)
                    .ok()
                    .and_then(|l| {
                        l.into_iter()
                            .find(|k| k.line == line || k.hosts.contains(&token))
                    })
                    .map(|k| PreviousKey {
                        algorithm: k.algorithm,
                        fingerprint: k.fingerprint.unwrap_or_default(),
                    })
                    .unwrap_or(PreviousKey {
                        algorithm: String::new(),
                        fingerprint: String::new(),
                    });
                Ok(HostKeyStatus::Changed { previous })
            }
            Err(keys::Error::IO(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(HostKeyStatus::Unknown)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    fn trust(&self, key: &PresentedKey) -> Result<(), String> {
        let pk = PublicKey::from_openssh(&key.public_key).map_err(|e| e.to_string())?;
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::knownhosts::forget(&self.0, &key.host, key.port);
        learn_known_hosts_path(&key.host, key.port, &pk, &self.0).map_err(|e| e.to_string())
    }
}

/// Answers every question the same way; for tests and scripted tools.
pub struct FixedAnswer {
    pub trust_unknown: bool,
    pub replace_changed: bool,
}

impl HostKeyPrompter for FixedAnswer {
    fn ask(&self, q: HostKeyQuestion) -> BoxFuture<bool> {
        let yes = if q.previous.is_some() {
            self.replace_changed
        } else {
            self.trust_unknown
        };
        Box::pin(async move { yes })
    }
}

impl HostKeyPolicy {
    /// Trust-on-first-use against a file; changed keys are refused.
    pub fn tofu_file(path: PathBuf) -> Self {
        Self {
            store: Arc::new(FileHostKeys(path)),
            prompter: Some(Arc::new(FixedAnswer {
                trust_unknown: true,
                replace_changed: false,
            })),
        }
    }
}

pub struct ClientHandler {
    host: String,
    port: u16,
    host_keys: HostKeyPolicy,
    /// Set when a key was learned during this connection. Shared with the
    /// session task, which reports it after authentication succeeds.
    learned_fingerprint: Arc<Mutex<Option<String>>>,
    remote_forwards: Option<RemoteForwards>,
    /// The host's "forward agent" setting.
    forward_agent: bool,
    /// Set by the terminal session just before it sends the agent-forwarding request on this connection. The server
    /// may open agent channels only after that: every other kind of connection (SFTP, tunnels, jump hops, run jobs,
    /// monitoring) carries the host's setting too, but never asks, and has no gate or approval to answer to.
    agent_requested: Arc<std::sync::atomic::AtomicBool>,
    agent_backend: Option<Arc<dyn crate::agent::Backend>>,
    /// Set only when this connection asked for X11 forwarding. The server may
    /// only open X11 channels when it is.
    x11: Option<Arc<crate::x11::X11Setup>>,
    /// Set while a person is being asked about a host key, so the handshake's time limit doesn't run meanwhile.
    asking: Arc<std::sync::atomic::AtomicBool>,
    /// The algorithm and fingerprint of the host key this connection was offered, whether or not it was new.
    presented: Arc<Mutex<Option<(String, String)>>>,
    agent_gate: Option<Arc<crate::agentgate::AgentGate>>,
}

impl ClientHandler {
    fn store_err(&self, reason: String) -> SshError {
        SshError::HostKeyStore {
            host: self.host.clone(),
            reason,
        }
    }

    fn learn(&mut self, key: &PresentedKey) -> Result<bool, SshError> {
        self.host_keys.store.trust(key).map_err(|e| self.store_err(e))?;
        *self
            .learned_fingerprint
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(key.fingerprint.clone());
        Ok(true)
    }
}

impl client::Handler for ClientHandler {
    type Error = SshError;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let key: PublicKey = match server_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            PublicKeyOrCertificate::Certificate(cert) => {
                PublicKey::new(cert.public_key().clone(), "")
            }
        };
        let presented = PresentedKey::new(&self.host, self.port, &key)
            .map_err(|e| self.store_err(e.to_string()))?;
        *self.presented.lock().unwrap_or_else(|p| p.into_inner()) = Some((presented.algorithm.clone(), presented.fingerprint.clone()));
        let status = self
            .host_keys
            .store
            .check(&presented)
            .map_err(|e| self.store_err(e))?;
        let previous = match status {
            HostKeyStatus::Trusted => return Ok(true),
            HostKeyStatus::Unknown => None,
            HostKeyStatus::Changed { previous } => Some(previous),
        };
        let changed = previous.is_some();
        // Nobody to ask (e.g. a background job): refuse rather than guess.
        let trusted = match &self.host_keys.prompter {
            Some(p) => {
                let _ask = crate::deadline::Pause::new(&self.asking);
                p.ask(HostKeyQuestion {
                    host: self.host.clone(),
                    port: self.port,
                    algorithm: presented.algorithm.clone(),
                    fingerprint: presented.fingerprint.clone(),
                    previous,
                })
                .await
            }
            None => false,
        };
        if trusted {
            return self.learn(&presented);
        }
        Err(if changed {
            SshError::HostKeyChanged {
                host: self.host.clone(),
                port: self.port,
                fingerprint: presented.fingerprint,
            }
        } else {
            SshError::HostKeyUnknown {
                host: display_host_port(&self.host, self.port),
                fingerprint: presented.fingerprint,
            }
        })
    }

    /// Like agent channels, russh accepts X11 channels by default. Only accept
    /// them when this connection requested X11 forwarding.
    async fn server_channel_open_x11(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let Some(setup) = self.x11.clone() else {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            let _ = crate::x11::forward(
                channel.into_stream(),
                setup.display.clone(),
                setup.fake.clone(),
                setup.real.clone(),
            )
            .await;
        });
        Ok(())
    }

    /// russh's default accepts these unconditionally, which would hand our
    /// agent to any server that asks. Only accept when we requested it, and
    /// (when the session has a gate) while the person has it switched on.
    async fn server_channel_open_agent_forward(
        &mut self,
        channel: russh::Channel<client::Msg>,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let requested = self.agent_requested.load(std::sync::atomic::Ordering::SeqCst);
        if !self.forward_agent || !requested || !self.agent_gate.as_ref().is_none_or(|g| g.allows()) {
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        reply.accept().await;
        let origin = display_host_port(&self.host, self.port);
        // Switching the gate off (or a timed grant running out) ends the connections already open.
        let mut cut = self.agent_gate.as_ref().map(|g| g.watch_cut());
        let observer = self.agent_gate.as_ref().and_then(|g| g.observer());
        let backend = self.agent_backend.clone();
        // spawn-ok: a forwarded agent connection lives and dies with its channel; server_channel_open_agent_forward runs on the session task
        tokio::spawn(async move {
            let serve = async {
                if let Some(backend) = backend {
                    // The vault agent answers, naming this host in any approval prompt.
                    let backend: Arc<dyn crate::agent::Backend> = match observer {
                        Some(observer) => Arc::new(crate::agentgate::Observed { inner: backend, observer }),
                        None => backend,
                    };
                    crate::agent::serve_conn_from(channel.into_stream(), backend, Some(origin)).await;
                    return;
                }
                match local_agent().await {
                    Ok(mut agent) => {
                        let mut remote = channel.into_stream();
                        match observer {
                            Some(observer) => crate::agent::relay_observed(remote, agent, origin, observer).await,
                            None => {
                                let _ = tokio::io::copy_bidirectional(&mut agent, &mut remote).await;
                            }
                        }
                    }
                    Err(_) => {
                        let _ = channel.close().await;
                    }
                }
            };
            match cut.as_mut() {
                Some(cut) => tokio::select! {
                    _ = serve => {}
                    _ = cut.changed() => {}
                },
                None => serve.await,
            }
        });
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let dest = self.remote_forwards.as_ref().and_then(|t| {
            t.lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&connected_port)
                .cloned()
        });
        let Some((host, port)) = dest else {
            let _ = connected_address;
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            match tokio::net::TcpStream::connect((host.as_str(), port)).await {
                Ok(mut local) => {
                    let mut remote = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut local, &mut remote).await;
                }
                Err(_) => {
                    let _ = channel.close().await;
                }
            }
        });
        Ok(())
    }
}

/// Connect, verify host keys, and authenticate, tunnelling through the
/// target's jump chain if it has one. Returns the live client and every host
/// key learned along the way (jumps first).
pub async fn open_client(
    target: &Target,
    remote_forwards: Option<RemoteForwards>,
) -> Result<(Client, Vec<LearnedKey>), SshError> {
    // Flatten the chain, outermost hop first.
    let mut hops: Vec<&Target> = Vec::new();
    let mut cur = target;
    while let Some(j) = cur.jump.as_deref() {
        hops.push(j);
        if hops.len() > MAX_JUMPS {
            return Err(SshError::JumpChainTooLong);
        }
        cur = j;
    }
    hops.reverse();

    let mut learned = Vec::new();
    let mut jumps: Vec<(String, Handle<ClientHandler>)> = Vec::new();
    let mut infos: Vec<HopInfo> = Vec::new();
    for hop in hops {
        let via = jumps.last().map(|(name, h)| (name.as_str(), h));
        let (h, fp, info) = connect_hop(hop, via, None, None, Arc::default())
            .await
            .map_err(|e| match e {
                // Already names the jump that failed to reach this hop.
                e @ SshError::JumpUnreachable { .. } => e,
                e => SshError::Jump {
                    host: display_host(hop),
                    source: Box::new(e),
                },
            })?;
        learned.extend(fp);
        infos.push(info);
        jumps.push((display_host(hop), h));
    }

    let x11 = target
        .forward_x11
        .then(|| crate::x11::X11Setup::from_env().map(Arc::new));
    let x11_setup = x11.as_ref().and_then(|r| r.as_ref().ok()).cloned();
    let via = jumps.last().map(|(name, h)| (name.as_str(), h));
    let agent_requested = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (handle, fp, info) = connect_hop(target, via, remote_forwards, x11_setup, Arc::clone(&agent_requested)).await?;
    learned.extend(fp);
    infos.push(info);
    Ok((Client { handle, jumps, x11, agent_requested, hops: infos }, learned))
}

fn display_host(t: &Target) -> String {
    display_host_port(&t.hostname, t.port)
}

fn display_host_port(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// One hop: dial directly, or through `via` with a `direct-tcpip` channel.
async fn connect_hop(
    target: &Target,
    via: Option<(&str, &Handle<ClientHandler>)>,
    remote_forwards: Option<RemoteForwards>,
    x11: Option<Arc<crate::x11::X11Setup>>,
    agent_requested: Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Handle<ClientHandler>, Option<LearnedKey>, HopInfo), SshError> {
    let started = std::time::Instant::now();
    let addr = format!("{}:{}", target.hostname, target.port);
    let learned = Arc::new(Mutex::new(None));
    let presented = Arc::new(Mutex::new(None));
    let asking = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handler = ClientHandler {
        host: target.hostname.clone(),
        port: target.port,
        host_keys: target.host_keys.clone(),
        learned_fingerprint: Arc::clone(&learned),
        remote_forwards,
        forward_agent: target.forward_agent,
        agent_requested,
        agent_backend: target.agent_backend.clone(),
        x11,
        asking: Arc::clone(&asking),
        presented: Arc::clone(&presented),
        agent_gate: target.agent_gate.clone(),
    };
    let timeout = || SshError::Timeout(addr.clone());

    // A hidden SSH port is opened first, from this computer: the firewall must see the address that will connect.
    if let Some(knock) = &target.knock {
        match via {
            None => crate::portknock::run(&target.hostname, target.proxy.as_ref(), &knock.plan, knock.notify.as_ref())
                .await
                .map_err(|e| SshError::Knock(e.to_string()))?,
            Some((jump_name, _)) => {
                if let Some(n) = &knock.notify {
                    n(&format!("Skipping the port knock for {}: it is reached through {jump_name}, so a knock from here would come from the wrong address.", target.hostname));
                }
            }
        }
    }
    let mut handle = match via {
        None => {
            let stream = tokio::time::timeout(CONNECT_TIMEOUT, crate::dial::dial(target))
                .await
                .map_err(|_| timeout())??;
            crate::deadline::within(CONNECT_TIMEOUT, &asking, client::connect_stream(client_config(target), stream, handler))
                .await
                .ok_or_else(timeout)??
        }
        Some((jump_name, jump)) => {
            let channel = tokio::time::timeout(
                CONNECT_TIMEOUT,
                jump.channel_open_direct_tcpip(
                    target.hostname.clone(),
                    u32::from(target.port),
                    "127.0.0.1",
                    0,
                ),
            )
            .await
            .map_err(|_| timeout())?
            .map_err(|e| SshError::JumpUnreachable {
                jump: jump_name.to_string(),
                addr: addr.clone(),
                reason: e.to_string(),
            })?;
            crate::deadline::within(CONNECT_TIMEOUT, &asking, client::connect_stream(client_config(target), channel.into_stream(), handler))
                .await
                .ok_or_else(timeout)??
        }
    };

    // A server that accepts the connection and then never answers the login must not hold the tab forever.
    tokio::time::timeout(AUTH_TIMEOUT, authenticate(&mut handle, target))
        .await
        .map_err(|_| timeout())??;
    let fp = learned
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .map(|fingerprint| LearnedKey {
            host: display_host(target),
            fingerprint,
        });
    let (algorithm, fingerprint) = match presented.lock().unwrap_or_else(|p| p.into_inner()).take() {
        Some((a, f)) => (Some(a), Some(f)),
        None => (None, None),
    };
    let info = HopInfo {
        label: display_host(target),
        host: target.hostname.clone(),
        port: target.port,
        fingerprint,
        algorithm,
        connect_ms: started.elapsed().as_millis() as u64,
        connected_at: crate::agentgate::now_secs(),
    };
    Ok((handle, fp, info))
}

/// Connect to this computer's ssh-agent, for agent forwarding: the same agent a login would use.
async fn local_agent() -> std::io::Result<Box<dyn keys::agent::client::AgentStream + Send + Unpin>> {
    crate::sysagent::stream().await
}

// ---------------------------------------------------------------------------
// Session task
// ---------------------------------------------------------------------------

fn client_config(target: &Target) -> Arc<client::Config> {
    let keepalive = match target.keepalive_secs {
        Some(0) => None,
        Some(s) => Some(Duration::from_secs(u64::from(s))),
        None => Some(KEEPALIVE),
    };
    Arc::new(client::Config {
        keepalive_interval: keepalive,
        keepalive_max: 3,
        nodelay: true,
        preferred: crate::algorithms::preferred(target.legacy_algorithms),
        ..Default::default()
    })
}

async fn run_session(
    params: ConnectParams,
    mut rx: mpsc::Receiver<Cmd>,
    sink: &dyn TermSink,
    client_cell: Arc<std::sync::OnceLock<Arc<Client>>>,
) -> Result<SessionEnd, SshError> {
    let sudo = params.sudo.clone();
    // Close ends a connection attempt that is still waiting (a server that accepts and never answers would otherwise
    // hold the pane until the time limit). What was typed meanwhile is kept and sent once there is a shell.
    let mut early: Vec<Cmd> = Vec::new();
    let connecting = open_client(&params.target, None);
    tokio::pin!(connecting);
    let (handle, learned) = loop {
        tokio::select! {
            done = &mut connecting => break done?,
            cmd = rx.recv() => match cmd {
                Some(Cmd::Close) | None => return Ok(SessionEnd { code: None, ended: true }),
                Some(Cmd::FillSecret { done, .. }) => { let _ = done.send(false); }
                Some(other) if early.len() < MAX_EARLY_COMMANDS => early.push(other),
                Some(_) => {}
            },
        }
    };
    let handle = Arc::new(handle);
    let _ = client_cell.set(Arc::clone(&handle));

    // Host key notices are only worth showing once we know the login worked.
    for k in learned {
        sink.status(SessionStatus::NewHostKey {
            host: k.host,
            fingerprint: k.fingerprint,
        });
    }

    let addr = format!("{}:{}", params.target.hostname, params.target.port);
    let channel = tokio::time::timeout(SETUP_TIMEOUT, async {
        let channel = handle.channel_open_session().await?;
        channel
            .request_pty(true, TERM, params.cols, params.rows, 0, 0, &[])
            .await?;
        if params.target.forward_agent {
            // Before the request, so a channel the server opens straight after its reply is already expected.
            handle.agent_requested.store(true, std::sync::atomic::Ordering::SeqCst);
            channel.agent_forward(true).await?;
        }
        match &handle.x11 {
            Some(Ok(x)) => {
                channel
                    .request_x11(
                        true,
                        false,
                        crate::x11::PROTO,
                        crate::x11::hex_encode(&x.fake),
                        x.display.screen(),
                    )
                    .await?;
            }
            Some(Err(why)) => {
                sink.data(format!("\x1b[33m[X11 forwarding is off: {why}]\x1b[0m\r\n").as_bytes())
            }
            None => {}
        }
        channel.request_shell(true).await?;
        Ok::<_, SshError>(channel)
    })
    .await
    .map_err(|_| SshError::Timeout(addr))??;
    sink.status(SessionStatus::Connected);

    let (mut reader, writer) = channel.split();
    let mut exit_code: Option<u32> = None;
    // The server ended the session (a status, a signal, EOF or a close) as opposed to the link dying under it.
    let mut ended = false;
    for cmd in early {
        match cmd {
            Cmd::Write(bytes) => {
                if let Some(watch) = &sudo { watch.input(&bytes); }
                if writer.data_bytes(bytes).await.is_err() {
                    break;
                }
            }
            Cmd::Resize { cols, rows } => {
                let _ = writer.window_change(cols, rows, 0, 0).await;
            }
            Cmd::FillSecret { done, .. } => {
                let _ = done.send(false);
            }
            Cmd::Close => {}
        }
    }

    loop {
        tokio::select! {
            msg = reader.wait() => match msg {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    sink.data(&data);
                    if let Some(watch) = sudo.as_ref().filter(|_| !ended) { watch.output(&data); }
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    exit_code = Some(exit_status);
                    ended = true;
                    if let Some(watch) = &sudo { watch.end(); }
                }
                Some(ChannelMsg::ExitSignal { .. }) => {
                    ended = true;
                    if let Some(watch) = &sudo { watch.end(); }
                }
                Some(ChannelMsg::Eof) => {
                    ended = true;
                    if let Some(watch) = &sudo { watch.end(); }
                    // Some servers send the status after EOF; give it a moment so the tab can say how the shell ended.
                    if exit_code.is_none() {
                        let _ = tokio::time::timeout(EXIT_STATUS_GRACE, async {
                            while let Some(m) = reader.wait().await {
                                match m {
                                    ChannelMsg::ExitStatus { exit_status } => {
                                        exit_code = Some(exit_status);
                                        break;
                                    }
                                    ChannelMsg::Close => break,
                                    _ => {}
                                }
                            }
                        })
                        .await;
                    }
                    break;
                }
                Some(ChannelMsg::Close) => {
                    ended = true;
                    break;
                }
                // The channel went away with no close message: the connection itself is gone.
                None => break,
                Some(_) => {}
            },
            cmd = rx.recv() => match cmd {
                Some(Cmd::Write(bytes)) => {
                    if let Some(watch) = &sudo { watch.input(&bytes); }
                    if writer.data_bytes(bytes).await.is_err() { break; }
                }
                Some(Cmd::Resize { cols, rows }) => {
                    let _ = writer.window_change(cols, rows, 0, 0).await;
                }
                Some(Cmd::FillSecret { offer, secret, done }) => {
                    let line = sudo_line(secret);
                    if !ended && sudo.as_ref().is_some_and(|watch| watch.take(offer)) {
                        let sent = writer.data_bytes(line).await.is_ok();
                        let _ = done.send(sent);
                        if !sent { break; }
                    } else {
                        let _ = done.send(false);
                    }
                }
                Some(Cmd::Close) | None => {
                    let _ = writer.eof().await;
                    let _ = writer.close().await;
                    ended = true;
                    break;
                }
            },
        }
    }

    if let Some(watch) = &sudo { watch.end(); }
    handle.close().await;
    Ok(SessionEnd { code: exit_code, ended })
}

fn sudo_line(secret: Secret) -> bytes::Bytes {
    // Bytes keeps the zeroizing buffer alive through russh's queue. russh still copies data when building packets.
    let mut line = Zeroizing::new(Vec::with_capacity(secret.expose().len() + 1));
    line.extend_from_slice(secret.expose());
    line.push(b'\r');
    bytes::Bytes::from_owner(line)
}

/// How long to wait after EOF for an exit status that arrives late.
const EXIT_STATUS_GRACE: Duration = Duration::from_millis(500);

/// How a shell session finished.
struct SessionEnd {
    code: Option<u32>,
    /// The other end finished it (see `SessionStatus::Disconnected`).
    ended: bool,
}

async fn authenticate(handle: &mut Handle<ClientHandler>, params: &Target) -> Result<(), SshError> {
    let user = params.username.as_str();
    let fail = |method: &'static str| SshError::AuthFailed {
        user: params.username.clone(),
        host: params.hostname.clone(),
        method,
    };

    match &params.auth {
        AuthMethod::Password { password } => {
            let password = Zeroizing::new(password.clone());
            if handle
                .authenticate_password(user, password.as_str())
                .await?
                .success()
            {
                return Ok(());
            }
            // Many servers only offer keyboard-interactive for passwords.
            if keyboard_interactive(handle, params, Some(&password)).await? {
                return Ok(());
            }
            Err(fail("password"))
        }

        AuthMethod::PrivateKey {
            private_key,
            passphrase,
            certificate,
        } => {
            let pem = Zeroizing::new(private_key.clone());
            key_login(handle, params, &pem, passphrase.as_deref(), certificate.as_deref()).await
        }

        AuthMethod::KeyFile { path, passphrase } => {
            // Read at connect time: the file stays on this computer, never
            // in the synced vault.
            let pem = Zeroizing::new(std::fs::read_to_string(path).map_err(|e| SshError::KeyFile {
                path: path.clone(),
                reason: e.to_string(),
            })?);
            key_login(handle, params, &pem, passphrase.as_deref(), None).await
        }

        // Key Manager references are resolved into `PrivateKey` before a
        // connection is attempted; reaching here is a programming error.
        AuthMethod::Key { .. } => Err(SshError::KeyFile {
            path: "(key manager)".into(),
            reason: "key reference was not resolved".into(),
        }),

        AuthMethod::Agent => authenticate_with_agent(handle, params).await,
    }
}

/// Public-key login, with an OpenSSH certificate when one is attached.
async fn key_login(
    handle: &mut Handle<ClientHandler>,
    params: &Target,
    pem: &str,
    passphrase: Option<&str>,
    certificate: Option<&str>,
) -> Result<(), SshError> {
    let key = Arc::new(keys::decode_secret_key(pem, passphrase)?);
    // A security key's "private key" file is only a handle: the device signs, and only the agent talks to it.
    if key.algorithm().as_str().starts_with("sk-") {
        return Err(SshError::KeyFile {
            path: "(security key)".into(),
            reason: "this file belongs to a hardware security key and cannot sign by itself. Add it to your ssh-agent (ssh-add) and set the login to ssh-agent".into(),
        });
    }
    let user = params.username.as_str();
    let result = match certificate {
        Some(cert) => {
            let cert = keys::Certificate::from_openssh(cert.trim()).map_err(|e| SshError::KeyFile {
                path: "(certificate)".into(),
                reason: e.to_string(),
            })?;
            handle.authenticate_openssh_cert(user, key, cert).await?
        }
        None => {
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            handle
                .authenticate_publickey(user, PrivateKeyWithHashAlg::new(key, hash))
                .await?
        }
    };
    if result.success() {
        return Ok(());
    }
    // A server set to `AuthenticationMethods publickey,keyboard-interactive` accepts the key and then asks for a code.
    // Without a saved secret there is nothing to answer it with, as before. With one, only a code is ever sent here:
    // if the server asks for a password instead, the exchange is dropped unanswered.
    if params.totp.is_some() && offers_keyboard_interactive(&result) && keyboard_interactive(handle, params, None).await? {
        return Ok(());
    }
    Err(SshError::AuthFailed {
        user: params.username.clone(),
        host: params.hostname.clone(),
        method: if certificate.is_some() { "certificate" } else { "private key" },
    })
}

/// The server would take keyboard-interactive next. OpenSSH also says `partial_success` when the key was accepted, but
/// that is not relied on: a wrongly rejected key costs only a question that is not answered (see `keyboard_interactive`).
fn offers_keyboard_interactive(result: &russh::client::AuthResult) -> bool {
    match result {
        russh::client::AuthResult::Failure { remaining_methods, .. } => remaining_methods.contains(&russh::MethodKind::KeyboardInteractive),
        russh::client::AuthResult::Success => false,
    }
}

/// Answer a server's keyboard-interactive questions. `password` is for password questions; with `None` (a login that
/// has no password, such as a key) the exchange is dropped, unanswered, if the server asks for one.
async fn keyboard_interactive(
    handle: &mut Handle<ClientHandler>,
    params: &Target,
    password: Option<&str>,
) -> Result<bool, SshError> {
    use crate::kbdint::{classify, Ask};
    use russh::client::KeyboardInteractiveAuthResponse as R;
    let mut resp = handle
        .authenticate_keyboard_interactive_start(params.username.as_str(), None)
        .await?;
    for _ in 0..5 {
        match resp {
            R::Success => return Ok(true),
            R::Failure { .. } => return Ok(false),
            R::InfoRequest { prompts, .. } => {
                // The password goes only to password questions (see `kbdint`), never to a one-time-code prompt, and a
                // code only to a prompt that asks for one, and only when a secret is saved and switched on.
                if password.is_none() && prompts.iter().any(|p| classify(&p.prompt, p.echo) == Ask::Password) {
                    return Ok(false);
                }
                let password = password.unwrap_or("");
                let mut code: Option<String> = None;
                let mut answers = Vec::with_capacity(prompts.len());
                for p in &prompts {
                    answers.push(match (classify(&p.prompt, p.echo), params.totp.as_ref()) {
                        (Ask::Password, _) => password.to_string(),
                        (Ask::Code, Some(totp)) => match &code {
                            Some(c) => c.clone(),
                            None => code.insert(totp.next_code(&format!("{}@{}:{}", params.username, params.hostname, params.port)).await).clone(),
                        },
                        _ => String::new(),
                    });
                }
                resp = handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await?;
            }
        }
    }
    Ok(false)
}

/// Log in with a key held by this computer's ssh-agent. Every key the agent lists is offered in turn, as `ssh`
/// does. A key the agent will not sign with (a security key nobody touched) does not end the login; the next is tried.
async fn authenticate_with_agent(handle: &mut Handle<ClientHandler>, params: &Target) -> Result<(), SshError> {
    use crate::sysagent::{AgentError, Usable};
    let mut agent = crate::sysagent::open().await.map_err(|e| SshError::NoAgent(e.to_string()))?;
    let identities = agent.identities().await.map_err(|e| SshError::NoAgent(e.to_string()))?;
    if !identities.iter().any(|id| id.usable.is_some()) {
        return Err(SshError::AgentNoKeys);
    }
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    let user = params.username.as_str();
    let mut refused: Vec<String> = Vec::new();
    for id in &identities {
        let Some(usable) = &id.usable else { continue };
        let mut signer = agent.signer(id, params.notice.as_ref());
        let attempt = match usable {
            Usable::Key(key) => handle.authenticate_publickey_with(user, key.clone(), hash, &mut signer).await,
            Usable::Certificate(cert) => handle.authenticate_certificate_with(user, (**cert).clone(), hash, &mut signer).await,
        };
        match attempt {
            Ok(result) if result.success() => return Ok(()),
            // The server did not want this key.
            Ok(_) => {}
            Err(AgentError::Refused) => refused.push(format!("\"{}\"", id.label())),
            Err(AgentError::Send) => return Err(SshError::Ssh(russh::Error::SendError)),
            Err(e) => return Err(SshError::NoAgent(e.to_string())),
        }
    }
    if !refused.is_empty() {
        return Err(SshError::AgentRefused { keys: refused.join(", ") });
    }
    Err(SshError::AuthFailed {
        user: params.username.clone(),
        host: params.hostname.clone(),
        method: "ssh-agent",
    })
}

/// Shared test fixture: a throw-away, user-level `sshd` on a random port.
#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    pub struct Sshd {
        child: Child,
        pub port: u16,
        pub user: String,
        pub client_key: String,
        pub other_key: String,
        /// OpenSSH user certificate for `other_key`, signed by a CA the
        /// server trusts. `other_key` itself isn't in authorized_keys.
        pub other_cert: Option<String>,
    }
    impl Drop for Sshd {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// Returns `None` (and the caller should skip) when sshd is unavailable,
    /// or when `SSHVAULT_SKIP_SSHD_TESTS` is set (used on macOS CI, whose
    /// sshd needs a different setup).
    pub fn spawn_sshd(dir: &std::path::Path) -> Option<Sshd> {
        spawn_sshd_with(dir, true, "")
    }

    /// A server with extra lines in its `sshd_config` (for example `MaxSessions 1`).
    pub fn spawn_sshd_config(dir: &std::path::Path, extra: &str) -> Option<Sshd> {
        spawn_sshd_with(dir, true, extra)
    }

    /// A server with the SFTP subsystem removed, as some hosts are set up.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn spawn_sshd_without_sftp(dir: &std::path::Path) -> Option<Sshd> {
        spawn_sshd_with(dir, false, "")
    }

    pub fn spawn_sshd_with(dir: &std::path::Path, with_sftp: bool, extra: &str) -> Option<Sshd> {
        // CI sets the variable on every OS, empty where tests should run.
        if std::env::var_os("SSHVAULT_SKIP_SSHD_TESTS").is_some_and(|v| !v.is_empty()) {
            return None;
        }
        let sshd = ["/usr/sbin/sshd", "/usr/bin/sshd", "/usr/local/sbin/sshd"]
            .iter()
            .find(|p| std::path::Path::new(p).exists())?;
        let keygen = |name: &str| {
            Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(dir.join(name))
                .status()
                .ok()
                .filter(|s| s.success())
        };
        keygen("host_key")?;
        keygen("client_key")?;
        keygen("other_key")?;
        keygen("user_ca")?;
        std::fs::copy(dir.join("client_key.pub"), dir.join("authorized_keys")).ok()?;
        let user = std::env::var("USER").ok().or_else(|| {
            Command::new("id")
                .arg("-un")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })?;
        // Certificate for other_key, valid for this user for an hour.
        let signed = Command::new("ssh-keygen")
            .args(["-q", "-s"])
            .arg(dir.join("user_ca"))
            .args(["-I", "sshvault-test", "-n", &user, "-V", "-5m:+1h"])
            .arg(dir.join("other_key.pub"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .ok()?
            .local_addr()
            .ok()?
            .port();
        let sftp_server = [
            "/usr/lib/openssh/sftp-server",
            "/usr/libexec/openssh/sftp-server",
            "/usr/libexec/sftp-server",
        ]
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .map(|p| format!("Subsystem sftp {p}\n"))
        .unwrap_or_else(|| "Subsystem sftp internal-sftp\n".into());
        let sftp_server = if with_sftp { sftp_server } else { String::new() };
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\nAuthorizedKeysFile {d}/authorized_keys\n\
             TrustedUserCAKeys {d}/user_ca.pub\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\nPidFile none\n\
             AllowTcpForwarding yes\nX11Forwarding yes\nX11UseLocalhost yes\n{sftp_server}{extra}\n",
            d = dir.display()
        );
        std::fs::write(dir.join("sshd_config"), config).ok()?;
        let child = Command::new(sshd)
            .args(["-f"])
            .arg(dir.join("sshd_config"))
            .args(["-D", "-e"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;

        let deadline = Instant::now() + Duration::from_secs(5);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            if Instant::now() > deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(Sshd {
            child,
            port,
            user,
            client_key: std::fs::read_to_string(dir.join("client_key")).ok()?,
            other_key: std::fs::read_to_string(dir.join("other_key")).ok()?,
            other_cert: signed
                .then(|| std::fs::read_to_string(dir.join("other_key-cert.pub")).ok())
                .flatten(),
        })
    }

    pub fn target(s: &Sshd, key: &str, known_hosts: PathBuf) -> Target {
        Target {
            hostname: "127.0.0.1".into(),
            port: s.port,
            username: s.user.clone(),
            auth: AuthMethod::PrivateKey {
                private_key: key.to_string(),
                passphrase: None,
                certificate: None,
            },
            host_keys: HostKeyPolicy::tofu_file(known_hosts),
            jump: None,
            forward_agent: false,
            agent_backend: None,
            forward_x11: false,
            proxy: None,
            keepalive_secs: None,
            legacy_algorithms: false,
            agent_gate: None,
            totp: None,
            knock: None,
            notice: None,
        }
    }
}

/// A placeholder target for unit tests of the dialling code.
#[cfg(test)]
pub fn testutil_target() -> Target {
    Target {
        hostname: String::new(),
        port: 22,
        username: "test".into(),
        auth: AuthMethod::Agent,
        host_keys: HostKeyPolicy::tofu_file(PathBuf::new()),
        jump: None,
        forward_agent: false,
        agent_backend: None,
        forward_x11: false,
        proxy: None,
        keepalive_secs: None,
        legacy_algorithms: false,
        agent_gate: None,
        totp: None,
        knock: None,
        notice: None,
    }
}

#[cfg(test)]
mod tests {
    //! End-to-end against a throw-away, user-level `sshd` on a random port.
    //! Skipped (not failed) when `sshd` or `ssh-keygen` is unavailable.
    use super::testutil::*;
    use super::*;
    use std::sync::mpsc as std_mpsc;
    use std::time::Instant;

    #[derive(Debug)]
    enum Ev {
        Data(Vec<u8>),
        Status(SessionStatus),
    }

    struct TestSink(std_mpsc::Sender<Ev>);
    impl TermSink for TestSink {
        fn data(&self, bytes: &[u8]) {
            let _ = self.0.send(Ev::Data(bytes.to_vec()));
        }
        fn status(&self, status: SessionStatus) {
            let _ = self.0.send(Ev::Status(status));
        }
    }

    fn params(s: &Sshd, key: &str, known_hosts: PathBuf) -> ConnectParams {
        ConnectParams {
            target: target(s, key, known_hosts),
            cols: 80,
            rows: 24,
            sudo: None,
        }
    }

    fn wait_status(
        rx: &std_mpsc::Receiver<Ev>,
        pred: impl Fn(&SessionStatus) -> bool,
    ) -> SessionStatus {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match rx
                .recv_timeout(remaining)
                .expect("timed out waiting for status")
            {
                Ev::Status(s) if pred(&s) => return s,
                Ev::Status(SessionStatus::Error { message }) => {
                    panic!("unexpected error: {message}")
                }
                _ => {}
            }
        }
    }

    fn wait_output(rx: &std_mpsc::Receiver<Ev>, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut buf = Vec::new();
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match rx
                .recv_timeout(remaining)
                .expect("timed out waiting for output")
            {
                Ev::Data(d) => {
                    buf.extend_from_slice(&d);
                    let s = String::from_utf8_lossy(&buf);
                    if s.contains(needle) {
                        return s.into_owned();
                    }
                }
                Ev::Status(SessionStatus::Error { message }) => {
                    panic!("unexpected error: {message}")
                }
                _ => {}
            }
        }
    }

    fn fill(tx: &mpsc::Sender<Cmd>, offer: u64) -> oneshot::Receiver<bool> {
        let (done, sent) = oneshot::channel();
        tx.try_send(Cmd::FillSecret { offer, secret: Secret::new(b"test password".to_vec()), done }).unwrap();
        sent
    }

    #[tokio::test]
    async fn a_session_that_ends_during_a_fill_answers_and_drops_the_password() {
        let (tx, rx) = mpsc::channel(4);
        let watch = Arc::new(Watch::eager("tester".into(), Arc::new(|_| {})));
        watch.output(b"[sudo] password for tester: ");
        let offer = watch.current().unwrap().id;
        let host = SudoHost { id: Uuid::new_v4(), route: Vec::new(), login: "tester".into(), had_login_identity: true };
        let session = SudoSession { host: Arc::new(host), watch, tx, client: Arc::default() };
        let sent = session.fill(offer, |_| {
            drop(rx);
            Ok::<_, ()>(Secret::new(b"test password".to_vec()))
        });
        assert_eq!(tokio::time::timeout(Duration::from_secs(5), sent).await.expect("the fill hung"), Ok(false));
    }

    #[test]
    fn fill_command_debug_hides_the_password() {
        let (done, _) = oneshot::channel();
        let cmd = Cmd::FillSecret { offer: 12, secret: Secret::new(b"test password".to_vec()), done };
        let debug = format!("{cmd:?}");
        assert!(debug.contains("[hidden]"));
        assert!(!debug.contains("test password"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_host_tells_a_prompt_that_shows_what_is_typed_from_one_that_hides_it() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        let (notify, offers) = std_mpsc::channel();
        let mut params = params(&sshd, &sshd.client_key, dir.path().join("kh"));
        let host = SudoHost { id: Uuid::new_v4(), route: params.target.route(), login: sshd.user.clone(), had_login_identity: true };
        params.sudo = Some(Arc::new(Watch::eager(sshd.user.clone(), Arc::new(move |offer| {
            let _ = notify.send(offer);
        }))));
        manager.connect_saved("p".into(), params, Arc::new(TestSink(tx)), Some(host), || {}).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        let session = manager.sudo_session("p").unwrap();
        for (stty, expected) in [("stty echo", Waiting::Visible), ("stty -echo", Waiting::No)] {
            // `sh`, so that no line editor changes the terminal again before the prompt is read.
            let fake = format!("sh -c '{stty}; printf \"\\n[sudo] password for %s: \" \"$(id -un)\"; read -r x; stty echo'\n");
            manager.write("p", fake.into_bytes()).await.unwrap();
            while offers.recv_timeout(Duration::from_secs(15)).unwrap().is_none() {}
            assert_eq!(session.waiting().await, expected, "{stty}");
            manager.write("p", b"\n".to_vec()).await.unwrap();
        }
        // Switched off in an open session: the session goes on, and the same prompt is not offered again.
        manager.end_sudo();
        while offers.try_recv().is_ok() {}
        manager.write("p", b"printf '\\n[sudo] password for %s: ' \"$(id -un)\"; sleep 1; echo; echo GO''NE\n".to_vec()).await.unwrap();
        wait_output(&rx, "GONE");
        assert!(offers.try_recv().is_err());
        assert_eq!(session.watch.current(), None);
        manager.disconnect("p").await;
    }

    struct SudoTestShell(mpsc::UnboundedSender<Vec<u8>>);

    impl russh::server::Handler for SudoTestShell {
        type Error = russh::Error;

        async fn auth_password(&mut self, _: &str, _: &str) -> Result<russh::server::Auth, Self::Error> {
            Ok(russh::server::Auth::Accept)
        }

        async fn channel_open_session(&mut self, _: russh::Channel<russh::server::Msg>, reply: russh::server::ChannelOpenHandle, _: &mut russh::server::Session) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }

        async fn pty_request(&mut self, id: russh::ChannelId, _: &str, _: u32, _: u32, _: u32, _: u32, _: &[(russh::Pty, u32)], session: &mut russh::server::Session) -> Result<(), Self::Error> {
            session.channel_success(id)
        }

        async fn shell_request(&mut self, id: russh::ChannelId, session: &mut russh::server::Session) -> Result<(), Self::Error> {
            session.channel_success(id)?;
            session.extended_data(id, 1, bytes::Bytes::from_static(b"[sudo] password for tester: "))
        }

        async fn data(&mut self, id: russh::ChannelId, data: &[u8], session: &mut russh::server::Session) -> Result<(), Self::Error> {
            self.0.send(data.to_vec()).unwrap();
            match data {
                b"next" => session.data(id, bytes::Bytes::from_static(b"\r\n[sudo] password for tester: ")),
                b"again" => session.data(id, bytes::Bytes::from_static(b"\r\n[sudo] password for tester: ")),
                _ => Ok(()),
            }
        }
    }

    #[tokio::test]
    async fn the_session_refuses_early_stale_used_and_forged_offers_and_clears_on_close() {
        tokio::time::timeout(Duration::from_secs(15), async {
            let dir = tempfile::TempDir::new().unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let key = keys::decode_secret_key(&crate::keys::generate_ed25519("test").unwrap().private_key, None).unwrap();
            let config = Arc::new(russh::server::Config { keys: vec![key], ..Default::default() });
            let (record, mut writes) = mpsc::unbounded_channel();
            let server = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.unwrap();
                let task = russh::server::run_stream(config, socket, SudoTestShell(record)).await.unwrap();
                let _ = task.await;
            });
            let target = Target {
                hostname: "127.0.0.1".into(), port,
                auth: AuthMethod::Password { password: "test login".into() },
                host_keys: HostKeyPolicy::tofu_file(dir.path().join("known_hosts")),
                ..testutil_target()
            };
            let (cmd, rx) = mpsc::channel(16);
            let early = fill(&cmd, 1);
            let (notify, mut offers) = mpsc::unbounded_channel();
            let (send, received) = std_mpsc::channel();
            let watch = Watch::eager("tester".into(), Arc::new(move |offer| { let _ = notify.send(offer.map(|o| o.id)); }));
            let task = tokio::spawn(async move {
                let params = ConnectParams { target, cols: 80, rows: 24, sudo: Some(Arc::new(watch)) };
                run_session(params, rx, &TestSink(send), Arc::default()).await.unwrap();
            });

            assert!(!early.await.unwrap());
            let one = offers.recv().await.unwrap().unwrap();
            assert!(!fill(&cmd, u64::MAX).await.unwrap());
            assert!(fill(&cmd, one).await.unwrap());
            assert!(!fill(&cmd, one).await.unwrap());
            assert_eq!(offers.recv().await, Some(None));
            assert_eq!(writes.recv().await.unwrap(), b"test password\r");

            cmd.try_send(Cmd::Write(b"next".to_vec())).unwrap();
            let two = offers.recv().await.unwrap().unwrap();
            assert!(!fill(&cmd, one).await.unwrap());
            // Both are queued before yielding. The typing must invalidate the offer before it can be taken.
            cmd.try_send(Cmd::Write(b"typed".to_vec())).unwrap();
            assert!(!fill(&cmd, two).await.unwrap());
            assert_eq!(offers.recv().await, Some(None));
            assert_eq!(writes.recv().await.unwrap(), b"next");
            assert_eq!(writes.recv().await.unwrap(), b"typed");

            cmd.try_send(Cmd::Write(b"again".to_vec())).unwrap();
            assert!(offers.recv().await.unwrap().is_some());
            assert_eq!(writes.recv().await.unwrap(), b"again");
            cmd.try_send(Cmd::Close).unwrap();
            assert_eq!(offers.recv().await, Some(None));
            task.await.unwrap();
            server.await.unwrap();
            assert_eq!(writes.recv().await, None);
            // What was sent is never put on screen by us.
            assert!(received.try_iter().all(|ev| !matches!(ev, Ev::Data(b) if b.windows(13).any(|w| w == b"test password"))));
        }).await.expect("test shell did not finish");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_real_offer_fills_only_its_pane_and_disconnect_clears_the_next_offer() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let manager = Arc::new(SshManager::new());
        let (notify, offers) = std_mpsc::channel();
        let (tx, rx) = std_mpsc::channel();
        let mut params = params(&sshd, &sshd.client_key, dir.path().join("kh"));
        let host = SudoHost { id: Uuid::new_v4(), route: params.target.route(), login: sshd.user.clone(), had_login_identity: true };
        params.sudo = Some(Arc::new(Watch::eager(sshd.user.clone(), Arc::new(move |offer| {
            let _ = notify.send(offer);
        }))));
        manager.connect_saved("prompt".into(), params, Arc::new(TestSink(tx)), Some(host), || {}).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));

        let (other_tx, other_rx) = std_mpsc::channel();
        let (other_notify, other_offers) = std_mpsc::channel();
        let mut other = self::params(&sshd, &sshd.client_key, dir.path().join("kh"));
        let host = SudoHost { id: Uuid::new_v4(), route: other.target.route(), login: sshd.user.clone(), had_login_identity: true };
        other.sudo = Some(Arc::new(Watch::eager(sshd.user.clone(), Arc::new(move |offer| {
            let _ = other_notify.send(offer);
        }))));
        manager.connect_saved("other".into(), other, Arc::new(TestSink(other_tx)), Some(host), || {}).unwrap();
        wait_status(&other_rx, |s| matches!(s, SessionStatus::Connected));

        let prompt = b"stty -echo; printf '\\n[sudo] password for %s: ' \"$(id -un)\"; IFS= read -r line; [ \"$line\" = 'test pass''word' ] && echo SUDO_FILLED; stty echo\n";
        manager.write("prompt", prompt.to_vec()).await.unwrap();
        manager.write("other", prompt.to_vec()).await.unwrap();
        let offer = offers.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
        let other_offer = other_offers.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
        let other_session = manager.sudo_session("other").unwrap();
        let session = manager.sudo_session("prompt").unwrap();
        // Nothing here is sudo, though it looks like it and hides what is typed: the host says so.
        assert_eq!(session.waiting().await, Waiting::No);
        // One pane's offer means nothing to another.
        assert!(!fill(&other_session.tx, offer.id).await.unwrap());
        assert!(fill(&session.tx, offer.id).await.unwrap());
        assert_eq!(offers.recv_timeout(Duration::from_secs(15)).unwrap(), None);
        assert!(!fill(&session.tx, offer.id).await.unwrap());
        // The command itself is echoed before echo is disabled. Skip to the prompt before looking for its reply.
        wait_output(&rx, &format!("[sudo] password for {}: SUDO_FILLED", sshd.user));
        assert_eq!(other_session.watch.current(), Some(other_offer));

        manager.write("prompt", prompt.to_vec()).await.unwrap();
        let next = offers.recv_timeout(Duration::from_secs(15)).unwrap().unwrap();
        assert_ne!(next.id, offer.id);
        manager.disconnect_all().await;
        assert_eq!(offers.recv_timeout(Duration::from_secs(15)).unwrap(), None);
        assert_eq!(other_offers.recv_timeout(Duration::from_secs(15)).unwrap(), None);
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shell_roundtrip_tofu_and_auth_failures() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let known_hosts = dir.path().join("app").join("known_hosts");
        let manager = Arc::new(SshManager::new());

        // 1. First connection: key learned, shell works, clean close.
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "p1".into(),
                params(&sshd, &sshd.client_key, known_hosts.clone()),
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connecting));
        let new_key = wait_status(&rx, |s| matches!(s, SessionStatus::NewHostKey { .. }));
        assert!(
            matches!(new_key, SessionStatus::NewHostKey { ref fingerprint, .. } if fingerprint.starts_with("SHA256:"))
        );
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        assert!(manager.is_connected("p1"));
        assert!(manager
            .connect(
                "p1".into(),
                params(&sshd, &sshd.client_key, known_hosts.clone()),
                Arc::new(TestSink(std_mpsc::channel().0))
            )
            .is_err());

        manager
            .write("p1", b"printf 'A%sB\\n' _OK_\n".to_vec())
            .await
            .unwrap();
        let out = wait_output(&rx, "A_OK_B");
        assert!(out.contains("A_OK_B"));
        manager.resize("p1", 120, 40).await.unwrap();
        manager.write("p1", b"stty size\n".to_vec()).await.unwrap();
        wait_output(&rx, "40 120");

        manager.disconnect("p1").await;
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!manager.is_connected("p1"));
        assert!(known_hosts.is_file());

        // 2. Second connection: key already known, no NewHostKey notice.
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "p2".into(),
                params(&sshd, &sshd.client_key, known_hosts.clone()),
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        let s = wait_status(&rx, |s| {
            matches!(
                s,
                SessionStatus::Connected | SessionStatus::NewHostKey { .. }
            )
        });
        assert!(matches!(s, SessionStatus::Connected));
        manager.disconnect("p2").await;
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));

        // 3. Wrong key: authentication failure surfaces as an error status.
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "p3".into(),
                params(&sshd, &sshd.other_key, known_hosts.clone()),
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        let err = loop {
            if let Ev::Status(SessionStatus::Error { message }) =
                rx.recv_timeout(Duration::from_secs(15)).unwrap()
            {
                break message;
            }
        };
        assert!(err.contains("authentication failed"), "{err}");

        // 4. Host key changed: swap the recorded key for a different one.
        let other_pub = std::fs::read_to_string(dir.path().join("other_key.pub")).unwrap();
        std::fs::write(
            &known_hosts,
            format!("[127.0.0.1]:{} {}", sshd.port, other_pub),
        )
        .unwrap();
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "p4".into(),
                params(&sshd, &sshd.client_key, known_hosts.clone()),
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        let changed = loop {
            if let Ev::Status(s @ SessionStatus::HostKeyChanged { .. }) =
                rx.recv_timeout(Duration::from_secs(15)).unwrap()
            {
                break s;
            }
        };
        assert!(
            matches!(&changed, SessionStatus::HostKeyChanged { host, port, fingerprint }
                if host == "127.0.0.1" && *port == sshd.port && fingerprint.starts_with("SHA256:")),
            "{changed:?}"
        );

        // Forgetting the pin lets the next connection learn the real key.
        assert_eq!(
            crate::knownhosts::forget(&known_hosts, "127.0.0.1", sshd.port).unwrap(),
            1
        );
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "p5".into(),
                params(&sshd, &sshd.client_key, known_hosts.clone()),
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::NewHostKey { .. }));
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager.disconnect("p5").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn certificates_authenticate_keys_the_server_does_not_list() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let Some(cert) = sshd.other_cert.clone() else {
            eprintln!("skipping: ssh-keygen could not sign a certificate");
            return;
        };
        let known_hosts = dir.path().join("kh");
        // Without its certificate the key is refused...
        let plain = target(&sshd, &sshd.other_key, known_hosts.clone());
        assert!(matches!(open_client(&plain, None).await, Err(SshError::AuthFailed { .. })));
        // ...with it, the server's CA vouches for the key.
        let mut with_cert = plain.clone();
        with_cert.auth = AuthMethod::PrivateKey {
            private_key: sshd.other_key.clone(),
            passphrase: None,
            certificate: Some(cert.clone()),
        };
        open_client(&with_cert, None).await.expect("certificate login");

        // The Key Manager accepts it for the matching key only.
        let other_pub = std::fs::read_to_string(dir.path().join("other_key.pub")).unwrap();
        let client_pub = std::fs::read_to_string(dir.path().join("client_key.pub")).unwrap();
        assert!(crate::keys::check_certificate(&cert, &other_pub).unwrap().contains(&sshd.user));
        assert!(crate::keys::check_certificate(&cert, &client_pub).is_err());
    }

    /// Records every question and answers from a script.
    struct Scripted {
        asked: Mutex<Vec<HostKeyQuestion>>,
        trust_unknown: bool,
        replace_changed: bool,
    }
    impl HostKeyPrompter for Scripted {
        fn ask(&self, q: HostKeyQuestion) -> BoxFuture<bool> {
            let yes = if q.previous.is_some() { self.replace_changed } else { self.trust_unknown };
            self.asked.lock().unwrap().push(q);
            Box::pin(async move { yes })
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unknown_and_changed_keys_need_explicit_trust() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let known_hosts = dir.path().join("kh");
        let with = |p: Arc<Scripted>| {
            let mut t = target(&sshd, &sshd.client_key, known_hosts.clone());
            t.host_keys = HostKeyPolicy {
                store: Arc::new(FileHostKeys(known_hosts.clone())),
                prompter: Some(p),
            };
            t
        };
        let script = |trust_unknown, replace_changed| {
            Arc::new(Scripted { asked: Mutex::new(vec![]), trust_unknown, replace_changed })
        };

        // Declined: nothing stored, connection refused.
        let p = script(false, false);
        let err = open_client(&with(p.clone()), None).await.err().expect("refused");
        assert!(matches!(err, SshError::HostKeyUnknown { .. }), "{err}");
        assert!(p.asked.lock().unwrap()[0].fingerprint.starts_with("SHA256:"));
        assert!(!known_hosts.exists());

        // No prompter at all (background job): refused without guessing.
        let mut t = with(p.clone());
        t.host_keys.prompter = None;
        assert!(matches!(open_client(&t, None).await, Err(SshError::HostKeyUnknown { .. })));

        // Accepted: stored and connected; next time nobody is asked.
        let p = script(true, false);
        open_client(&with(p.clone()), None).await.unwrap();
        let p2 = script(false, false);
        open_client(&with(p2.clone()), None).await.unwrap();
        assert!(p2.asked.lock().unwrap().is_empty());

        // Changed: the question carries the old fingerprint; cancel refuses,
        // replace connects and re-pins.
        let other_pub = std::fs::read_to_string(dir.path().join("other_key.pub")).unwrap();
        std::fs::write(&known_hosts, format!("[127.0.0.1]:{} {}", sshd.port, other_pub)).unwrap();
        let old_fp = PublicKey::from_openssh(other_pub.trim()).unwrap().fingerprint(HashAlg::Sha256).to_string();
        let p = script(true, false);
        assert!(matches!(open_client(&with(p.clone()), None).await, Err(SshError::HostKeyChanged { .. })));
        let q = p.asked.lock().unwrap()[0].clone();
        assert_eq!(q.previous.unwrap().fingerprint, old_fp);
        let p = script(false, true);
        open_client(&with(p), None).await.unwrap();
        let p = script(false, false);
        open_client(&with(p.clone()), None).await.unwrap();
        assert!(p.asked.lock().unwrap().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn x11_reaches_the_local_display_only_when_enabled() {
        use std::process::{Command, Stdio};
        let dir = tempfile::TempDir::new().unwrap();
        let tools = ["Xvfb", "xauth", "xkbcomp"].iter().all(|t| {
            Command::new("sh")
                .args(["-c", &format!("command -v {t}")])
                .stdout(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        });
        if !tools {
            eprintln!("skipping: needs Xvfb, xauth and xkbcomp");
            return;
        }
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };

        // A private X server that only accepts our real cookie.
        let n = (90..200)
            .find(|n| {
                !std::path::Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
                    && !std::path::Path::new(&format!("/tmp/.X{n}-lock")).exists()
            })
            .unwrap();
        let display = format!(":{n}");
        let xauthority = dir.path().join("Xauthority");
        let cookie = crate::x11::hex_encode(&crate::x11::fake_cookie());
        let added = Command::new("xauth")
            .arg("-f")
            .arg(&xauthority)
            .args(["add", &display, ".", &cookie])
            .status()
            .unwrap()
            .success();
        assert!(added);
        let mut xvfb = Command::new("Xvfb")
            .arg(&display)
            .arg("-auth")
            .arg(&xauthority)
            .args(["-nolisten", "tcp"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let sock = format!("/tmp/.X11-unix/X{n}");
        for _ in 0..100 {
            if std::path::Path::new(&sock).exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        std::env::set_var("DISPLAY", &display);
        std::env::set_var("XAUTHORITY", &xauthority);

        // The real cookie was read and differs from what the server gets.
        let setup = crate::x11::X11Setup::from_env().unwrap();
        assert_eq!(
            setup.real.as_deref().map(crate::x11::hex_encode),
            Some(cookie.clone())
        );
        assert_ne!(setup.real.as_deref(), Some(setup.fake.as_slice()));

        let manager = Arc::new(SshManager::new());
        let kh = dir.path().join("kh");
        let run = |pane: &'static str, x11: bool| {
            let mut t = target(&sshd, &sshd.client_key, kh.clone());
            t.forward_x11 = x11;
            let (tx, rx) = std_mpsc::channel();
            manager
                .connect(
                    pane.into(),
                    ConnectParams {
                        target: t,
                        cols: 120,
                        rows: 24,
                        sudo: None,
                    },
                    Arc::new(TestSink(tx)),
                )
                .unwrap();
            rx
        };

        // Remote xkbcomp reads the keymap from $DISPLAY: through the tunnel,
        // with the fake cookie swapped for the real one on the way.
        let rx = run("x1", true);
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager
            .write(
                "x1",
                format!(
                    "xkbcomp -w0 \"$DISPLAY\" {}/km.xkb >/dev/null 2>&1; echo XRC=$?\n",
                    dir.path().display()
                )
                .into_bytes(),
            )
            .await
            .unwrap();
        wait_output(&rx, "XRC=0");
        assert!(dir.path().join("km.xkb").exists());
        manager.disconnect("x1").await;

        // Without X11, the remote shell has no DISPLAY at all.
        let rx = run("x2", false);
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager
            .write("x2", b"echo D=[${DISPLAY:-none}]\n".to_vec())
            .await
            .unwrap();
        wait_output(&rx, "D=[none]");
        manager.disconnect("x2").await;

        let _ = xvfb.kill();
        let _ = xvfb.wait();
    }

    /// Tests that point `SSH_AUTH_SOCK` at their own agent take turns: it is one variable for the whole process.
    static AGENT_ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn agent_is_forwarded_only_when_enabled() {
        use std::process::{Command, Stdio};
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        // A private agent holding the test key, so the result doesn't depend
        // on whatever agent the developer has running.
        let sock = dir.path().join("agent.sock");
        let Ok(mut agent) = Command::new("ssh-agent")
            .args(["-D", "-a"])
            .arg(&sock)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            eprintln!("skipping: no ssh-agent");
            return;
        };
        for _ in 0..50 {
            if sock.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let added = Command::new("ssh-add")
            .env("SSH_AUTH_SOCK", &sock)
            .arg(dir.path().join("client_key"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !added {
            let _ = agent.kill();
            eprintln!("skipping: ssh-add failed");
            return;
        }
        std::env::set_var("SSH_AUTH_SOCK", &sock);

        let manager = Arc::new(SshManager::new());
        let kh = dir.path().join("kh");

        let mut forwarded = target(&sshd, &sshd.client_key, kh.clone());
        forwarded.forward_agent = true;
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "fa".into(),
                ConnectParams {
                    target: forwarded,
                    cols: 120,
                    rows: 24,
                    sudo: None,
                },
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager
            .write("fa", b"ssh-add -l; echo DONE$((1+1))\n".to_vec())
            .await
            .unwrap();
        let out = wait_output(&rx, "DONE2");
        assert!(out.contains("SHA256:"), "remote should see the key: {out}");
        manager.disconnect("fa").await;

        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "na".into(),
                ConnectParams {
                    target: target(&sshd, &sshd.client_key, kh),
                    cols: 120,
                    rows: 24,
                    sudo: None,
                },
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        // Exit code 2 means ssh-add could not reach an agent at all.
        manager
            .write("na", b"ssh-add -l >/dev/null 2>&1; echo RC=$?\n".to_vec())
            .await
            .unwrap();
        wait_output(&rx, "RC=2");
        manager.disconnect("na").await;
        let _ = agent.kill();
    }

    /// Offers one key and records where each approval request came from.
    struct VaultStub {
        key: russh::keys::PrivateKey,
        origins: Mutex<Vec<Option<String>>>,
    }
    impl crate::agent::Backend for VaultStub {
        fn identities(&self) -> Vec<crate::agent::Offered> {
            vec![crate::agent::Offered { public: self.key.public_key().clone(), comment: "sshvault:test".into() }]
        }
        fn private(&self, _: &PublicKey) -> Option<russh::keys::PrivateKey> {
            Some(self.key.clone())
        }
        fn approve(&self, _: &PublicKey, _: &str, origin: Option<&str>) -> crate::agent::BoxFuture<bool> {
            self.origins.lock().unwrap().push(origin.map(str::to_string));
            Box::pin(async { true })
        }
    }

    /// A hardware key is only reachable through the agent. The agent here answers the way OpenSSH's does for a
    /// FIDO2 key, and a real `sshd` checks the signature.
    #[cfg(unix)]
    fn hardware_agent(dir: &std::path::Path, keys: Vec<crate::sysagent::testutil::Held>) {
        use std::io::Write;
        let mut authorized = std::fs::OpenOptions::new().append(true).open(dir.join("authorized_keys")).unwrap();
        for k in keys.iter().filter(|k| !matches!(k, crate::sysagent::testutil::Held::Unknown)) {
            authorized.write_all(k.authorized_line().as_bytes()).unwrap();
        }
        let sock = dir.join("hw.sock");
        crate::sysagent::testutil::serve(&sock, keys);
        crate::sysagent::set_socket(None);
        std::env::set_var("SSH_AUTH_SOCK", &sock);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_security_key_in_the_agent_logs_in_past_keys_that_cannot() {
        use crate::sysagent::testutil::Held;
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        // In the agent's order: a key type nobody can read, a security key that is never touched, and the one that
        // is touched after a moment. The server would accept either security key.
        let Held::SecurityKey { pair, .. } = Held::security_key() else { unreachable!() };
        let untouched = Held::SecurityKey { pair, touch: false, delay: Duration::ZERO };
        let Held::SecurityKey { pair, .. } = Held::security_key() else { unreachable!() };
        let touched = Held::SecurityKey { pair, touch: true, delay: Duration::from_millis(1800) };
        hardware_agent(dir.path(), vec![Held::Unknown, untouched, touched]);

        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.auth = AuthMethod::Agent;
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let hear = Arc::clone(&said);
        t.set_notice(Arc::new(move |m: &str| hear.lock().unwrap().push(m.to_string())));

        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("hw".into(), ConnectParams { target: t, cols: 80, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager.write("hw", b"echo HW$((20+3))\n".to_vec()).await.unwrap();
        wait_output(&rx, "HW23");
        manager.disconnect("hw").await;

        // The key that took a while was announced. (A slow machine may also announce the one that answered "no".)
        let said = said.lock().unwrap();
        assert!(said.iter().any(|m| m.contains("security key") && m.contains("touch it") && m.contains("key-2")), "{said:?}");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_ordinary_key_in_the_agent_still_logs_in_and_says_nothing() {
        use crate::sysagent::testutil::Held;
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        hardware_agent(dir.path(), vec![Held::plain()]);
        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.auth = AuthMethod::Agent;
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let hear = Arc::clone(&said);
        t.set_notice(Arc::new(move |m: &str| hear.lock().unwrap().push(m.to_string())));
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("pl".into(), ConnectParams { target: t, cols: 80, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager.disconnect("pl").await;
        assert!(said.lock().unwrap().is_empty(), "a key that signs at once needs no notice");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_security_key_nobody_touches_is_named_in_the_error() {
        use crate::sysagent::testutil::Held;
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let Held::SecurityKey { pair, .. } = Held::security_key() else { unreachable!() };
        hardware_agent(dir.path(), vec![Held::SecurityKey { pair, touch: false, delay: Duration::ZERO }]);

        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.auth = AuthMethod::Agent;
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("hw2".into(), ConnectParams { target: t, cols: 80, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        let SessionStatus::Error { message } = wait_status(&rx, |s| matches!(s, SessionStatus::Error { .. })) else { unreachable!() };
        assert!(message.contains("would not sign with \"key-0\"") && message.contains("touch it"), "{message}");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_agent_with_only_unreadable_keys_has_no_usable_keys() {
        use crate::sysagent::testutil::Held;
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        hardware_agent(dir.path(), vec![Held::Unknown]);
        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.auth = AuthMethod::Agent;
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("hw3".into(), ConnectParams { target: t, cols: 80, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        let SessionStatus::Error { message } = wait_status(&rx, |s| matches!(s, SessionStatus::Error { .. })) else { unreachable!() };
        assert!(message.contains("no usable keys"), "{message}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn forwarded_agent_can_be_the_vault_agent() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let key = russh::keys::PrivateKey::from_openssh(&sshd.client_key).unwrap();
        let stub = Arc::new(VaultStub { key: key.clone(), origins: Mutex::new(vec![]) });
        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.forward_agent = true;
        t.agent_backend = Some(stub.clone());

        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect("va".into(), ConnectParams { target: t, cols: 160, rows: 24, sudo: None }, Arc::new(TestSink(tx)))
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        // The remote sees the vault key, and can log back in with it
        // (a hop from the server to itself), which needs a signature.
        let cmd = format!(
            "ssh-add -L | grep -c sshvault:test; ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -p {} 127.0.0.1 echo HOP$((2+2)) 2>/dev/null; echo DONE$((1+1))\n",
            sshd.port
        );
        manager.write("va", cmd.into_bytes()).await.unwrap();
        let out = wait_output(&rx, "DONE2");
        assert!(out.contains("HOP4"), "second hop signed through the vault agent: {out}");
        let origins = stub.origins.lock().unwrap().clone();
        assert!(!origins.is_empty());
        assert!(origins.iter().all(|o| o.as_deref() == Some(&*format!("127.0.0.1:{}", sshd.port))), "{origins:?}");
        manager.disconnect("va").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shell_through_one_and_two_jump_hosts() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let kh = dir.path().join("kh");
        let direct = target(&sshd, &sshd.client_key, kh.clone());
        // The test server doubles as its own bastion: the final hop is dialled
        // from inside the jump, so it must use an address the jump can reach.
        let mut via_one = direct.clone();
        via_one.jump = Some(Box::new(direct.clone()));
        let mut via_two = direct.clone();
        via_two.jump = Some(Box::new(via_one.clone()));

        let (client, learned) = open_client(&via_one, None).await.unwrap();
        // Both hops share host:port, so the key is learned once, at the jump.
        assert_eq!(learned.len(), 1);
        assert_eq!(
            client.jump_hosts(),
            vec![format!("127.0.0.1:{}", sshd.port)]
        );
        client.close().await;

        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager
            .connect(
                "j2".into(),
                ConnectParams {
                    target: via_two,
                    cols: 80,
                    rows: 24,
                    sudo: None,
                },
                Arc::new(TestSink(tx)),
            )
            .unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager
            .write("j2", b"echo J$((1+1))MP\n".to_vec())
            .await
            .unwrap();
        wait_output(&rx, "J2MP");
        manager.disconnect("j2").await;
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));

        // Destination unreachable from the jump names the jump in the error.
        let dead_port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut unreachable = direct.clone();
        unreachable.port = dead_port;
        unreachable.jump = Some(Box::new(direct.clone()));
        let err = open_client(&unreachable, None)
            .await
            .err()
            .expect("should fail");
        assert!(matches!(err, SshError::JumpUnreachable { .. }), "{err}");
        assert!(err.to_string().contains("could not reach"), "{err}");

        // Bad credentials on the jump are attributed to the jump.
        let mut bad_jump = direct.clone();
        bad_jump.jump = Some(Box::new(target(&sshd, &sshd.other_key, kh.clone())));
        let err = open_client(&bad_jump, None)
            .await
            .err()
            .expect("should fail");
        assert!(matches!(err, SshError::Jump { .. }), "{err}");
        assert!(err.to_string().contains("authentication failed"), "{err}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn closing_a_pane_that_is_still_connecting_ends_it_at_once_and_early_typing_is_kept() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let known_hosts = dir.path().join("app").join("known_hosts");
        let manager = Arc::new(SshManager::new());

        // A server that accepts the connection and never says a word.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let silent_port = silent.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let held = silent.accept().map(|(s, _)| s);
            std::thread::sleep(Duration::from_secs(8));
            drop(held);
        });
        let (tx, rx) = std_mpsc::channel();
        let mut p = params(&sshd, &sshd.client_key, known_hosts.clone());
        p.target.hostname = "127.0.0.1".into();
        p.target.port = silent_port;
        manager.connect("hung".into(), p, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connecting));
        tokio::time::sleep(Duration::from_millis(400)).await;
        let started = Instant::now();
        manager.disconnect("hung").await;
        // wait_status gives up after 15 s; the connect limit alone is 20 s, so this proves Close cut it short.
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        assert!(!manager.is_connected("hung"), "the pane is released");

        // Typing before the shell is up is not lost.
        let (tx, rx) = std_mpsc::channel();
        manager.connect("early".into(), params(&sshd, &sshd.client_key, known_hosts), Arc::new(TestSink(tx))).unwrap();
        manager.write("early", b"printf 'A%sB\\n' _EARLY_\n".to_vec()).await.unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        let out = wait_output(&rx, "A_EARLY_B");
        assert!(out.contains("A_EARLY_B"), "{out}");
        manager.disconnect("early").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_old_device_needs_the_older_algorithms_and_the_error_says_so() {
        let dir = tempfile::TempDir::new().unwrap();
        // A server that offers only what an old appliance would: SHA-1 key exchange, a CBC cipher, a SHA-1 MAC.
        let Some(sshd) = spawn_sshd_config(dir.path(), "KexAlgorithms diffie-hellman-group14-sha1\nCiphers aes128-cbc\nMACs hmac-sha1\n") else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let known_hosts = dir.path().join("app").join("known_hosts");
        let manager = Arc::new(SshManager::new());

        // As it is by default, it cannot connect, and the message says what to do.
        let (tx, rx) = std_mpsc::channel();
        manager.connect("old1".into(), params(&sshd, &sshd.client_key, known_hosts.clone()), Arc::new(TestSink(tx))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let message = loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).expect("an error status") {
                Ev::Status(SessionStatus::Error { message }) => break message,
                Ev::Status(SessionStatus::Connected) => panic!("connected without the older algorithms"),
                _ => {}
            }
        };
        assert!(message.contains("no key exchange method in common") && message.contains("diffie-hellman-group14-sha1") && message.contains("Allow older algorithms"), "{message}");

        // With the host's opt-in it connects, and the shell works.
        let (tx, rx) = std_mpsc::channel();
        let mut p = params(&sshd, &sshd.client_key, known_hosts);
        p.target.legacy_algorithms = true;
        manager.connect("old2".into(), p, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager.write("old2", b"printf 'A%sB\\n' _OLD_\n".to_vec()).await.unwrap();
        assert!(wait_output(&rx, "A_OLD_B").contains("A_OLD_B"));
        manager.disconnect("old2").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn every_hop_is_described_and_timed() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let direct = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        let mut via_one = direct.clone();
        via_one.jump = Some(Box::new(direct.clone()));
        let mut via_two = direct.clone();
        via_two.jump = Some(Box::new(via_one));

        let (client, _) = open_client(&via_two, None).await.unwrap();
        let hops = client.hops();
        assert_eq!(hops.len(), 3, "two jump hosts and the host itself");
        for h in hops {
            assert_eq!(h.label, format!("127.0.0.1:{}", sshd.port));
            assert_eq!(h.port, sshd.port);
            assert!(h.fingerprint.as_deref().is_some_and(|f| f.starts_with("SHA256:")), "{h:?}");
            assert!(h.algorithm.is_some());
            assert!(h.connected_at > 1_600_000_000);
        }
        assert_eq!(hops[0].fingerprint, hops[2].fingerprint, "the same server presents the same key at every hop");

        let rtts = client.probe_hops().await;
        assert_eq!(rtts.len(), 3);
        assert!(rtts.iter().all(|r| r.total_ms.is_some() && r.segment_ms.is_some()), "{rtts:?}");
        assert_eq!(rtts[0].segment_ms, rtts[0].total_ms, "the first link is the whole round trip");
        for pair in rtts.windows(2) {
            let (a, b) = (pair[0].total_ms.unwrap(), pair[1].total_ms.unwrap());
            assert_eq!(pair[1].segment_ms, Some(b.saturating_sub(a)));
        }
        client.close().await;

        // The manager answers by pane, and only once the pane is connected.
        let manager = Arc::new(SshManager::new());
        assert!(manager.hops("nope").is_empty());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("h1".into(), ConnectParams { target: direct, cols: 80, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        assert_eq!(manager.hops("h1").len(), 1);
        assert_eq!(manager.probe_hops("h1").await.len(), 1);
        manager.disconnect("h1").await;
    }

    struct Signatures {
        seen: Mutex<Vec<crate::agentgate::SignRequest>>,
        allow: std::sync::atomic::AtomicBool,
    }
    impl crate::agentgate::SignObserver for Signatures {
        fn signing(&self, r: crate::agentgate::SignRequest) -> crate::agent::BoxFuture<bool> {
            self.seen.lock().unwrap().push(r);
            let allow = self.allow.load(std::sync::atomic::Ordering::SeqCst);
            Box::pin(async move { allow })
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn forwarding_can_be_switched_off_on_and_timed_and_each_signature_is_seen() {
        use std::process::{Command, Stdio};
        let _env = AGENT_ENV.lock().await;
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let sock = dir.path().join("agent.sock");
        let Ok(mut agent) = Command::new("ssh-agent").args(["-D", "-a"]).arg(&sock).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
            eprintln!("skipping: no ssh-agent");
            return;
        };
        for _ in 0..50 {
            if sock.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let added = Command::new("ssh-add").env("SSH_AUTH_SOCK", &sock).arg(dir.path().join("client_key")).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if !added {
            let _ = agent.kill();
            eprintln!("skipping: ssh-add failed");
            return;
        }
        std::env::set_var("SSH_AUTH_SOCK", &sock);

        let signatures = Arc::new(Signatures { seen: Mutex::new(vec![]), allow: std::sync::atomic::AtomicBool::new(true) });
        let gate = crate::agentgate::AgentGate::new(true, Some(signatures.clone()));
        let mut t = target(&sshd, &sshd.client_key, dir.path().join("kh"));
        t.forward_agent = true;
        t.agent_gate = Some(gate.clone());

        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("g".into(), ConnectParams { target: t, cols: 160, rows: 24, sudo: None }, Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        assert!(Arc::ptr_eq(&manager.agent_gate("g").unwrap(), &gate), "the manager hands out the session's own gate");

        let hop = format!(
            "ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -p {} 127.0.0.1 echo HOP$((2+2)) 2>/dev/null || echo REFUSED",
            sshd.port
        );
        let run = |n: u32, cmd: String| {
            let manager = Arc::clone(&manager);
            async move {
                // END$((1*n)): the terminal echoes what is typed, so the marker only shows once the shell has computed it.
                manager.write("g", format!("{cmd}; echo END$((1*{n}))\n").into_bytes()).await.unwrap();
            }
        };

        // On: the remote lists the key, and signing for a second hop works and is seen.
        run(1, "ssh-add -l".into()).await;
        assert!(wait_output(&rx, "END1").contains("SHA256:"));
        assert!(signatures.seen.lock().unwrap().is_empty(), "listing keys is not a signature");
        run(2, hop.clone()).await;
        assert!(wait_output(&rx, "END2").contains("HOP4"));
        {
            let seen = signatures.seen.lock().unwrap();
            assert!(!seen.is_empty());
            assert!(seen.iter().all(|r| r.origin == format!("127.0.0.1:{}", sshd.port) && r.fingerprint.starts_with("SHA256:") && r.at > 1_600_000_000), "{seen:?}");
        }

        // Refusing at the observer stops the signature: the hop is denied.
        signatures.allow.store(false, std::sync::atomic::Ordering::SeqCst);
        run(3, hop.clone()).await;
        let out = wait_output(&rx, "END3");
        assert!(out.contains("REFUSED"), "the second hop was denied its signature: {out}");
        signatures.allow.store(true, std::sync::atomic::Ordering::SeqCst);

        // Off: the agent is out of reach, though the session carries on.
        gate.set(crate::agentgate::Request::Off);
        run(4, "ssh-add -l >/dev/null 2>&1; echo RC=$?".into()).await;
        let out = wait_output(&rx, "END4");
        // The socket is still there on the remote, but nothing answers behind it: ssh-add fails (1), it does not list.
        assert!(out.contains("RC=1") && !out.contains("SHA256:"), "no agent to reach: {out:?}");
        // On again: it is back.
        gate.set(crate::agentgate::Request::On);
        run(5, "ssh-add -l".into()).await;
        assert!(wait_output(&rx, "END5").contains("SHA256:"));

        // Timed: on now, off by itself a moment later.
        gate.set(crate::agentgate::Request::Timed(Duration::from_millis(1500)));
        run(6, "ssh-add -l".into()).await;
        assert!(wait_output(&rx, "END6").contains("SHA256:"));
        tokio::time::sleep(Duration::from_millis(2000)).await;
        run(7, "ssh-add -l >/dev/null 2>&1; echo RC=$?".into()).await;
        let out = wait_output(&rx, "END7");
        assert!(out.contains("RC=1") && !out.contains("SHA256:"), "the timed grant ran out: {out:?}");

        manager.disconnect("g").await;
        let _ = agent.kill();
    }

    fn knock_to(port: u16) -> crate::portknock::Knock {
        use crate::models::{KnockProtocol, KnockStep};
        crate::portknock::Knock {
            plan: crate::portknock::Plan { steps: vec![KnockStep { port, protocol: KnockProtocol::Tcp }], inter_knock_ms: 10, post_knock_ms: 0 },
            notify: None,
        }
    }

    /// The knock is sent before the hop is dialled, and a hop that can't then be reached still says so: the knock's
    /// progress is reported first, and the failure after it.
    #[tokio::test]
    async fn a_hop_with_a_knock_sends_it_before_dialling() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let knock_port = listener.local_addr().unwrap().port();
        let dead_port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let knocked = tokio::spawn(async move { tokio::time::timeout(std::time::Duration::from_secs(5), listener.accept()).await.is_ok() });

        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let l2 = Arc::clone(&lines);
        let mut target = testutil_target();
        target.hostname = "127.0.0.1".into();
        target.port = dead_port;
        let mut k = knock_to(knock_port);
        k.notify = Some(Arc::new(move |s: &str| l2.lock().unwrap().push(s.to_string())));
        target.knock = Some(k);

        let err = open_client(&target, None).await.err().expect("nothing listens on the SSH port");
        assert!(!matches!(err, SshError::Knock(_)), "the knock itself worked: {err}");
        assert!(knocked.await.unwrap(), "the listener never saw the knock");
        let lines = lines.lock().unwrap().clone();
        assert!(lines.first().is_some_and(|l| l.starts_with("Sending port knock sequence to 127.0.0.1 (1/1:")), "{lines:?}");
        assert!(lines.last().is_some_and(|l| l.contains("completed")), "{lines:?}");
    }

    #[test]
    fn knock_progress_reaches_every_hop_of_a_chain() {
        let mut outer = testutil_target();
        outer.knock = Some(knock_to(7000));
        let mut inner = testutil_target();
        inner.knock = Some(knock_to(8000));
        inner.jump = Some(Box::new(outer));
        inner.set_knock_notify(Arc::new(|_| {}));
        assert!(inner.knock.as_ref().unwrap().notify.is_some());
        assert!(inner.jump.as_ref().unwrap().knock.as_ref().unwrap().notify.is_some());
    }

    /// A tunnel and a terminal to the same host are separate connections: closing the terminal leaves the tunnel
    /// carrying data, and stopping the tunnel leaves the terminal working.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn closing_a_terminal_does_not_stop_a_tunnel_and_stopping_a_tunnel_does_not_close_a_terminal() {
        use crate::forward::{ForwardManager, ForwardStatus, StatusSink};
        use crate::models::ForwardKind;
        use std::io::{Read, Write};

        struct Statuses(std_mpsc::Sender<ForwardStatus>);
        impl StatusSink for Statuses {
            fn status(&self, _: uuid::Uuid, s: ForwardStatus) {
                let _ = self.0.send(s);
            }
        }

        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let known_hosts = dir.path().join("app").join("known_hosts");
        // A plain echo service for the tunnel to reach.
        let echo = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let echo_port = echo.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in echo.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut c = conn;
                    let mut buf = [0u8; 64];
                    while let Ok(n) = c.read(&mut buf) {
                        if n == 0 || c.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                });
            }
        });
        let through = |port: u16, msg: &'static [u8]| async move {
            tokio::task::spawn_blocking(move || {
                let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
                c.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
                c.write_all(msg).ok()?;
                let mut buf = vec![0u8; msg.len()];
                c.read_exact(&mut buf).ok()?;
                Some(buf)
            })
            .await
            .unwrap()
        };

        let p = params(&sshd, &sshd.client_key, known_hosts.clone());
        let forwards = Arc::new(ForwardManager::new());
        let (stx, srx) = std_mpsc::channel();
        let rule = uuid::Uuid::new_v4();
        forwards.start(rule, p.target.clone(), ForwardKind::Local { bind_addr: "127.0.0.1".into(), bind_port: 0, dest_host: "127.0.0.1".into(), dest_port: echo_port }, Arc::new(Statuses(stx))).unwrap();
        let port = loop {
            match srx.recv_timeout(Duration::from_secs(15)).expect("the tunnel reports") {
                ForwardStatus::Active { port } => break port,
                ForwardStatus::Error { message } => panic!("{message}"),
                _ => {}
            }
        };
        assert_eq!(through(port, b"one").await.as_deref(), Some(&b"one"[..]));

        // A terminal to the same host, opened and then closed.
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("term".into(), params(&sshd, &sshd.client_key, known_hosts.clone()), Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        manager.disconnect("term").await;
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));
        assert!(!manager.is_connected("term"));
        assert!(forwards.is_running(rule), "closing the terminal must not stop the tunnel");
        assert_eq!(through(port, b"two").await.as_deref(), Some(&b"two"[..]), "and the tunnel still carries data");

        // The other way round: a second terminal survives the tunnel being stopped.
        let (tx, rx) = std_mpsc::channel();
        manager.connect("term2".into(), params(&sshd, &sshd.client_key, known_hosts), Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        forwards.stop_and_wait(rule, Duration::from_secs(5)).await;
        assert!(through(port, b"three").await.is_none(), "the stopped tunnel no longer listens");
        assert!(manager.is_connected("term2"), "stopping the tunnel must not close the terminal");
        manager.write("term2", b"printf 'A%sB\\n' _ALIVE_\n".to_vec()).await.unwrap();
        let out = wait_output(&rx, "A_ALIVE_B");
        assert!(out.contains("A_ALIVE_B"), "{out}");
        manager.disconnect("term2").await;
    }

    /// Run `lines` in a fresh terminal and return how the session ended.
    async fn ended_after(sshd: &Sshd, dir: &std::path::Path, name: &str, lines: &[&str]) -> SessionStatus {
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect(name.into(), params(sshd, &sshd.client_key, dir.join("kh")), Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        for line in lines {
            manager.write(name, format!("{line}\n").into_bytes()).await.unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn typing_exit_ends_the_session_for_good() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let end = ended_after(&sshd, dir.path(), "exit", &["exit 0"]).await;
        assert_eq!(end, SessionStatus::Disconnected { code: Some(0), ended: true });
        let end = ended_after(&sshd, dir.path(), "exit-7", &["exit 7"]).await;
        assert_eq!(end, SessionStatus::Disconnected { code: Some(7), ended: true });
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exit_from_a_nested_shell_only_leaves_that_shell() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        // The inner `exit` must not end the session; the outer one must, and as a finished session.
        let manager = Arc::new(SshManager::new());
        let (tx, rx) = std_mpsc::channel();
        manager.connect("nested".into(), params(&sshd, &sshd.client_key, dir.path().join("kh")), Arc::new(TestSink(tx))).unwrap();
        wait_status(&rx, |s| matches!(s, SessionStatus::Connected));
        // One line at a time: a shell that starts may discard typeahead.
        for line in ["sh", "exit", "printf 'A%sB\\n' _STILL_"] {
            manager.write("nested", format!("{line}\n").into_bytes()).await.unwrap();
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let out = wait_output(&rx, "A_STILL_B");
        assert!(out.contains("A_STILL_B"), "{out}");
        assert!(manager.is_connected("nested"));
        // A bare `exit` returns the status of the last command, which is not what this test is about.
        manager.write("nested", b"exit 0\n".to_vec()).await.unwrap();
        let end = wait_status(&rx, |s| matches!(s, SessionStatus::Disconnected { .. }));
        assert_eq!(end, SessionStatus::Disconnected { code: Some(0), ended: true });
    }

    /// Moving a terminal to another window must not touch the session: the same connection, the same shell, the command
    /// that was running keeps running, and its output arrives at the new window in order with nothing missing or repeated.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn handing_a_running_terminal_to_another_window_keeps_the_session_and_the_command() {
        use crate::commands::terminal_windows::PaneOut;
        use std::sync::Mutex;
        use tauri::ipc::{Channel, InvokeResponseBody};

        struct HandoverSink(Arc<PaneOut>, std_mpsc::Sender<SessionStatus>);
        impl TermSink for HandoverSink {
            fn data(&self, bytes: &[u8]) {
                self.0.send(bytes);
            }
            fn status(&self, status: SessionStatus) {
                self.0.set_status(status.clone());
                let _ = self.1.send(status);
            }
        }
        fn channel() -> (Channel<InvokeResponseBody>, Arc<Mutex<Vec<u8>>>) {
            let got = Arc::new(Mutex::new(Vec::new()));
            let g = got.clone();
            let ch = Channel::new(move |body| {
                if let InvokeResponseBody::Raw(b) = body {
                    g.lock().unwrap().extend(b);
                }
                Ok(())
            });
            (ch, got)
        }
        let ticks = |bytes: &Arc<Mutex<Vec<u8>>>| -> Vec<u32> {
            let text = String::from_utf8_lossy(&bytes.lock().unwrap()).into_owned();
            // Every "TICK-<n>" the loop printed (the echo of the typed command has "TICK-$i", which has no number).
            text.split("TICK-").skip(1).filter_map(|f| f.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()).collect()
        };
        async fn until(what: &str, mut ok: impl FnMut() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !ok() {
                assert!(Instant::now() < deadline, "timed out waiting for {what}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        let manager = Arc::new(SshManager::new());
        let (old_ch, old_got) = channel();
        let out = Arc::new(PaneOut::new(old_ch));
        let (stx, srx) = std_mpsc::channel();
        manager.connect("moving".into(), params(&sshd, &sshd.client_key, dir.path().join("kh")), Arc::new(HandoverSink(out.clone(), stx))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !matches!(srx.recv_timeout(Duration::from_secs(1)), Ok(SessionStatus::Connected)) {
            assert!(Instant::now() < deadline, "never connected");
        }
        manager.write("moving", b"i=0; while true; do i=$((i+1)); echo TICK-$i; sleep 0.05; done\n".to_vec()).await.unwrap();
        until("the command to be running", || ticks(&old_got).len() >= 5).await;

        // The other window takes the terminal over.
        let (new_ch, new_got) = channel();
        let attached = out.attach(new_ch);
        assert!(matches!(attached.status, Some(SessionStatus::Connected)));
        let seen_before = ticks(&old_got);
        until("the command to keep running in the new window", || ticks(&new_got).len() >= seen_before.len() + 10).await;

        // One session, one connection; the loop was never restarted, so its numbers run on without a gap or a repeat.
        assert_eq!(manager.sessions.lock().unwrap().len(), 1);
        assert!(manager.is_connected("moving"));
        let after = ticks(&new_got);
        assert_eq!(after.first(), Some(&1), "the new window has the output from the start");
        assert!(after.windows(2).all(|w| w[1] == w[0] + 1), "no missing or repeated output: {after:?}");
        let before = ticks(&old_got);
        assert!(after.starts_with(&before) || before.starts_with(&after[..before.len().min(after.len())]), "the old window saw the same stream up to the switch");

        // The new window types into the same shell, and resizes it.
        manager.write("moving", b"\x03".to_vec()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        manager.resize("moving", 100, 30).await.unwrap();
        manager.write("moving", b"printf 'A%sB\\n' _TYPED_; stty size\n".to_vec()).await.unwrap();
        until("the typed command's output", || String::from_utf8_lossy(&new_got.lock().unwrap()).contains("A_TYPED_B")).await;
        until("the new size", || String::from_utf8_lossy(&new_got.lock().unwrap()).contains("30 100")).await;
        // Nothing of this reached the old window after the switch.
        assert!(!String::from_utf8_lossy(&old_got.lock().unwrap()).contains("A_TYPED_B"));

        manager.disconnect("moving").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn leaving_tmux_and_then_the_shell_is_an_ordinary_exit() {
        let dir = tempfile::TempDir::new().unwrap();
        let Some(sshd) = spawn_sshd(dir.path()) else {
            eprintln!("skipping: no usable sshd on this machine");
            return;
        };
        if std::process::Command::new("tmux").arg("-V").output().is_err() {
            eprintln!("skipping: no tmux on this machine");
            return;
        }
        // A private tmux socket, so the test never touches the person's own sessions.
        let sock = dir.path().join("tmux.sock");
        let new = format!("tmux -S {} -f /dev/null new-session", sock.display());
        let end = ended_after(&sshd, dir.path(), "tmux", &[&new, "printf 'A%sB\\n' _IN_TMUX_", "exit", "exit 0"]).await;
        assert_eq!(end, SessionStatus::Disconnected { code: Some(0), ended: true });
    }
}

//! Domain types stored in the vault. These are the *payloads* of
//! [`crate::vault::Record`]; the record wrapper supplies `id` / `updated_at`.
//!
//! A `Host` never embeds credentials. It references an `Identity` by UUID, so
//! one key or password can be shared by many hosts and rotated in one place.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How to authenticate when connecting with an [`Identity`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthMethod {
    /// Plain password authentication.
    Password { password: String },
    /// Private key in PEM / OpenSSH format, optionally passphrase-protected.
    /// Stored credentials reference the Key Manager instead ([`AuthMethod::Key`]);
    /// this form remains for connection targets and older records.
    PrivateKey {
        private_key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passphrase: Option<String>,
        /// OpenSSH certificate for this key, if the server uses a CA.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        certificate: Option<String>,
    },
    /// A key from the Key Manager (the `keys` collection).
    Key { key_id: Uuid },
    /// A key file on *this* computer, referenced by path rather than copied
    /// into the vault. Other devices need the same file at the same path.
    KeyFile {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passphrase: Option<String>,
    },
    /// Defer to a running ssh-agent on the local machine.
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub label: String,
    pub username: String,
    pub auth: AuthMethod,
    #[serde(default)]
    pub notes: String,
    /// Set when the credentials were entered in a host's own form rather
    /// than created in the Keychain. Such an identity belongs to that host:
    /// it is updated from the host form and removed with the host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_host: Option<Uuid>,
    /// Secret for one-time codes (Base32, or the `otpauth://` link from the QR code). Only used when two-factor codes
    /// are switched on for the computer that connects; see `totp`. Kept out of the webview like the other secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp: Option<String>,
}

impl Identity {
    /// A copy safe to hand to the webview for lists and live updates: the
    /// auth *type* survives, the password / key / passphrase do not.
    pub fn redacted(&self) -> Self {
        let auth = match &self.auth {
            AuthMethod::Password { .. } => AuthMethod::Password {
                password: String::new(),
            },
            // Certificates are public; keep them so the form can show one.
            AuthMethod::PrivateKey { certificate, .. } => AuthMethod::PrivateKey {
                private_key: String::new(),
                passphrase: None,
                certificate: certificate.clone(),
            },
            AuthMethod::Key { key_id } => AuthMethod::Key { key_id: *key_id },
            AuthMethod::KeyFile { path, passphrase } => AuthMethod::KeyFile {
                path: path.clone(),
                // Present-but-hidden, like SshKey::redacted.
                passphrase: passphrase.as_ref().map(|_| String::new()),
            },
            AuthMethod::Agent => AuthMethod::Agent,
        };
        Self {
            auth,
            // Present-but-hidden, like a key file's passphrase: the form can tell one is saved.
            totp: self.totp.as_ref().map(|_| String::new()),
            ..self.clone()
        }
    }
}

/// How to open an FTP host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtpOptions {
    #[serde(default)]
    pub tls: crate::files::ftp::FtpTls,
    /// Sign in as `anonymous` instead of with a credential.
    #[serde(default)]
    pub anonymous: bool,
    /// SHA-256 of the server's certificate, trusted on first use. Empty until pinned.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cert_sha256: String,
}

/// How to open a Remote Desktop host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RdpOptions {
    /// Windows domain; empty when the account is local or the user name carries it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub domain: String,
    /// Desktop size in pixels; 0 means "fit the tab".
    #[serde(default)]
    pub width: u16,
    #[serde(default)]
    pub height: u16,
    /// 16 or 32 bits per pixel.
    #[serde(default = "default_color_depth")]
    pub color_depth: u8,
    #[serde(default)]
    pub security: crate::rdp::Security,
    /// SHA-256 of the server's certificate, trusted on first use. Empty until pinned.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cert_sha256: String,
}

fn default_color_depth() -> u8 {
    32
}

impl Default for RdpOptions {
    fn default() -> Self {
        Self { domain: String::new(), width: 0, height: 0, color_depth: 32, security: crate::rdp::Security::Auto, cert_sha256: String::new() }
    }
}

/// A terminal's look on one host. Anything left empty follows the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalProfile {
    /// Id of a built-in or imported terminal theme; empty follows the settings.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub theme: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrollback: Option<u32>,
}

/// One step of a host's "wait for this, then send that".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectStep {
    pub wait: String,
    pub send: String,
    /// How long to wait for it before giving up on the rest (default 30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u32>,
}

/// What an import knew about a host when it made it. A refresh changes a field only while it still has this value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSource {
    /// "aws", "gcp", "azure", "digitalocean", "hetzner", "tailscale", "kubernetes", "terraform", "scan".
    pub provider: String,
    /// The provider's own name for the machine (an instance id, a node name).
    pub id: String,
    /// Which part of the provider it was listed from (a region, a project, a context), so a refresh of one
    /// doesn't report the others as gone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scope: String,
    /// The address and label as imported.
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub label: String,
}

/// A VNC host's settings. `hostname` and `port` (5900 and up) say where the VNC server is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VncOptions {
    /// Reach the server through an SSH connection to the same machine (with the host's credentials, jump host
    /// and proxy), so the VNC password and the picture are not sent in the clear. On by default.
    #[serde(default = "yes")]
    pub ssh_tunnel: bool,
    /// The SSH port, when tunnelling.
    #[serde(default = "default_port")]
    pub ssh_port: u16,
}

fn yes() -> bool {
    true
}

impl Default for VncOptions {
    fn default() -> Self {
        Self { ssh_tunnel: true, ssh_port: 22 }
    }
}

/// Port knocking for a host: a sequence of connection attempts to closed ports that opens the SSH port for this
/// computer's address (`knockd`, `fwknop`, iptables rules). Sent before every SSH or SFTP connection that dials the host
/// directly. See `portknock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortKnocking {
    #[serde(default)]
    pub enabled: bool,
    /// The ports to knock, in order. A saved record always holds a list of steps; a hand-written or imported one
    /// may give the compact text instead (`"7000, 8000:udp, 9000"`).
    #[serde(default, deserialize_with = "lenient_sequence")]
    pub sequence: Vec<KnockStep>,
    /// Wait between one knock and the next, in milliseconds (10 to 5000).
    #[serde(default = "default_inter_knock_delay_ms")]
    pub inter_knock_delay_ms: u32,
    /// Wait after the last knock before connecting, so the firewall has applied its rule (0 to 10000).
    #[serde(default = "default_post_knock_delay_ms")]
    pub post_knock_delay_ms: u32,
}

impl Default for PortKnocking {
    fn default() -> Self {
        Self { enabled: false, sequence: Vec::new(), inter_knock_delay_ms: default_inter_knock_delay_ms(), post_knock_delay_ms: default_post_knock_delay_ms() }
    }
}

fn default_inter_knock_delay_ms() -> u32 {
    150
}

fn default_post_knock_delay_ms() -> u32 {
    500
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KnockProtocol {
    #[default]
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnockStep {
    pub port: u16,
    /// TCP when a record doesn't say.
    #[serde(default)]
    pub protocol: KnockProtocol,
}

/// A sequence written as a list of steps, a list of `"8000:udp"` texts, or one compact text.
fn lenient_sequence<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<KnockStep>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Step(KnockStep),
        Text(String),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Seq {
        Text(String),
        List(Vec<Item>),
    }
    match Seq::deserialize(d)? {
        Seq::Text(t) if t.trim().is_empty() => Ok(Vec::new()),
        Seq::Text(t) => crate::portknock::parse_sequence(&t).map_err(serde::de::Error::custom),
        Seq::List(items) => items
            .into_iter()
            .map(|i| match i {
                Item::Step(s) => Ok(s),
                Item::Text(t) => crate::portknock::parse_step(t.trim()).map_err(serde::de::Error::custom),
            })
            .collect(),
    }
}

/// Text that is copied onto a line of another program's file (an exported ssh config) or into a command typed in a
/// terminal must not carry a control character: a line break ends the line and what follows is read as a new
/// directive (`ProxyCommand ...`). Leading and trailing white space is fine; it is trimmed where it is used.
pub fn check_line_text(what: &str, text: &str) -> Result<(), String> {
    if text.trim().chars().any(char::is_control) {
        return Err(format!("{what} can't contain control characters, such as a line break"));
    }
    Ok(())
}

impl Host {
    /// The fields that are written into other files and typed into shells.
    pub fn check_text(&self) -> Result<(), String> {
        check_line_text("The name", &self.label)?;
        check_line_text("The group", &self.group)?;
        check_line_text("The address", &self.hostname)?;
        if let Some(server) = &self.server {
            check_line_text("The server name", &server.name)?;
        }
        if self.hostname.trim().chars().any(char::is_whitespace) {
            return Err("The address can't contain spaces".into());
        }
        Ok(())
    }
}

/// What a terminal does with tmux when it opens on a host (see `tmux::script::auto_command`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTmux {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub behavior: AutoTmuxBehavior,
    /// The session to use. Empty means `main`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// Turn tmux's mouse option on for that session (that session only; no server-wide setting is changed).
    #[serde(default)]
    pub mouse: bool,
    /// The tmux server to use, as `tmux -L <name>`; empty is the default socket.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub socket: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoTmuxBehavior {
    /// Attach to the session if it exists; otherwise leave the normal shell.
    AttachExisting,
    /// Attach to the session, creating it when it is missing.
    #[default]
    CreateIfMissing,
    /// Start a new session every time.
    AlwaysNew,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Host {
    pub label: String,
    pub hostname: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// UUID of the [`Identity`] to authenticate with. `None` means the user
    /// will be prompted at connect time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_id: Option<Uuid>,
    /// Slash-separated group path such as `"Production/Databases"`. The host
    /// tree is derived from this, so groups need no records of their own.
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Host to tunnel through first, like OpenSSH `ProxyJump`. The jump host
    /// may have its own jump, forming a chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump_host_id: Option<Uuid>,
    /// Forward this computer's ssh-agent to the host (`ssh -A`). Anyone with
    /// root on the host can use the agent while the session is open.
    #[serde(default)]
    pub forward_agent: bool,
    /// With `forward_agent`: ask for forwarding, but start each session with it switched off, so it is on only
    /// when (and for as long as) the person turns it on in that session.
    #[serde(default)]
    pub agent_forward_paused: bool,
    /// Show the host's graphical programs on this computer (`ssh -X`).
    #[serde(default)]
    pub forward_x11: bool,
    /// Deployment environment: "production", "staging", "development", or
    /// empty. Production hosts get warnings before bulk actions.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub environment: String,
    /// Typed into the shell right after connecting, e.g. `sudo -i` or
    /// `cd /srv/app && tmux attach`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub startup_command: String,
    /// Attach to a tmux session by itself when a terminal opens on this host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_tmux: Option<AutoTmux>,
    /// Optional accent color as a CSS hex string, e.g. `"#7B61FF"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub favorite: bool,
    /// SOCKS/HTTP proxy or ProxyCommand used to reach this host (or the
    /// first hop of its jump chain).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_id: Option<Uuid>,
    /// Connect without the group's default jump host, even when a group sets one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_group_jump: bool,
    /// Connect without the group's default proxy, even when a group sets one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_group_proxy: bool,
    /// Send a keep-alive every N seconds (OpenSSH `ServerAliveInterval`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepalive_secs: Option<u32>,
    /// Also offer older algorithms (SHA-1 key exchange, AES-CBC ciphers, SHA-1 MACs) to this host, after the modern ones, for old
    /// network devices that offer nothing newer. Each is weaker, so it is a choice for one host, off by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy_algorithms: bool,
    /// Connect with Mosh (`mosh-client` on this computer, `mosh-server` on the
    /// host) instead of a plain SSH session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mosh: bool,
    /// Settings for an FTP host (`protocol` = "ftp").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftp: Option<FtpOptions>,
    /// Smart completion on this host: empty follows the settings (production hosts: history
    /// only); "on", "off" or "history" overrides them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub completion: String,
    /// How to browse this host's files: empty for SFTP, "scp" when SFTP is off on the server.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file_protocol: String,
    /// Settings for a Remote Desktop host (`protocol` = "rdp").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rdp: Option<RdpOptions>,
    /// After connecting, wait for this text and send that, in order (for a banner, a menu, a jump box's prompt).
    /// Never for passwords: the window refuses steps that wait for a secret.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expect: Vec<ExpectStep>,
    /// A command this computer runs before the connection opens, after the person approves it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hook_before: String,
    /// A command this computer runs after the connection's tab closes, after the person approves it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hook_after: String,
    /// Where an imported host came from (a cloud, a tool), so a refresh can update it without touching what
    /// the person changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<HostSource>,
    /// For a host whose `protocol` is "command": the command that connects to it, run in a local terminal.
    /// `{host}`, `{user}`, `{label}` and `{id}` are replaced by the host's values, quoted.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub connect_command: String,
    /// Settings for a VNC host (`protocol` = "vnc").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vnc: Option<VncOptions>,
    /// The machine's MAC address, so it can be woken with Wake-on-LAN. Empty when not set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wol_mac: String,
    /// Where the wake-up packet goes: empty for the whole local network, or a subnet's broadcast address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wol_broadcast: String,
    /// How this host's terminal looks, over the settings (a theme, text size, scrollback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<TerminalProfile>,
    /// "telnet" for Telnet hosts (network gear); empty means SSH.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub protocol: String,
    /// Open a firewall that hides the SSH port by knocking on closed ports first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port_knocking: Option<PortKnocking>,
    /// Free-form key/value metadata, e.g. owner, ticket, cost centre.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub custom: std::collections::BTreeMap<String, String>,
    /// The machine this connection belongs to, when the person has grouped several saved connections (different
    /// accounts, ports or logins) under one server. Purely presentation: the host keeps its own id, address, port,
    /// login, jump host and proxy, and connecting never reads this. Absent for every host that was never grouped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerLink>,
    /// Offer a saved password when sudo asks for one in this host's terminal. Absent means off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sudo: Option<SudoFill>,
}

/// Offering a saved password when sudo asks for one (see `sudofill`). Like the login, the password itself is in an
/// [`Identity`]; the host only points at it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SudoFill {
    /// "ask": offer it, and send it only when the person accepts. Text rather than an enum, so a mode from a newer
    /// version counts as off instead of making the whole host unreadable.
    #[serde(default)]
    pub mode: String,
    /// The password identity to use. `None` means the login's own password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_id: Option<Uuid>,
}

impl SudoFill {
    pub fn asks(&self) -> bool {
        self.mode == "ask"
    }
}

/// A host's membership of a named server (see [`Host::server`]). Members share `id`; nothing is stored anywhere else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerLink {
    /// Shared by every connection of the server. Chosen when the first connection is grouped; it names no secret.
    pub id: Uuid,
    /// The server's display name, kept the same on every member.
    #[serde(default)]
    pub name: String,
    /// This connection is the one a plain Connect uses. At most one member is meant to have it set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// An entry in the Key Manager.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshKey {
    pub name: String,
    /// e.g. "ssh-ed25519", "ssh-rsa", "ecdsa-sha2-nistp256".
    pub algorithm: String,
    /// One `authorized_keys` line.
    pub public_key: String,
    pub fingerprint: String,
    /// OpenSSH or PEM private key. `None` for public-only entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_key: Option<String>,
    /// Passphrase of `private_key`, if it's encrypted and the user saved it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    /// The private key text is itself passphrase-encrypted.
    #[serde(default)]
    pub encrypted: bool,
    /// OpenSSH certificate (`...-cert-v01@openssh.com ...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub created_at: u64,
    /// Created from a host's own form rather than the Key Manager.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_host: Option<Uuid>,
    /// Whether the vault's SSH agent offers this key to other programs.
    #[serde(default, skip_serializing_if = "AgentUse::is_off")]
    pub agent: AgentUse,
}

/// Agent exposure for one key. Off unless the user opts in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentUse {
    #[default]
    Off,
    /// Every signature asks for approval in the app.
    Ask,
    /// Signs without asking while the vault is unlocked.
    Allow,
}

impl AgentUse {
    pub fn is_off(&self) -> bool {
        *self == AgentUse::Off
    }
}

impl SshKey {
    /// Safe for the webview: whether a private key and passphrase exist, but
    /// never their contents.
    pub fn redacted(&self) -> Self {
        Self {
            private_key: self.private_key.as_ref().map(|_| String::new()),
            passphrase: self.passphrase.as_ref().map(|_| String::new()),
            ..self.clone()
        }
    }
}

/// A folder in the host tree, with defaults its hosts inherit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostGroup {
    /// Slash-separated path, matching [`Host::group`].
    pub path: String,
    /// Used by hosts in this group (or below) that have no identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_identity_id: Option<Uuid>,
    /// Gateway for hosts in this group that have no jump host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_jump_host_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub environment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub notes: String,
}

/// A trusted server key, synced through the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownHost {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    /// OpenSSH public key line.
    pub public_key: String,
    pub fingerprint: String,
    pub trusted_at: u64,
    /// Device that trusted it.
    pub trusted_by: String,
    /// Earlier keys this entry replaced, newest first.
    #[serde(default)]
    pub history: Vec<ReplacedKey>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacedKey {
    pub algorithm: String,
    pub fingerprint: String,
    pub replaced_at: u64,
    pub replaced_by: String,
}

/// How to reach a host (or the first hop of its jump chain).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProxySpec {
    Socks5 {
        host: String,
        port: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
    Http {
        host: String,
        port: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
    /// OpenSSH `ProxyCommand`. Runs a local program, so it only takes effect
    /// once a user has explicitly approved it (imported ones start unapproved).
    Command {
        command: String,
        #[serde(default)]
        approved: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proxy {
    pub name: String,
    pub spec: ProxySpec,
}

impl Proxy {
    pub fn redacted(&self) -> Self {
        let mut p = self.clone();
        if let ProxySpec::Socks5 { password, .. } | ProxySpec::Http { password, .. } = &mut p.spec {
            *password = password.as_ref().map(|_| String::new());
        }
        p
    }
}

/// A saved database connection. The password lives here, encrypted with
/// the rest of the vault; lists sent to the window carry it blanked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbConnection {
    pub name: String,
    /// Which driver: `"mysql"` (also MariaDB).
    pub engine: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Database to start in; empty means none.
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub tls: crate::db::TlsMode,
    /// Reach the database through this saved SSH host, so its port is never
    /// exposed. `host` and `port` are then as seen from that host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_host_id: Option<Uuid>,
    #[serde(default)]
    pub group: String,
    /// "production", "staging", "development" or empty, as on hosts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub environment: String,
    #[serde(default)]
    pub notes: String,
    /// Settings only some engines have: an Oracle `service_name`, a Redis `db`, a SQL Server `instance`, an
    /// rqlite read `level`, an Elasticsearch `auth` ("basic", "api_key" or "bearer"). See `docs/USAGE.md`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub options: std::collections::BTreeMap<String, String>,
}

impl DbConnection {
    pub fn redacted(&self) -> Self {
        let mut c = self.clone();
        c.password = c.password.as_ref().map(|_| String::new());
        c
    }
}

/// A saved set of tabs and split layouts. The frontend owns the layout
/// format; the backend just stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    #[serde(default)]
    pub tabs: Vec<serde_json::Value>,
}

/// A runbook as saved: its document is kept as the text the person wrote (JSON), so it can be read, diffed and
/// exported as it is. `name` is repeated here for lists. See `runbook.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRunbook {
    pub name: String,
    #[serde(default)]
    pub body: String,
}

/// Settings shared by every device using the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultSettings {
    #[serde(default = "default_retention")]
    pub backup_retention: usize,
    /// Regular expressions for commands that get an extra confirmation on
    /// production hosts. A safety net, not a guarantee.
    #[serde(default = "default_destructive")]
    pub destructive_patterns: Vec<String>,
    /// Ask before pasting this many lines or more (0 = never ask).
    #[serde(default = "default_paste_lines")]
    pub paste_confirm_lines: u32,
    /// Clear copied secrets from the clipboard after this many seconds.
    #[serde(default = "default_clipboard_secs")]
    pub clipboard_clear_secs: u32,
    /// Ask before a host that has the agent forwarded may use a key to sign (on top of any per-key setting). Every
    /// request is announced either way.
    #[serde(default)]
    pub forwarded_agent_approval: bool,
}

/// The settings record's fixed ID.
pub const SETTINGS_ID: Uuid = Uuid::from_u128(1);

fn default_retention() -> usize {
    crate::vault::backup::DEFAULT_RETENTION
}
fn default_paste_lines() -> u32 {
    2
}
fn default_clipboard_secs() -> u32 {
    30
}
pub fn default_destructive() -> Vec<String> {
    [
        r"\brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+/",
        r"\bmkfs(\.\w+)?\b",
        r"\bdd\b.*\bof=/dev/",
        r"(^|[;&|]|\bsudo)\s*(shutdown|reboot|poweroff|halt)(\s|$)",
        r"(?i)\bdrop\s+(database|table|schema)\b",
        r"(?i)\btruncate\s+table\b",
        r"\bkubectl\s+delete\b",
        r"\bterraform\s+destroy\b",
        r"\bgit\s+push\b.*(--force|\s-f\b)",
        r"\bsystemctl\s+(stop|disable|mask)\b",
        r":\(\)\s*\{\s*:\|:&\s*\};:",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl Default for VaultSettings {
    fn default() -> Self {
        Self {
            backup_retention: default_retention(),
            destructive_patterns: default_destructive(),
            paste_confirm_lines: default_paste_lines(),
            clipboard_clear_secs: default_clipboard_secs(),
            forwarded_agent_approval: false,
        }
    }
}

fn default_port() -> u16 {
    22
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub description: String,
    /// Slash-separated folder, e.g. "Kubernetes/Debug".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// A short word that smart completion expands to this snippet, e.g. `gco`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub abbreviation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JumpChainError {
    #[error("jump chain loops back to a host already in the chain")]
    Loop,
    #[error("jump host {0} no longer exists")]
    Missing(Uuid),
    #[error("jump chain is longer than {0} hops")]
    TooLong(usize),
}

/// Walk the jump chain starting at `host_id`, whose own jump is `first`.
/// `lookup(id)` returns `Some(jump_of_id)` for an existing host or `None` if
/// it is missing. Returns jump host ids nearest-first (the last element is
/// the one dialled directly).
pub fn jump_chain(
    host_id: Option<Uuid>,
    first: Option<Uuid>,
    max: usize,
    lookup: impl Fn(Uuid) -> Option<Option<Uuid>>,
) -> Result<Vec<Uuid>, JumpChainError> {
    let mut chain = Vec::new();
    let mut seen: std::collections::HashSet<Uuid> = host_id.into_iter().collect();
    let mut next = first;
    while let Some(id) = next {
        if !seen.insert(id) {
            return Err(JumpChainError::Loop);
        }
        if chain.len() == max {
            return Err(JumpChainError::TooLong(max));
        }
        chain.push(id);
        next = lookup(id).ok_or(JumpChainError::Missing(id))?;
    }
    Ok(chain)
}

/// A saved port-forwarding rule, bound to a host (and through it, an identity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardRule {
    pub label: String,
    pub host_id: Uuid,
    /// Start this rule automatically whenever the vault is unlocked.
    #[serde(default)]
    pub auto_start: bool,
    /// What the tunnel is for, shown under its name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(flatten)]
    pub kind: ForwardKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ForwardKind {
    /// `ssh -L bind_addr:bind_port:dest_host:dest_port`: listen locally,
    /// connect onward from the server.
    Local {
        bind_addr: String,
        bind_port: u16,
        dest_host: String,
        dest_port: u16,
    },
    /// `ssh -R bind_addr:bind_port:dest_host:dest_port`: the server listens,
    /// connections come back and are dialled from this machine.
    Remote {
        bind_addr: String,
        bind_port: u16,
        dest_host: String,
        dest_port: u16,
    },
    /// `ssh -D bind_addr:bind_port`: local SOCKS5 proxy through the server.
    Dynamic { bind_addr: String, bind_port: u16 },
}

/// A record as the webview may see it: secrets replaced by empty
/// placeholders, exactly as the list commands return them. `None` when the
/// data can't be read (it's then not sent at all rather than sent as-is).
pub fn redact_record(c: crate::vault::Collection, v: serde_json::Value) -> Option<serde_json::Value> {
    use crate::vault::Collection;
    fn via<T: Serialize + serde::de::DeserializeOwned>(
        v: serde_json::Value,
        f: impl FnOnce(&T) -> T,
    ) -> Option<serde_json::Value> {
        let t = serde_json::from_value::<T>(v).ok()?;
        serde_json::to_value(f(&t)).ok()
    }
    match c {
        Collection::Identities => via::<Identity>(v, Identity::redacted),
        Collection::Keys => via::<SshKey>(v, SshKey::redacted),
        Collection::Proxies => via::<Proxy>(v, Proxy::redacted),
        Collection::Databases => via::<DbConnection>(v, DbConnection::redacted),
        Collection::NotifyChannels => via::<crate::monitoring::model::NotifyChannels>(v, crate::monitoring::model::NotifyChannels::redacted),
        // Locks are internal; the rest hold no secrets.
        Collection::Locks => None,
        _ => Some(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_text_that_would_break_a_line_is_refused() {
        let ok = Host { label: "web 1".into(), hostname: "web.example.com".into(), group: "Prod/Web".into(), ..Default::default() };
        assert!(ok.check_text().is_ok());
        // White space at the ends is trimmed where it is used, so it is not an error.
        assert!(Host { hostname: " web.example.com\n".into(), ..ok.clone() }.check_text().is_ok());
        for bad in [
            Host { hostname: "a.example.com\n    ProxyCommand x".into(), ..ok.clone() },
            Host { hostname: "a.example.com ProxyCommand".into(), ..ok.clone() },
            Host { hostname: "a\u{15}b".into(), ..ok.clone() },
            Host { label: "x\r\nHost *".into(), ..ok.clone() },
            Host { group: "g\nh".into(), ..ok.clone() },
            Host { label: "a\u{85}b".into(), ..ok.clone() },
        ] {
            assert!(bad.check_text().is_err(), "{bad:?}");
        }
        assert!(check_line_text("The username", "bob\nProxyCommand x").is_err());
        assert!(check_line_text("The username", "DOMAIN\\John Smith").is_ok());
    }

    #[test]
    fn a_terminal_profile_is_optional_and_old_hosts_still_load() {
        let old: Host = serde_json::from_str(r#"{"label":"a","hostname":"h"}"#).unwrap();
        assert_eq!(old.profile, None);
        let plain = serde_json::to_string(&old).unwrap();
        assert!(!plain.contains("profile"), "nothing is written for a host without one: {plain}");
        let host = Host { label: "a".into(), hostname: "h".into(), profile: Some(TerminalProfile { theme: "dracula".into(), font_size: Some(16), scrollback: None }), ..Default::default() };
        let back: Host = serde_json::from_str(&serde_json::to_string(&host).unwrap()).unwrap();
        assert_eq!(back.profile, host.profile);
        assert!(!serde_json::to_string(&host).unwrap().contains("scrollback"));
    }

    #[test]
    fn port_knocking_is_optional_and_old_hosts_still_load() {
        let old: Host = serde_json::from_str(r#"{"label":"a","hostname":"h"}"#).unwrap();
        assert_eq!(old.port_knocking, None);
        assert!(!serde_json::to_string(&old).unwrap().contains("knock"), "nothing is written for a host without it");
        // Only what is set is needed; the delays and protocol have their defaults.
        let h: Host = serde_json::from_str(r#"{"label":"a","hostname":"h","port_knocking":{"enabled":true,"sequence":[{"port":7000},{"port":8000,"protocol":"udp"}]}}"#).unwrap();
        let k = h.port_knocking.clone().unwrap();
        assert_eq!((k.enabled, k.inter_knock_delay_ms, k.post_knock_delay_ms), (true, 150, 500));
        assert_eq!(k.sequence, vec![KnockStep { port: 7000, protocol: KnockProtocol::Tcp }, KnockStep { port: 8000, protocol: KnockProtocol::Udp }]);
        // It round-trips through the vault's JSON, and a record written by this version is a list of steps.
        let back: Host = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back.port_knocking, h.port_knocking);
        assert!(serde_json::to_string(&h).unwrap().contains(r#""sequence":[{"port":7000,"protocol":"tcp"}"#));
    }

    #[test]
    fn a_knock_sequence_may_also_be_written_as_text() {
        let from = |seq: &str| -> Result<Vec<KnockStep>, serde_json::Error> {
            serde_json::from_str::<PortKnocking>(&format!(r#"{{"enabled":true,"sequence":{seq}}}"#)).map(|k| k.sequence)
        };
        let want = vec![KnockStep { port: 7000, protocol: KnockProtocol::Tcp }, KnockStep { port: 8000, protocol: KnockProtocol::Udp }];
        assert_eq!(from(r#""7000, 8000:udp""#).unwrap(), want);
        assert_eq!(from(r#"["7000", "8000:udp"]"#).unwrap(), want);
        assert_eq!(from(r#""""#).unwrap(), vec![]);
        assert!(from(r#""70000""#).is_err(), "an out-of-range port is refused, not guessed at");
        assert!(from(r#"[{"port":70000}]"#).is_err());
    }

    #[test]
    fn vnc_and_wake_on_lan_settings_are_optional_and_old_hosts_still_load() {
        let old: Host = serde_json::from_str(r#"{"label":"a","hostname":"h"}"#).unwrap();
        assert_eq!((old.vnc.clone(), old.wol_mac.as_str(), old.wol_broadcast.as_str()), (None, "", ""));
        let plain = serde_json::to_string(&old).unwrap();
        assert!(!plain.contains("vnc") && !plain.contains("wol"), "nothing is written for a host without them: {plain}");
        // A VNC host that says nothing about the tunnel goes through SSH.
        let v: Host = serde_json::from_str(r#"{"label":"a","hostname":"h","protocol":"vnc","vnc":{}}"#).unwrap();
        assert_eq!(v.vnc, Some(VncOptions { ssh_tunnel: true, ssh_port: 22 }));
        let direct: Host = serde_json::from_str(r#"{"label":"a","hostname":"h","vnc":{"ssh_tunnel":false,"ssh_port":2222}}"#).unwrap();
        assert_eq!(direct.vnc, Some(VncOptions { ssh_tunnel: false, ssh_port: 2222 }));
    }

    #[test]
    fn an_imported_hosts_source_and_a_connect_command_are_optional() {
        let old: Host = serde_json::from_str(r#"{"label":"a","hostname":"h"}"#).unwrap();
        assert_eq!((old.source.clone(), old.connect_command.as_str()), (None, ""));
        let plain = serde_json::to_string(&old).unwrap();
        assert!(!plain.contains("source") && !plain.contains("connect_command"), "{plain}");
        // A source written before scopes existed still reads.
        let h: Host = serde_json::from_str(r#"{"label":"a","hostname":"h","protocol":"command","connect_command":"aws ssm start-session --target {id}","source":{"provider":"aws","id":"i-1","hostname":"1.2.3.4","label":"api"}}"#).unwrap();
        assert_eq!(h.source, Some(HostSource { provider: "aws".into(), id: "i-1".into(), scope: String::new(), hostname: "1.2.3.4".into(), label: "api".into() }));
        let back: Host = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
        assert!(!serde_json::to_string(&h).unwrap().contains("scope"), "an empty scope isn't written");
    }

    #[test]
    fn expect_steps_and_hooks_are_optional_and_old_hosts_still_load() {
        let old: Host = serde_json::from_str(r#"{"label":"a","hostname":"h"}"#).unwrap();
        assert!(old.expect.is_empty() && old.hook_before.is_empty() && old.hook_after.is_empty());
        let plain = serde_json::to_string(&old).unwrap();
        assert!(!plain.contains("expect") && !plain.contains("hook"), "{plain}");
        let h: Host = serde_json::from_str(r#"{"label":"a","hostname":"h","expect":[{"wait":"Select:","send":"2"},{"wait":"$","send":"ls","timeout_secs":5}],"hook_before":"vpn up"}"#).unwrap();
        assert_eq!(h.expect[0], ExpectStep { wait: "Select:".into(), send: "2".into(), timeout_secs: None });
        assert_eq!(h.expect[1].timeout_secs, Some(5));
        assert_eq!(h.hook_before, "vpn up");
        let back: Host = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
    }

    #[test]
    fn a_snippet_abbreviation_is_optional() {
        let old: Snippet = serde_json::from_str(r#"{"label":"a","command":"ls"}"#).unwrap();
        assert_eq!(old.abbreviation, "");
        assert!(!serde_json::to_string(&old).unwrap().contains("abbreviation"));
        let s = Snippet { label: "a".into(), command: "ls".into(), description: String::new(), folder: String::new(), tags: vec![], abbreviation: "l".into() };
        let back: Snippet = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.abbreviation, "l");
    }

    #[test]
    fn live_records_are_redacted_like_lists() {
        use crate::vault::Collection;
        let key = SshKey {
            name: "k".into(),
            private_key: Some("-----BEGIN OPENSSH PRIVATE KEY-----".into()),
            passphrase: Some("hunter2".into()),
            ..Default::default()
        };
        let out = redact_record(Collection::Keys, serde_json::to_value(&key).unwrap()).unwrap();
        let text = out.to_string();
        assert!(!text.contains("BEGIN") && !text.contains("hunter2"), "{text}");
        assert_eq!(out["private_key"], "", "presence is still visible");

        let proxy = Proxy {
            name: "p".into(),
            spec: ProxySpec::Socks5 { host: "h".into(), port: 1, username: Some("u".into()), password: Some("s3cret".into()) },
        };
        let out = redact_record(Collection::Proxies, serde_json::to_value(&proxy).unwrap()).unwrap();
        assert!(!out.to_string().contains("s3cret"));

        let db = DbConnection {
            name: "d".into(),
            engine: "mysql".into(),
            host: "h".into(),
            port: 3306,
            username: "u".into(),
            password: Some("dbs3cret".into()),
            database: String::new(),
            tls: Default::default(),
            ssh_host_id: None,
            group: String::new(),
            environment: String::new(),
            notes: String::new(),
            options: Default::default(),
        };
        let out = redact_record(Collection::Databases, serde_json::to_value(&db).unwrap()).unwrap();
        assert!(!out.to_string().contains("dbs3cret"));
        assert_eq!(out["password"], "", "presence is still visible");

        let ident = Identity {
            label: "l".into(),
            username: "u".into(),
            auth: AuthMethod::Password { password: "pw!".into() },
            notes: String::new(),
            for_host: None,
            totp: None,
        };
        let out = redact_record(Collection::Identities, serde_json::to_value(&ident).unwrap()).unwrap();
        assert!(!out.to_string().contains("pw!"));
        // Garbage in a secret-bearing collection is dropped, not forwarded.
        assert!(redact_record(Collection::Keys, serde_json::json!({"private_key": "x"})).is_none());
        assert!(redact_record(Collection::Locks, serde_json::json!({})).is_none());
    }

    #[test]
    fn host_defaults_fill_in_when_missing() {
        let h: Host = serde_json::from_str(r#"{"label":"a","hostname":"b"}"#).unwrap();
        assert_eq!(h.port, 22);
        assert!(h.identity_id.is_none());
        assert_eq!(h.group, "");
    }

    #[test]
    fn jump_chain_walks_detects_loops_and_missing() {
        let (a, b, c, d) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        // a -> b -> c (c dials directly)
        let jumps = |id: Uuid| -> Option<Option<Uuid>> {
            if id == b {
                Some(Some(c))
            } else if id == c {
                Some(None)
            } else if id == a {
                Some(Some(b))
            } else {
                None
            }
        };
        assert_eq!(jump_chain(Some(a), Some(b), 8, jumps).unwrap(), vec![b, c]);
        assert_eq!(
            jump_chain(Some(a), None, 8, jumps).unwrap(),
            Vec::<Uuid>::new()
        );
        // Saving c with jump a would close the loop c -> a -> b -> c.
        assert_eq!(
            jump_chain(Some(c), Some(a), 8, jumps),
            Err(JumpChainError::Loop)
        );
        // Self-jump.
        assert_eq!(
            jump_chain(Some(a), Some(a), 8, jumps),
            Err(JumpChainError::Loop)
        );
        assert_eq!(
            jump_chain(Some(a), Some(d), 8, jumps),
            Err(JumpChainError::Missing(d))
        );
        assert_eq!(
            jump_chain(Some(a), Some(b), 1, jumps),
            Err(JumpChainError::TooLong(1))
        );
        // New (unsaved) host: no id of its own yet.
        assert_eq!(jump_chain(None, Some(b), 8, jumps).unwrap(), vec![b, c]);
    }

    #[test]
    fn forward_rule_is_flat_and_tagged() {
        let r = ForwardRule {
            label: "db".into(),
            host_id: Uuid::nil(),
            auto_start: true,
            description: String::new(),
            kind: ForwardKind::Dynamic {
                bind_addr: "127.0.0.1".into(),
                bind_port: 1080,
            },
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["kind"], "dynamic");
        assert_eq!(v["bind_port"], 1080);
        assert_eq!(serde_json::from_value::<ForwardRule>(v).unwrap(), r);
    }

    #[test]
    fn redaction_strips_every_secret() {
        let with_key = Identity {
            label: "k".into(),
            username: "u".into(),
            auth: AuthMethod::PrivateKey {
                private_key: "SECRET".into(),
                passphrase: Some("PASS".into()),
                certificate: None,
            },
            notes: "n".into(),
            for_host: None,
            totp: None,
        };
        let r = serde_json::to_string(&with_key.redacted()).unwrap();
        assert!(!r.contains("SECRET") && !r.contains("PASS"));
        assert!(r.contains("private_key"));
        let pw = Identity {
            auth: AuthMethod::Password {
                password: "hunter2".into(),
            },
            ..with_key
        };
        assert!(!serde_json::to_string(&pw.redacted())
            .unwrap()
            .contains("hunter2"));
        // Rules saved before auto_start existed still load.
        let old: ForwardRule = serde_json::from_str(
            r#"{"label":"x","host_id":"00000000-0000-0000-0000-000000000000","kind":"dynamic","bind_addr":"127.0.0.1","bind_port":1080}"#,
        )
        .unwrap();
        assert!(!old.auto_start);
    }

    #[test]
    fn auth_method_is_tagged() {
        let a = AuthMethod::PrivateKey {
            private_key: "-----BEGIN".into(),
            passphrase: None,
            certificate: None,
        };
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains(r#""type":"private_key""#));
        assert!(!json.contains("passphrase"));
        let back: AuthMethod = serde_json::from_str(&json).unwrap();
        assert_eq!(back, a);
    }
    #[test]
    fn notification_secrets_never_reach_the_window_in_live_updates() {
        use crate::monitoring::model::NotifyChannels;
        let mut c = NotifyChannels::default();
        c.telegram.bot_token = "123:TOKEN-marker".into();
        c.email.password = "pw-marker".into();
        let out = redact_record(crate::vault::Collection::NotifyChannels, serde_json::to_value(&c).unwrap()).unwrap();
        let text = out.to_string();
        assert!(!text.contains("TOKEN-marker") && !text.contains("pw-marker"), "{text}");
        assert_eq!(out["telegram"]["token_set"], true);
        // What can't be read is dropped rather than passed along unredacted.
        assert!(redact_record(crate::vault::Collection::NotifyChannels, serde_json::json!({"telegram": 5})).is_none());
    }

    /// Grouping connections under a server adds one optional field and changes nothing else about a saved host.
    #[test]
    fn a_host_saved_before_servers_existed_loads_and_saves_unchanged() {
        let old = serde_json::json!({
            "label": "ranovarte.net (Ali)", "hostname": "ranovarte.net", "port": 2222,
            "identity_id": "11111111-1111-1111-1111-111111111111", "group": "Prod", "tags": ["web"],
            "jump_host_id": "22222222-2222-2222-2222-222222222222", "forward_agent": true, "notes": "n",
        });
        let h: Host = serde_json::from_value(old.clone()).unwrap();
        assert!(h.server.is_none());
        assert_eq!((h.port, h.group.as_str(), h.forward_agent), (2222, "Prod", true));
        assert!(h.identity_id.is_some() && h.jump_host_id.is_some());
        // Saved again, a host that was never grouped writes no `server` key: the stored record keeps its old shape.
        let back = serde_json::to_value(&h).unwrap();
        assert!(back.get("server").is_none());
        for (k, v) in old.as_object().unwrap() {
            assert_eq!(back.get(k), Some(v), "{k}");
        }
    }

    #[test]
    fn a_server_link_round_trips_and_leaves_the_connection_alone() {
        let id = Uuid::new_v4();
        let base = Host { label: "ranovarte.net (arash)".into(), hostname: "ranovarte.net".into(), port: 22, identity_id: Some(Uuid::new_v4()), ..Default::default() };
        let linked = Host { server: Some(ServerLink { id, name: "ranovarte.net".into(), default: false }), ..base.clone() };
        let json = serde_json::to_value(&linked).unwrap();
        // A plain member does not write `default`.
        assert_eq!(json["server"], serde_json::json!({ "id": id.to_string(), "name": "ranovarte.net" }));
        let back: Host = serde_json::from_value(json).unwrap();
        assert_eq!(back, linked);
        // Everything that decides how it connects is exactly what it was.
        let unlinked = Host { server: None, ..back };
        assert_eq!(unlinked, base);
        let dflt: Host = serde_json::from_value(serde_json::json!({ "label": "a", "hostname": "h", "server": { "id": id, "name": "s", "default": true } })).unwrap();
        assert!(dflt.server.unwrap().default);
    }

    #[test]
    fn a_server_name_cannot_break_a_line() {
        let h = |name: &str| Host { label: "a".into(), hostname: "h".into(), server: Some(ServerLink { id: Uuid::new_v4(), name: name.into(), default: false }), ..Default::default() };
        assert!(h("web 1").check_text().is_ok());
        assert!(h("web\nHost *").check_text().is_err());
    }
}

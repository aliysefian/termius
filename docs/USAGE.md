<!-- The full guide to SSHVault's features. The overview is in the README. -->
# Using SSHVault

## Hosts and identities

- Create a host with the **+** button in the **Hosts** view. The form has
  four tabs: **Connection** (address, credentials and the
  [sudo password](#sudo-password)), **Route** (jump host,
  proxy, agent/X11 forwarding, keep-alive), **Organise** (group, environment,
  tags, colour, notes) and **Automation** (a startup command and which of
  this host's tunnels start automatically). **Test connection** checks
  reachability for an already-saved host. Enter the
  hostname and port, then choose how to log in under **Credentials**:
  - **Password**: a username and password.
  - **SSH key**: a username and a key. You can generate a new Ed25519 key,
    load a key file, paste a key, or use ssh-agent. A generated key's public
    half is shown after saving, ready for `~/.ssh/authorized_keys`.
  - **Credential**: reuse a credential that several hosts share.
  - **Ask**: save nothing and prompt at every connection. The prompt has a
    "Remember for this host" option.
- Credentials entered in a host's form belong to that host. They are listed
  under **Credentials → Saved with hosts** and are removed with the host. Tick
  "Also save to Credentials" in the form to make them shareable instead.
- When editing a host, leave the password or key empty to keep the saved one.
- To share one login across many hosts, create it under **Credentials**
  and pick it in each host's form, or set it as the default of their group
  under **Groups and proxies**.

## Sudo password

For a saved SSH host, SSHVault can offer to fill the password when `sudo` asks
for it in that host's terminal. It is **off until you turn it on** in Settings,
and then only works on the hosts you set up for it.

**Set it up**, here for a host that logs in with a key:

1. **Settings → Connections → Sudo passwords → Turn on.** This applies to this
   computer only.
2. Edit the host and, under **Connection → Sudo password**, choose **Ask before
   filling**.
3. Under **Password to fill**, choose **A separate password for this host** and
   type it, or **A password from the Keychain** to use a password credential.
   That credential's user name has to be the one the host logs in with. A host
   that logs in with a password can use **The login password** instead.
4. Save, then connect again. A terminal that was already open does not watch
   for the prompt.

A separate password needs a saved login for the host. A saved one is never put
back into the form: leave the field empty to keep it. If you change the login's
user name, type the new account's sudo password too.

**Fill it.** When `sudo` asks, a small notice appears in the terminal. **Fill
password** sends the password once, and so does **Ctrl+Shift+Y**, which you can
change in the keyboard shortcuts dialog (**Ctrl+Shift+/**).
Nothing is ever sent by itself. The offer goes away when you type, when more
output arrives, or after 5 minutes. If `sudo` asks again right after a fill,
the saved password is probably wrong.

The first fill asks for your **master password**, as showing a saved password
does. You are not asked again while you keep filling, until 15 minutes go by
without a password being sent or the vault is locked.

Before anything is sent, SSHVault asks the server, over the same connection,
whether `sudo` is really waiting for a password in this terminal (and not
already running a command), was started by the account you logged in as, and
hides what is typed. If not, or if the server can't say,
nothing is sent and you are told why. If you changed the host's address, jump
host, proxy or login since connecting, reconnect first.

**Not supported:**

- Quick connect, Mosh, Telnet, serial and local terminals.
- Prompts inside tmux, screen or any full-screen program: type the password.
- Custom prompts (`sudo -p`, `passprompt`).
- Prompts while another `sudo` is already running in the terminal, as inside a
  `sudo -i` shell.
- A prompt that names a user other than the one you logged in as, as after
  `su` to another account, or with `rootpw` or `targetpw`. This needs a prompt
  that says whose password it wants; see sudo-rs below.
- One-time codes and other questions that are not for the account's password.
- A password with control characters in it.
- Servers that can't answer the check: those that refuse to run commands or
  allow one session per connection, hide other users' processes (`hidepid`), or
  have no full `ps` and `stty` (BusyBox, some appliances).
- An automatic mode that fills without asking.

**What to watch for.** The check stops a prompt that only looks like `sudo`: a
line in a log you are following, another program, `sudo` after `su` to another
account, or `sudo` on another machine you reached with `ssh` inside the session.

- It relies on the server's own answer. A compromised server, or an account
  someone else got into, can fake both the prompt and the answer, and would get
  the password. Typing it yourself is no safer there. Accept only when you have
  just run `sudo` yourself.
- The notice can still appear for a prompt that is not your `sudo`; it is the
  sending that is refused.
- If `sudo` gives up in the instant between the check and the password, the
  password arrives at the shell, which may show it and keep it in its history.

**Switch it off** for every host with **Turn off** in Settings. That ends any offer
at once, in open terminals too, and keeps the saved passwords for when you turn it
on again. For one host, choose **Off** in its form and save. That takes effect at once, and
removes the separate password saved for the host, unless a duplicate of the host
still uses it. The login password and Keychain credentials stay.

## Viewing and copying saved passwords

Saved passwords, private keys and passphrases stay hidden until you confirm
your master password:

- In **Credentials**, hover an entry and press the eye icon to show its
  secret, or the copy icon to copy the password directly. Credentials saved
  with a host are under **Saved with hosts**.
- In the host and identity forms, press **Reveal saved** next to a stored
  password or key.

After a correct master password, you can reveal more secrets for 2 minutes
without typing it again. Locking the vault ends that window. Five wrong
attempts block reveals for 30 seconds, and the wait doubles with each further
round of failures. Shown secrets hide themselves after a minute. Copied
secrets are cleared from the clipboard after 30 seconds, if nothing else has
been copied since.

## Two-factor codes (one-time codes)

Some servers ask for a **Verification code** after your password or key (Google
Authenticator, `pam_google_authenticator`, and most "2FA for SSH" setups).
SSHVault can answer that question for you from a secret saved on a credential.
It is **off until you turn it on**, and you can always keep typing the code
yourself: with it off, or with no secret saved, the server's question simply
reaches you as it did before.

1. **Settings → Connections → Two-factor codes → Turn on.** This applies to
   this computer only.
2. Open the credential (**Credentials**), and paste the **One-time code secret**.
   Use the Base32 secret your authenticator app showed when you set it up (spaces
   and dashes are fine), or the whole `otpauth://totp/…` link from the QR code. The
   form shows the code it makes right now; it should match your app.
3. Connect. When the server asks for a verification code, SSHVault sends the
   current one.

What it does and does not do:

- A code is sent only to a question that asks for a code. The password is sent
  only to a password question, and never to a code question.
- It works for **password then code** and **key then code**
  (`AuthenticationMethods publickey,keyboard-interactive`). For a key login it only ever
  sends a code: if the server asks for a password after the key, nothing is sent.
- Codes of 6 to 8 digits, any period, and SHA-1, SHA-256 or SHA-512 work (the link
  can set them). Duo, push approvals and PINs are not answered.
- The secret is stored in the encrypted vault like the password beside it, and is shown only
  after your master password, like a password. It is left out of host exports unless you
  include secrets. It is kept with the credential, so it is also in your synced vault; turning
  the setting off on a computer stops that computer from using it.
- **Keep in mind:** a second factor saved next to the first protects less. Anyone who can open
  your vault can log in without your phone. If that matters for a server, leave its secret out
  and type the code.
- A server refuses a code it has already accepted. If you open a second connection to the
  same host and user within the same 30 seconds (an SFTP pane, a tunnel), SSHVault waits for
  the next code, so it can take up to half a minute.
- The secret is added on the credential, not in the host form. A login typed into a host's own
  form is listed under **Credentials → Saved with hosts**; edit it there. Editing the host
  afterwards keeps the secret.
- Put hosts in nested groups by typing a path such as `Production/Databases`
  in the **Group** field.
- **Double-click** a host to open it in a new terminal tab. Hosts you
  connected to recently appear at the top of the tree.
- Hover a host to duplicate, edit or delete it.
- Drag a host onto a group to move it there, or onto empty space to move it
  to the top level.
- **Forward ssh-agent** in the host form lets that server use the keys in
  this computer's agent, for example to reach another server or a git
  remote. Anyone with root on the server can use your agent while you're
  connected, so only enable it for servers you trust.
- **Forward X11** shows the server's graphical programs on this computer.
  You need an X server here: most Linux desktops have one, macOS needs
  XQuartz, and Windows needs VcXsrv or X410. The server needs `xauth` and
  `X11Forwarding yes`. As with `ssh -X`, the server only ever gets a random
  stand-in cookie. SSHVault checks it on every connection and swaps in your
  real X cookie locally, so the real one never leaves your computer.

## Working with many servers

- **Open a whole group.** Hover a group in the host tree. The list icon opens
  every host in its own tab. The grid icon tiles up to six of them in one tab
  with **synchronized typing** turned on, so each keystroke goes to every
  pane, like `tmux synchronize-panes` or cluster SSH.
- **Synchronized typing** can be switched on for any split tab with the
  keyboard icon in a pane header, or **Ctrl+Shift+B**. Synced tabs show a
  yellow **SYNC** badge and a yellow outline.
- **Environments.** Set a host's environment to Production, Staging or
  Development in its form. Production hosts get a red **PROD** badge in the
  tree, the tab and the pane header. SSHVault asks before synchronized typing
  or "Run on hosts" touches a production host.
- **Run after connecting.** A host's startup command, such as `sudo -i`,
  `cd /srv/app` or `tmux attach -t main`, is typed for you once the shell is
  ready. Snippet variables like `{{user}}` work there too.
- **Reachability.** The pulse icon at the top of the host list opens a TCP
  connection to every host's SSH port, 32 at a time, without logging in. Each
  host shows its latency or "down". Hover it to see the server's version
  line, such as `SSH-2.0-OpenSSH_9.6p1`, handy for spotting outdated servers.
  Hosts behind a jump host are marked "jump" rather than probed.
- **Fleet view.** The activity icon next to a group in the host tree, or
  "Go to Fleet" in the command palette, opens a tile per host with
  reachability colour-coding and a 30-second auto-refresh. Turn on
  **monitoring** for a host (on its details card, or the small activity icon
  on its tile) to also sample CPU, memory, disk, load and uptime every 30
  seconds, over the same SSH connection mechanism as everything else — no
  agent, nothing installed on the host. Off by default, per host, and never
  synced; needs a saved credential, since it runs unattended. On macOS and
  FreeBSD, CPU comes from `top` and memory from `vm_stat` or `sysctl`; on
  another BSD only disk, load and uptime are shown. (The macOS and FreeBSD
  readings are written from the manuals and have not yet been run on a real
  Mac or BSD machine.)
- **Detail view.** **Open detail view…** on a host's details card, or the gauge
  icon on its Fleet tile, opens a window for that one host. It keeps a single
  SSH connection open while the window is open (not a new login per
  refresh) and reads the host every 5 seconds (3, 10 or 30 if you prefer),
  only while the window is visible. **Pause** stops it. Nothing is installed
  and nothing is changed: the script only reads. Needs a saved credential.
  - **Overview** charts CPU, memory and network throughput (received and sent,
    everything but loopback) for the last 15 minutes. Hover, or focus a chart
    and use the arrow keys, to read the exact values; **Show as a table** lists
    every reading. The history is kept **in memory only**: never written to
    disk, never synced, and locking the vault clears it.
  - **Processes** lists what is running with its user, CPU (a share of one
    core over the last second, so it can pass 100) and memory. Sort by any
    column, and search by name, user or pid. **Terminate** asks a process to
    stop (SIGTERM) after a confirmation; **Force kill** (SIGKILL) is a
    separate button with its own, stronger confirmation, because the process
    can't clean up. Just before signalling, the host is asked whether that
    process number still belongs to the same program, so a number that was
    reused in the meantime is left alone and you are told. The first process
    (pid 1) can't be signalled here. A process of another user may be
    refused by the host; its answer is shown. On a production host, both ask
    you to type the host's name.
  - **Ports** lists what is listening, with the process that owns each. That
    needs `ss` or `netstat` on the host, and the host only tells you about
    your own processes unless you are root: the others are marked "owner not
    shown". Without either tool the listeners still appear, without owners.
  - **Interfaces** lists each network interface with its state, addresses,
    MAC, MTU and current throughput. Without `ip` or `ifconfig` on the host,
    the addresses aren't shown, and the window says so.
  - Linux needs nothing beyond a shell and `awk` (processes are read straight
    from `/proc`, so even a host without `ps` works). On macOS and FreeBSD the
    system's own tools are used, CPU per process is the system's figure, and
    the CPU and memory charts need monitoring switched on (the 30-second
    summary supplies them). The window says which panels a host can't fill.
- **Local terminals.** **Ctrl+Shift+`**, or the terminal icon next to the tabs,
  opens your own shell in a tab: your login shell on Linux and macOS, the
  default shell on Windows. The arrow beside the icon lists every shell
  found on the computer (and, on Windows, each WSL distribution, which opens
  in its own home folder); **Settings → Local terminal** sets which one the
  plain button uses. Local tabs work with splits, recording, snippets
  and synchronized typing like SSH tabs.

- **Remote Desktop (RDP).** In a host's form choose **Remote Desktop (RDP)**
  as the protocol (the port becomes 3389). Set a domain if the account needs
  one (or write `DOMAIN\user` as the user name), a screen size (or **Fit the
  tab**), the colour depth and the sign-in security, and attach a credential
  with a user name and password. Double-click the host to open it in a tab.
  - The first time, the server's certificate is shown (subject, issuer, dates
    and SHA-256 fingerprint). Trust it and it is remembered for that host;
    nothing, including your password, is sent before you do. If a different
    certificate shows up later the connection stops and shows both fingerprints:
    that is normal after a server is reinstalled or its certificate renewed, and
    also what someone intercepting the connection looks like. **Forget it** in
    the host's form to be asked again.
  - Keys you type go to the remote computer while its screen has the focus;
    the app's own shortcuts (Ctrl+Shift combinations and the fixed tab keys)
    still work first. **Ctrl+Alt+Del** is a button in the tab's toolbar. The
    clipboard button shares text both ways (text only; turn it off to keep the
    two clipboards apart). The last button shows the screen at its real size,
    with scrolling, instead of shrinking it to the tab.
  - **Sign-in security:** *Automatic* uses Network Level Authentication when
    the server offers it and TLS otherwise; *Require NLA* refuses a server that
    doesn't offer it instead of falling back; *TLS only* leaves signing in to
    the server's own screen.
  - Limits: no sound, drive or printer redirection; the host is reached
    directly, so jump hosts and proxies aren't used; the screen size is fixed
    when you connect (close and reopen the tab to change it); Kerberos isn't
    supported (NTLM only); a key-based credential can't be used.
- **VNC.** In a host's form choose **VNC** (the port becomes 5900: 5900 is
  display `:0`, 5901 is `:1`). By default the connection goes **through SSH**:
  the app signs in over SSH to the same machine (with the host's credential,
  jump host and proxy, and trusted-server rules, on the SSH port in the VNC
  settings) and reaches the VNC port from there, because VNC's own password
  scheme is weak and its picture is not encrypted. Untick *Connect through SSH*
  only on a network you trust. The **VNC password** is asked for when the
  server wants one, is not saved, and only its first eight characters count.
  The tab works like an RDP tab (keys, mouse, wheel, Ctrl+Alt+Del, shared
  clipboard text, actual size). Limits: US keyboard layout (keys are sent as
  symbols), clipboard text is Latin-1, only the Raw and CopyRect picture
  encodings (a server falls back to them, using more bandwidth than a
  compressed one would), no TLS or VeNCrypt or Apple logins, no SPICE.
  Tested against a protocol simulator, not a real VNC server.
- **Wake-on-LAN.** In a host's form, under **Automation**, enter the machine's
  MAC address (and, for another subnet, its broadcast address such as
  `192.168.1.255`). **Send a wake-up now** tests it; when a connection to that
  host fails, **Wake it up** appears next to Reconnect. It only reaches a
  machine on the same network as this computer, which must be set up to wake
  (BIOS and network card); nothing here can tell whether it did. There is no
  scheduled wake yet.
- **Importing from a cloud or tool.** The cloud button above the host list (or
  the command palette: *Import hosts from a cloud, Tailscale, Kubernetes or
  Terraform…*) lists machines from AWS EC2, Google Cloud, Azure, DigitalOcean,
  Hetzner, Tailscale, Kubernetes nodes, or Terraform (a folder, or a state
  file). It runs that product's own command-line program on this computer, so
  you sign in with the program as you already do and this app never sees the
  credentials; the exact command is shown before it runs, and what it prints is
  read as data. The optional field is the region, project, subscription or
  context. You see what would be **added**, what **changed** since the last
  import, and what is **no longer listed**, and tick what to apply. A refresh
  updates an address or name only while you haven't edited it, keeps hosts that
  disappeared unless you tick them, and never touches your notes, groups, tags or
  ports. Imported hosts remember where they came from. Windows machines
  become RDP hosts. Proxmox is not covered (it needs an API token, not a
  program).
- **Scanning a network.** *Scan the network for SSH servers…* (palette)
  connects once to each address of a private network (up to 4,096 addresses;
  only 10.x, 172.16–31.x, 192.168.x, 100.64–127.x, 169.254.x) and lists those
  that answer with an SSH banner, to add as hosts.
- **Hosts that connect with a command.** Choose **A command** as a host's
  protocol, for AWS Session Manager (`aws ssm start-session --target {id}`),
  `gcloud compute ssh`, Teleport, Boundary, `kubectl exec`, Tailscale SSH. Opening
  the host shows the exact command and asks you to approve it, then runs it in a
  local terminal. `{host}`, `{user}` and `{id}` are replaced by the host's
  values, and only when they have nothing a shell could misread; anything else
  in braces is refused. An imported host's `{id}` is the id the provider gave it.
- **Ansible.** *Export hosts as an Ansible inventory…* (palette) writes a
  `.json` inventory (Ansible reads JSON in its YAML inventory format): groups
  follow your folders, each host has `ansible_host`, `ansible_port` and
  `ansible_user`. Import from an inventory already exists.
- **Mosh.** In a host's form, tick **Use Mosh**. Connecting then logs in with
  SSH as usual (vault keys, jump hosts, proxies and trusted-server rules all
  apply), starts `mosh-server` on the host, and runs your computer's
  `mosh-client` in the tab. The session keeps going across Wi-Fi changes and
  sleep; `mosh-client` shows its own "last contact" bar while the link is down.
  If the host has no `mosh-server`, the error offers **Use plain SSH**.
  Limits: Mosh must be installed on this computer (`apt install mosh`,
  `brew install mosh`; on Windows only if a `mosh-client.exe` is on the PATH),
  the host must be reachable directly over UDP ports 60000–61000 (a jump host
  carries only the login, not the session), there is no scrollback from the
  server (use `tmux` or `screen` there), and port, agent and X11 forwarding
  don't work over Mosh.

## Importing from an Ansible inventory

In the import dialog, choose **Ansible inventory…** and pick an INI
inventory. SSHVault reads groups, `[group:vars]`, `[group:children]`,
`[all:vars]`, host ranges like `web[01:03]`, and the variables
`ansible_host`, `ansible_port`, `ansible_user` and
`ansible_ssh_private_key_file`, including their older `ansible_ssh_*` names.
A `ProxyJump` or `-J` in `ansible_ssh_common_args` becomes the jump host.
Hosts land in folders that mirror the group tree, such as `prod/web`.

## Exporting to `~/.ssh/config`

**Settings → Use your hosts from the command line** saves every host as an
OpenSSH config file, or copies it. Add `Include /path/to/sshvault.config` to
`~/.ssh/config`, and `ssh web-1` works from any shell with the same names,
users, ports and jump hosts. Private keys stay in the vault, so the file has
no `IdentityFile` lines, and `ssh` uses your agent or default keys.

## Importing from `~/.ssh/config`

Click the import icon at the top of the host list, or run "Import hosts from
~/.ssh/config" from the command palette. SSHVault shows a preview of every
host it found. Pick the ones you want and choose a group.

- `HostName`, `User`, `Port`, `IdentityFile`, single-hop `ProxyJump`,
  `ProxyCommand`, `ForwardAgent`, `ForwardX11`, `LocalForward`,
  `RemoteForward`, `DynamicForward` and `ServerAliveInterval` are imported,
  with `Host *` defaults applied the same way `ssh` applies them.
- Key files are **referenced by path** by default. Choose **Copy into the
  vault** to store them encrypted in the Key Manager so they sync.
- ProxyCommands are imported switched off; they never run until you approve
  them under **Groups and proxies**. Forwards become tunnels that don't
  start automatically.
- Hosts that already exist are skipped. `Match`, `Include` and multi-hop
  `ProxyJump` are reported as warnings instead of imported.

## Importing from MobaXterm

In the same import window, **MobaXterm…** reads a `MobaXterm.ini`, a MobaXterm configuration export
(`MobaXterm configuration (…).mobaconf`) or an exported `.mxtsessions` file: the SSH bookmarks with their folders,
ports, users and key files. Saved passwords are only in `MobaXterm.ini` (`%APPDATA%\MobaXterm\MobaXterm.ini`, or next to
`MobaXterm.exe` for the portable edition) and in a `.mobaconf` export. Choose one of those and the preview says which
hosts have one. They are read on this computer and stored in the vault with their hosts, as each host's own credential.

- If you never set a master password in MobaXterm (the default), leave the password box empty: those files need none.
- If you did, enter it. A master password that is missing or does not fit imports nothing, rather than hosts with wrong
  passwords, so you can run the import again.
- A saved password that cannot be read is left behind with a warning; the other hosts keep theirs.

The master password you type is the only secret that passes through the window: the decrypted passwords never do.
Passwords written with a master password by MobaXterm 25 or later use a newer layout that this app reads from a
third-party description; if one does not decrypt, untick **Import saved passwords** and add that host's credential by
hand.

## Keys

The **Keys** screen is the Key Manager: generate Ed25519, ECDSA or RSA keys,
import private keys (OpenSSH, PEM, PKCS#8, PuTTY) or colleagues' public
keys, copy a public key for `~/.ssh/authorized_keys`, attach an OpenSSH
certificate, change a passphrase, and see which credentials and hosts use a
key. Credentials refer to keys, so replacing a key applies everywhere.
Exporting a private key asks for the master password every time and writes an
owner-only file.

## SSH agent

**Keys → SSH agent → Turn on** starts an SSH agent backed by the vault. Copy
the `SSH_AUTH_SOCK` line it shows into your shell profile, and `ssh`, `git`,
`scp` and editors use your vault keys directly. No private key file is ever
written.

- Keys are offered only after you switch them on, one by one: **Ask every
  time** (the app asks before each signature) or **Allow while unlocked**.
- The agent stops when the vault locks, and starts again at the next unlock
  if it's turned on for that computer.
- It only lists keys and signs. `ssh-add` can't add, remove or lock keys in
  it.
- Encrypted keys need their passphrase saved in the vault to be offered,
  because the agent can't ask for it.

## Hardware keys (YubiKey, FIDO2, smart cards)

A key that lives on a device can't be copied into the vault: the device signs,
and only an ssh-agent talks to it. SSHVault uses such a key through the
ssh-agent already running on your computer.

1. Add the key to your agent the way you do for `ssh`: `ssh-add
   ~/.ssh/id_ed25519_sk` for a FIDO2 key, `ssh-add -s <library>` for a PKCS#11
   token, or the agent your device came with (gpg-agent, yubikey-agent, a
   password manager).
2. In the host or credential, choose **ssh-agent** as the login.
3. Connect. If the key needs a touch, the terminal says so; touch it when it
   blinks.

**Settings → Connections → Hardware keys and the system SSH agent** shows
which agent SSHVault found and the keys it holds. A security key is marked
"touch". If your key is in a different agent than the one found, type that
agent's socket there, for example `~/.gnupg/S.gpg-agent.ssh`. When nothing is
set, SSHVault looks at `SSH_AUTH_SOCK`, then `IdentityAgent` in
`~/.ssh/config`, then the usual sockets of ssh-agent, GNOME Keyring,
yubikey-agent, 1Password, Secretive, Bitwarden and gpg-agent. On Windows it
uses OpenSSH's agent, then Pageant. The choice is for this computer only.

Every key in the agent is offered to the server in turn, as `ssh` does. A key
that isn't touched or whose device is unplugged is skipped and the next one is
tried. A server with a low `MaxAuthTries` may hang up before the right key is
reached when the agent holds many keys; remove the ones you don't need from
the agent.

A security key's file (`id_ed25519_sk`) pasted in as a private key can't log
in by itself; SSHVault says so and points here. The built-in SSH agent serves
vault keys only, not hardware keys.

## Command line

Turn on **Settings → Command line**, then script against your hosts while
the vault is unlocked:

```sh
sshvault status
sshvault list --group Production
sshvault connect web-01                         # opens a tab in the app
sshvault run --tag frontend -- uptime           # asks you in the app first
sshvault run web-01 db-01 --json -- df -h /     # JSON lines for scripts
```

The CLI is the SSHVault program itself; Settings shows the alias to add if
it isn't on your PATH. It talks to the running app over a socket only you
can open, so it never sees passwords or keys. Every `run` is approved in
the app. A 10-minute "don't ask again" never covers production hosts. Exit
codes: 0 success, 1 a host failed, 2 usage error, 3 the app isn't reachable.

## Telnet and serial consoles

For switches, routers and devices without SSH:

- **Telnet**: set a host's protocol to Telnet, or type `telnet://host:port`
  in Quick connect. You log in inside the terminal and nothing is saved for
  it. Telnet is unencrypted, and its panes say so.
- **Serial**: Quick connect → **Serial console…** (or the command palette).
  Pick the port, baud rate and line settings (9600 8N1 by default). On
  Linux your user may need to be in the `dialout` group.

## Jump hosts

In the host form, pick another saved host under **Jump host**. The form shows
the full route, such as `bastion → gateway → this host`. Terminals, SFTP and
port forwarding all go through the chain.

Every jump host needs an identity attached, because only the final host can
ask you for one-time credentials. SSHVault refuses to save a chain that loops.

For a one-off connection, type an `ssh -J` command in Quick connect instead
(see below). **Copy as ssh command** on a host gives you the same syntax.

## Terminals

- Split any pane right or down with the buttons in its header, up to six
  panes per tab. Drag the line between panes to resize them.
- Drag tabs to reorder them.
- The record button in a pane's header saves everything the session prints
  to a file you choose, until you press it again. Logs are plain text by
  default. Under **Settings** you can keep colours and control codes instead,
  so `cat` replays the session.
- Double-click a tab to rename it. Right-click it to duplicate it or close
  other tabs. Middle-click to close it.
- The dot on each tab shows its connection: green connected, yellow
  connecting, red failed, grey closed.
- Right-click inside a terminal for copy, paste, select all, find, clear and
  copying the entire scroll buffer.
- Ctrl+click an absolute or `./relative` path in the output to browse to it
  in SFTP, or a `host:port` to quick connect to it.
- Drop a file from your file manager onto a terminal to upload it over SFTP
  to that pane's current directory (needs shell integration to know it;
  otherwise it uses the home directory), then the remote path is typed at
  the cursor. Drop plain text to paste it.
- Pasting something that looks like a private key or an API token asks you
  to confirm first; turn this off under **Settings → Connections**, where
  you can also have one trailing newline dropped from every paste.
- When a program such as tmux, vim or Claude Code takes the mouse, hold
  **Shift** while dragging to select text, or click the **Program has the
  mouse** pill to make plain drags select until you switch back.
- Programs that copy through the terminal (tmux's mouse selection with
  `set-clipboard on`, Claude Code, Neovim's OSC 52 provider) put the text on
  your clipboard. Turn this off under **Settings → Terminal** if you would
  rather remote programs could not write to it.
- If the connection drops, a **Reconnect** button appears at the bottom of the
  pane, and with **Reconnect automatically** on (Settings → Connections) SSHVault tries up to
  three times by itself. It only does that when the link died: typing `exit` or `logout`,
  or a server that closes the session (even without saying why), ends the session and
  leaves the tab showing `[session closed]`. A connection that comes up and is cut off
  at once is given up on after three tries rather than retried for ever.
- **Close tab when session ends** (Settings → Connections, off by default) closes the tab
  or pane by itself when you leave the shell, instead of keeping the output on screen. A
  connection that dropped always stays open so you can reconnect.
- **Command blocks.** On a host with shell integration, each command gets a thin bar in the left margin: green
  if it succeeded, red if it failed, grey if the shell didn't say. Hover for the command, outcome and how long
  it took. Click it to copy the output or the command, select the output, or pin the command (pinned bars are
  purple). Right-click → *Previous / Next failed command* jumps between failures. Turn the bars off under
  **Settings → Terminal**.
- **Highlight words.** Under **Settings → Terminal**, add rules that colour words in the output (plain text or a
  pattern, ordered; earlier rules win where two overlap). Start from Errors, Warnings, Success or IP addresses.
  *Notify me* raises a desktop notice when new output matches while the app is in the background. Only the lines
  on screen are coloured, so a large output stays fast.
- **Search all terminals.** Command palette → *Search all open terminals…* looks through the screen and
  scrollback of every open terminal; choosing a result switches to that tab and selects the line.
- **A look for one host.** In the host's form, *Terminal look on this host* sets a theme, text size and
  scrollback just for it (handy for telling production apart). Empty fields follow Settings, and zooming still
  works on top of the host's size.
- **Shell integration in one click.** Right-click in a pane → *Install shell integration on this host…* shows the
  exact lines for the host's login shell (bash, zsh or fish), then adds or removes them. A copy of the file
  is kept as `<file>.sshvault.bak`, and on production hosts you type the host's name first.
- **Links and pictures.** Ctrl/Cmd+click a link a program printed. Only web and mail addresses are followed,
  and you are asked first when the address differs from the text shown. A path with `:line:col` browses to the
  file. Sixel and iTerm2 pictures are drawn in the terminal (Settings can turn this off).
- Change the colour theme, font, cursor, scrollback, letter spacing, padding,
  minimum contrast and cursor colour under **Settings**, with a live preview
  next to the controls. These settings are per computer and are not synced.
  Settings has a category list on the left and a search box that finds a
  setting by name across every category.

## Smart completion

Suggests the rest of a command while you type at a shell prompt. **It is off by
default**: turn it on under **Settings → Terminal → Smart completion**. Nothing is
typed for you and nothing is sent anywhere except, if you allow it, a question
to the host you are already connected to. The switch applies to open tabs
immediately; off means no suggestion, no key handled, no lookup and nothing
recorded.

**What it does**

- **As you type**, a faint suggestion appears after the cursor, taken from
  commands you ran before (this host first, then the same folder, then what
  followed the last command). **→** or **End** accepts it, **Ctrl+→** takes one
  word, **Esc** hides it. Accepting only types the missing characters; **Enter
  is always yours**, and on a production host it still goes through the
  destructive-command check.
- **Ctrl+Space** opens a list for the line as typed, and typing narrows it.
  Up and Down move, **Enter** (or Tab) puts the choice on the line in place of
  what you typed, **Esc** closes it. It lists, under their own headings:
  subcommands, options and values for about 60 common commands (git, docker,
  kubectl, systemctl, tar, ssh and more, with descriptions, also behind `sudo`
  and `env`); file and folder names from the host (`cat /etc/ho`, `~/`, relative
  paths); names such as git branches, containers and systemd units where a
  command takes one; matching history, fuzzy; and your snippets (single-line
  ones; a snippet with `{{variables}}` asks for them first). Tab is left to the
  shell's own completion; you can bind it to the list under **Keyboard
  shortcuts** (Open the suggestion list (Tab)).
- Each part has its own switch in Settings, and each host can override them:
  **Use default / Always on / History only / Off** (host form → Automation).
  **Production hosts default to History only**: the faint suggestion and the
  list work from your own history, but no snippets, command specs or lookups on
  the host.

**Where history comes from.** From the commands typed in this session. They are
kept for next time only if **Remember the commands I run on each host** is on.
Commands that look like they contain a password, token or key
(`--password …`, `TOKEN=…`, `user:pass@host`, long key-like strings), commands you
start with a space, and commands that failed to start are never suggested or
stored. This is a best-effort filter, not a guarantee.

**Looking things up on the host.** File names and the lists above come from a
second channel on the same SSH connection, never from the shell you are typing
in. The folder and what you typed reach the host as arguments, never as part of
a command, so a file named `$(rm -rf ~)` is just a name. A lookup is capped at
500 names and three seconds, and a listing that was cut says so. If the host
won't open another channel (`MaxSessions 1`, exec turned off) the app stops
asking for that session and nothing else is affected. Relative paths need the
shell to report its folder (see shell integration below). Local tabs list file
and folder names on this computer (nothing is sent anywhere, and the named
lists such as branches and units are not offered there). Mosh, Telnet and
serial consoles have no connection to ask over, so they get history, snippets
and command options but not file names.

**Your saved hosts.** After `ssh`, `scp`, `sftp` or `mosh`, the list offers the
hosts in your vault whose name matches, and puts `user@host` on the line (with
`-p 2222` in front when the port isn't 22; for `scp`, `user@host:`). Only SSH
hosts, and only names that are safe to type, are offered. Nothing is asked of
any host for this.

**Abbreviations.** Give a snippet an *Abbreviation* (one word, such as `gco`).
Typing it in full and opening the list puts that snippet first. Nothing is
expanded until you accept it.

**Learning from the host's own history.** Under Settings → Smart completion,
*Learn from the host's own shell history* (off by default, and never on
production hosts) reads the last few hundred lines of `.bash_history`,
`.zsh_history` or fish's history once per host per run, over the same extra
channel, so a new computer isn't empty. The lines go through the same filter as
commands you type: anything that looks like a password or token is skipped.

**Which commands it knows.** The bundled specs come from the MIT-licensed
`@withfig/autocomplete` package; Settings shows the version. A few commands the
package lacks (`journalctl`, `apt-get`, `dnf`, `ip`, `ss`, `awk`, and kubectl's
`--context`) were written for this app in `scripts/completion-extra.mjs`.
`node scripts/build-completion-specs.mjs --check` says whether a newer package
exists. Old-style `tar xzf archive.tgz` is understood too.

**When nothing appears.** In full-screen programs (vim, tmux, top, less), while
a command runs, at password prompts (including `sudo`'s), while the mouse is
tracked, in a command you are editing over several lines (a multi-line paste),
when text already follows the cursor (a right-hand prompt, or the grey
suggestion of fish or zsh-autosuggestions, so you never get two), after the
window was resized until the next prompt, when scrolled back, and with a screen
reader on (the list is announced instead of faint text).

**Shell integration** makes the line exact: it lets the app read what you typed
from the screen. Settings → Shell integration has the lines to add for bash,
zsh and fish (the fish one is needed even for fish 3.7, which sends no marks).
Without it the app follows your keystrokes and checks them against the screen,
and shows nothing when they disagree. PowerShell and cmd have no integration
yet, so they get no suggestions.

## Operations: logs, services, security and alerts

**Ops** in the sidebar (or *Go to Operations* in the command palette) has four tabs: **Logs**,
**Services**, **Security** and **Alerts**. All of them use a second connection to each host,
made with its saved credentials, so they never ask for a password (except where a Security
action needs `sudo`) and nothing is installed on the host.

### Logs

Select hosts, follow them, filter, investigate, act.

- **Hosts.** *Add Hosts* opens a searchable list (name, address, group or tag), with
  *Select all filtered* and *Clear*. Chosen hosts are chips; the dot on a chip is what is
  known: the stream's own state while it runs, otherwise the last health check, never an
  assumption. A host without saved credentials is listed but can't be chosen.
- **Stream settings** (one compact bar): *Source* (system journal, kernel journal, or a log
  file), *Unit* (searchable; type any name such as `nginx.service`, checked before use),
  *Priority* (asked of the host: only that priority and worse are sent) and *History* (the last
  100, 500 or 1000 entries, or since 15 minutes, an hour, 6 or 24 hours ago). **Follow Logs**
  becomes **Stop Following**. With no host chosen the button is off and says why.
- **Status.** *LIVE* only when every host streams; *PARTIAL* while one reconnects (with
  which host, which attempt and when the next try is); *DISCONNECTED* when none does. It
  shows how many hosts are connected, events a minute (counted from events that really
  arrived in the last minute, shown once there are ten seconds of them), and the time of the
  last event. *Auto-reconnect* applies at once.
- **Reconnecting.** A lost connection is retried with waits that double (2 s, 4 s, ... up to
  a minute), ten tries in a row, then the host is marked failed and **Retry** is offered. A
  wrong password or a changed host key is not retried. The journal's cursor of the last entry
  seen is used to carry on, so entries written meanwhile arrive once and none is repeated.
  A log file has no such position, so it is followed from now and a *possible gap* is shown.
  If the journal no longer has the saved position, the gap is shown too. Nothing here can
  promise there is no gap.
- **Viewer.** One row per event: time (to the millisecond), host (the SSHVault host it was read
  from, not whatever name the journal gives), severity, unit and message. Only the rows in
  view are drawn, so 20,000 or more events stay light. Rows are ordered by time across
  hosts (or by arrival, in the columns menu). **Click a row** (or Enter) for its details:
  the full message, the journal's fields, the host's own name for itself, the journal position,
  and five entries before and after it read from the host's journal. Actions: copy the message,
  the event or its id; filter to the host or unit; search similar; open a terminal on the host;
  open the service.
- **Filters** work on what has already arrived: text, a regular expression (long patterns and
  ones that can take exponentially long are refused, and a filter pass stops at a time limit),
  severity (*and worse*, or *exactly*), hosts, units, and a time range (5 minutes, 15 minutes,
  an hour, or custom). To read older entries from the host, change *History* and follow again.
- **Pause** holds the view still while collecting goes on (it counts what is new); **Stop
  Following** ends the remote commands and closes the connections; **Clear** empties this
  window only. **Export** writes the events shown as text, JSON Lines or CSV (CSV cells that
  start with `=`, `+`, `-` or `@` are defused). Passwords, tokens and private keys are hidden
  before an event reaches the window, so the viewer, copy and export all show the same text;
  turning that off (Settings, per stream) asks before anything is copied or saved. It is a
  safety net that recognises common shapes, not a guarantee.
- **Limits and safety.** At most 32 hosts in a stream and 64 followed at once; six logins at a
  time; a host that writes faster than 3,000 events a second has the rest counted and
  dropped, and the count is shown; the window keeps the newest 20,000 events (5,000 to
  100,000) and says how many it let go. The unit, the path and the cursor reach the host as one
  quoted word, never as part of a command. Locking the vault ends every stream.
- **Keys.** Ctrl+F searches; Up/Down/PageUp/PageDown/Home/End move; Enter opens or closes
  the details; Escape closes them; Space pauses or resumes; Ctrl+C copies the selected message
  (Ctrl+Shift+C the event). Leaving the tab does not stop a stream; the Logs tab shows a dot while
  one runs.

### Services

Pick a host to list its systemd services: runtime state (active, inactive, failed, activating,
deactivating: separate from whether it starts at boot), the boot setting, and when it last
changed state (where the host says). Start, stop, restart, reload, enable or disable one; open
its details (properties and `systemctl status`); **View logs** opens Logs with that host and
unit. Stopping, restarting or disabling always asks, and on a production host asks you to type
the host's name. Anything that needs root can use **sudo**, off unless you turn it on, which
works only where sudo asks no password (`sudo -n`) and fails at once where it does. Hosts
without systemd say so.

### Security

Read-only until you press **Read-only / Changes allowed**. The **Overview** reads, as the
ordinary user and without ever asking for a password: SSH server settings from the config
files (root login, password logins, empty passwords: judged only when the file could be read,
and said to be the files' text, not necessarily the running server), listening ports and how
far each is open, who is logged in and recent logins. What needs root (firewall rules,
fail2ban, the running SSH settings) is said not to have been checked; the **Firewall**,
**Intrusion radar** and **SSH keys** tabs have them, and ask for `sudo` only when opened.
Changing anything (rules, bans, terminating sessions, keys) needs *Changes allowed* and still
asks as before. *SSH events in Logs* opens the host's `sshd` entries.

### Alerts

Off until you turn them on in **Settings → Alerts and monitoring history** (or with *Turn alerts
on* here). They watch the hosts you turned monitoring on for (Fleet) while the app is open: a
host that stops answering (two checks in a row, a minute apart), and CPU, memory or disk over a
limit for several readings in a row, each with a message when it is back to normal. **From
followed logs** adds three rules that read the lines of a running Logs stream: a critical
journal entry, repeated failed SSH logins (a count in a number of minutes), and a service
entering the failed state. The same problem on a host is announced at most once in ten minutes,
a host raises at most five in ten minutes, and a repeat of one still open is recorded on its
entry ("seen 3 times") rather than announced again. Each alert shows its title, host,
severity, the condition, when it was first and last seen, and its status (open, acknowledged,
recovered). They show a notice, an operating-system notification when the window isn't in front,
and a list on the Alerts tab; quiet hours keep alerts off the screen, and any host can be muted.
Alerts are not saved unless you choose to keep them, nothing leaves this computer, and they do
not run when the app is closed. (To be told on Telegram, Bale or email, use **Monitoring**,
below.) **Inspect logs** on an alert, and on a host in Monitoring, follows that host's logs.

**Longer charts.** The monitoring charts show the last 15 minutes. Under **Settings →
Alerts and monitoring history** you can keep one-minute averages for a day or a week
instead; the host's detail view then offers 24 h and 7 days. They are stored on this
computer, not synced, and not encrypted; choosing 15 minutes again deletes them.

## Monitoring: ping, ports, CPU and alerts to Telegram, Bale and email

**Monitoring** in the sidebar watches hosts in the background and tells you when one changes state. It is
separate from the Alerts tab under Ops: it has its own list of hosts, its own rules, and it can send messages out.

**The page.** The header has the **time range** of the network charts, how often the open host is read **live**, **Refresh**
(checks every host now) and **Add Monitor**. Four cards count the hosts that are healthy, in warning, critical or offline;
click one to filter. **Overview** is a searchable, sortable table (filter by state or tag) with each host's CPU, memory and
current download and upload speed, and the busiest hosts' traffic above it. Click a host to open its panel beside the
table (drag its edge to resize it; on a narrow window it slides over the table; **Esc** closes it). The panel has
**Overview**, **Network**, **Resources**, **Checks**, **Alerts** and **History** tabs and an **Open SSH Terminal** button;
nothing opens a terminal on its own. **Checks** and **Alerts** at the top list them across all hosts; **Hosts**, **Rules**
and **History** are where you edit hosts and rules and read what was sent.

**Network traffic.** The Network tab shows, for every interface of a host (eth0, ens18, wlan0, bond0, tun0, wg0, tailscale0…),
the current **download (RX)** and **upload (TX)** speed, the totals since the host started, packets, errors and drops, how
much of the link is used when the link speed is known, and a chart of both directions. RX and TX are from the monitored
host's point of view: RX is what its interface received. Switch between **Bytes** (B/s, KB/s, MB/s, GB/s) and **Bits**
(b/s, Kb/s, Mb/s, Gb/s); the unit is always written out. Speeds are the change of the kernel's interface counters
(`/proc/net/dev`) over about a second, so only **Linux** hosts report them; others show "unavailable", never 0, and a
counter that went back (a reboot, an interface reset) leaves a gap instead of a spike. The headline speed is the interface
of the default route, so a bridge and its ports are not counted twice. While the Network tab is open (and the window is
visible) the host is read every few seconds over one SSH connection ("Live"); otherwise only the background check, at least
30 seconds apart, supplies readings ("Background"). The chart draws gaps as gaps and shows the highest value in each column,
with no smoothing. The 5 min, 15 min and 1 hour ranges use what was read since you unlocked; 6 hours, 24 hours and 7 days
need **Keep history** (Settings) to be on, and are offered only when that much is kept. Two rules can watch speed:
**Download speed (RX)** and **Upload speed (TX)**, in MB/s.

**Hosts.** Add the hosts to watch on the **Hosts** tab. They don't have to be saved SSH hosts; a router will do.
Each has an address, tags, how often to check (at least every 10 seconds), and any of these checks:

- **Ping.** Uses the computer's own `ping` program: whether the host answers, what share of the packets is lost,
  and how long they take.
- **TCP ports.** Whether something accepts a connection on each port you list (22, 443…). Nothing is sent; the
  service sees only a connection that closes.
- **Web pages.** One address per line (`https://example.com/health`). Checks that the page answers with the right
  status (any 2xx or 3xx unless you name one), how long it takes to start answering, and, for https, how many days the
  certificate has left. You can also require some text to be on the page. Redirects are not followed, so a site that
  answers `301` shows `301`. It runs from this computer, so you see the site as this computer sees it. A site on its
  own needs no other address: leave the address empty and it is taken from the web address.
- **CPU, memory and disk**, read over SSH with a saved host's credentials, every 30 seconds at most. It never asks
  for a password and never asks about a host key: a host key you haven't trusted yet is refused, so connect to the host once
  first. Memory and CPU are read on Linux; a host that doesn't report them shows "unknown", never 0.

**Rules.** The **Rules** tab says when a reading is a problem: for example ping loss above 0% (warning) and 50% (critical),
latency above 200 ms, a closed port, CPU above 90%, a site that isn't answering correctly, a page that takes over
1.5 seconds, or an https certificate with less than 21 days left (choose *below* for that one). A rule can apply to all hosts, to hosts with a tag, or to one host.
A state changes only after the rule's number of checks *in a row* agree (3 by default), so one lost packet doesn't send
anything. Getting better is not delayed. You are told **once, when the state changes** (OK, warning, critical, and back
to OK), not on every check. A check that could not run is shown as unknown and sends nothing.

**Scanning ports.** The radar button on a host in the **Hosts** tab tries a list of ports (`common`, or `22, 80, 8000-8100`,
at most 1024 at a time) the way `nc -z` would, and lists the ones that answer, with what usually runs there. Tick the open
ones you want to keep an eye on and press **Watch** to turn them into port checks. A scan runs only when you ask, one at a
time, and only on a host that is in the list, using the address saved with it. Only scan hosts you are allowed to.

**Notifications.** Under **Settings → Integrations → Notification channels**, switch on any of:

- **Telegram** and **Bale**: a bot token and a chat ID. Bale's bot API is Telegram's with another address
  (`tapi.bale.ai`). If you reach either through a mirror or a relay of your own, enter its `https://` address.
  If your network blocks the service, pick a **Proxy**: any SOCKS5 or HTTP proxy you saved under **Groups and Proxies**
  (a proxy that runs a command can't be used). Alerts then go out only through it, with the proxy looking up the
  service's name, and if the proxy is down or was deleted the alert is reported as failed instead of being sent directly.
- **Email**: an SMTP server, port, security (STARTTLS, TLS, or none for this computer only), user name, password,
  and where to send. The password is only ever sent over an encrypted connection (or to this computer): with STARTTLS, a
  server that doesn't offer it is refused, and "None" with a password is refused unless the server is this computer.

Each channel has a **Send test message** button. A rule can limit itself to some channels; by default it uses every
channel that is switched on. A channel is sent at most 20 messages a minute; the next message says how many were held back.

**What leaves this computer.** Only when a channel is switched on: the host's name, the rule and the reading ("CPU use is 95%"),
and the host's address only if you tick *Include the host's address*. Bot tokens and the SMTP password are stored in the
encrypted vault and are never sent back to the window after saving. Nothing is sent otherwise.

**When it runs.** Only while the vault is unlocked and SSHVault is running (closing the window to the tray keeps it
running). Locking the vault, including auto-lock after inactivity, stops all checks and alerts, and what was read is
forgotten. If you rely on alerts, turn auto-lock off or set it long. If SSHVault is open and unlocked on two computers that
share the vault, each one runs the checks and sends its own alert, so you get two.

## Runbooks and automation

**Runbooks** (the checklist button on the left rail) are saved sequences of
steps with parameters, run on one host or many, with a record of every run.
The workspace has a header (Runbooks, History, Schedules, Templates, New
Runbook), a **library** on the left (search, categories, favorites, recents,
duplicate, rename, delete, import, export, right-click menus), an editor in the
middle (**Builder**, **YAML**, **Variables**, **Settings**), a **run panel** on
the right and a **console** below, which you can drag taller or shorter. On a
narrow window the run panel becomes a drawer. Shortcuts: Ctrl+S saves,
Ctrl+Enter validates, Ctrl+N makes a new runbook. Nothing starts a run from the
keyboard alone; you press **Run now**.

A runbook is a document you can read, diff and share, written as **YAML** (new
ones) or **JSON** (existing ones keep working and stay JSON). The Builder and the
YAML view edit the same document. The YAML is parsed properly, edits from the
Builder keep your comments, order and any keys the Builder doesn't know, and
constructs it can't show (anchors, aliases) are left alone and the Builder is
read-only for them. Turning YAML into JSON loses comments.

```yaml
name: Restart a service
category: maintenance
params:
  - { name: service, label: Service, default: nginx }
strategy: { mode: rolling, batch: 2 }
steps:
  - name: Is it running?
    id: before
    run: systemctl is-active {{service|q}}
    on_error: continue
  - name: Restart
    run: sudo systemctl restart {{service|q}}
    when: { step: before, exit_not: 0 }
  - name: Check it answers
    http: { url: "http://{{host}}/health", expect: 2xx }
```

- **Step types.** `run` (SSH command), `wait` (repeat a command until it exits
  with `until_exit` and prints `contains`, or give up after `timeout_secs`),
  `upload` and `download` (files), `delay`, `http` (health check), `tcp` (port
  check) and `docker` (a container action, quoted for the shell). **http, tcp,
  upload source and download destination happen on this computer, not on the
  host**; the step says so. A failed step stops that host unless it has
  `on_error: continue`. A `run`, `upload` step may say `retries` (up to 5) to be
  tried again when the command ran and failed; only use it for commands safe to
  repeat. A lost connection is never retried. There is no step for database
  operations.
- **Rollback.** A `rollback` list of steps never runs on its own: turn on "Roll
  back a host that fails" in the run panel and only a failed host gets them,
  after the failure, and it still counts as failed.
- **Parameters / variables** (Variables tab) are asked for when you run:
  text, number, boolean, choice, file, folder (`dir`, picked at run time, so a
  runbook can't write anywhere by itself) and **secret**. `{{name}}` inserts as
  typed; `{{name|q}}` quotes for the shell (use it for anything a person
  types); `{{name|raw}}` says you want it as typed. `{{host}}` and `{{label}}`
  are quoted for you. Secrets are not saved with the runbook, are asked every
  time, and are hidden in the preview, console and history (they are not
  referenced from the vault).
- **Conditions.** A step runs `when` an earlier step (by `id`) exited with
  `exit` / `exit_not`, or a text parameter `equals` / `not_equals`. No loops,
  no scripting.
- **Upload** sources must be `{{name}}` of a file parameter chosen at run time,
  so a shared runbook can't send your private files anywhere.
- **Validate** checks the document as you type (problems shown against the
  step, with line and column in YAML), the chosen hosts, and that connection
  settings exist; **Test connections** really connects. **Preview plan** shows
  every step filled in for the chosen hosts, and runs nothing. It is a reading
  aid, not a simulation: it can't know what a command will do.
- **Running.** Pick hosts (search, groups, tags, chips) and a strategy:
  **sequential**, **parallel** (with a concurrency limit) or **rolling**
  (batches), each with a failure policy (stop after the first failure, or carry
  on). Each host moves through pending, connecting, running, success, failed,
  skipped, cancelled or timed out. The console streams output live (whole lines
  only, 512 KB per step), with filters by host, step and errors, search, follow,
  copy and export. Run is disabled while a run is starting, so it can't be
  submitted twice. **Production** hosts need the runbook's name typed first.
  **Stop** reaches the backend: unfinished hosts are marked cancelled and the
  connection is closed. A command already running on the host usually ends when
  its channel closes, but that is not guaranteed.
- **Retry** after a run: failed hosts only, from the failed step, or all hosts;
  re-running from a step asks you to confirm that the steps are safe to repeat.
- **History** keeps the last 100 runs on this computer only (never synced or
  backed up), each with its values (secrets hidden), per-host steps and output.
  Each output is cut at 16 KB.
- **Schedules** run a runbook by themselves (every N minutes, daily, on chosen
  days, or once), **only while SSHVault is open** and the vault is unlocked;
  there is no background service. Times are read on this computer's clock or in
  a time zone you choose (daylight saving followed). A time that passes while the
  app is closed or the computer sleeps is skipped, unless the schedule says to
  run once when the app opens. A schedule can retry failed hosts up to three
  times. A schedule that includes a production host is skipped unless you
  allowed that with a typed confirmation; runbooks that need a file chosen each
  time can't be scheduled.
- **Templates.** Fifteen ready-made runbooks (health checks, disk and memory
  reports, service restart, log rotation, backups, package updates, certificate
  expiry and more). Each says what it changes, and the ones that restart,
  delete or update are marked so. None contains a credential. Using one opens a
  copy as a new runbook.
- **Settings** (per runbook): description, category, timeouts, default strategy
  and failure policy, and notifications.

Commands run with the SSH user's own rights; nothing is elevated unless a step
says `sudo`. Existing runbooks, schedules and history keep working unchanged.

**Wait for this, send that.** Under a host's **Automation** tab, add steps that
wait for some text in the output after connecting and send an answer (for a
banner, a menu or a jump box). Each gives up after its time (30 s by default)
and drops the rest. It can't wait for or send a password, code or token: those
are refused, because the text is stored as plain text in the vault.

**Commands before and after.** A host can run a command on this computer
before it opens (start a VPN, open a tunnel) and after its tab closes. The exact
command is shown and you approve it first (tick *Don't ask again* to remember
that exact command); if the before-command fails, you are asked whether to
connect anyway. `{host}`, `{user}` and `{id}` are filled in only when they are
safe on a command line. The after-command runs only if it was approved when the
host was opened.

Plugins (an extension API) are not built: a stable, sandboxed API should come
after the rest has settled.

## Finding your way: the tour, the sidebar, languages and themes

- **The tour.** *Show me around* in the welcome dialog, or *Take the tour* in the command palette, walks
  through the sidebar, the host list, Manage, the palette and quick connect in six short steps, pointing at the real
  thing. Arrow keys or Enter move on, Esc ends it.
- **The command palette finds more.** Besides hosts, snippets, tunnels, workspaces and actions it now finds
  **keys**, **credentials**, **groups** (it shows that group's hosts), **trusted servers** and **settings** (*Setting:
  Font and font size* opens Settings already searched for it).
- **The sidebar is yours to arrange.** **Settings → Appearance → Sidebar** turns the names under the icons on or off,
  puts entries away (they move into the **Manage** menu, one click away) and moves them up and down within their
  group. Hosts always stays. Reset puts everything back.
- **Languages.** **Settings → Appearance → Language** changes the sidebar, menus, headings and the tour to Spanish,
  German, Portuguese, Russian, Chinese, Japanese or Persian, or follows the system. Dialogs and most of Settings are
  still in English. The translations were written for this app and have not been reviewed by native speakers;
  corrections are welcome. Persian text is shown, but the layout is not mirrored.
- **Themes.** Ten more terminal themes (Catppuccin Mocha and Latte, Monokai, Rosé Pine, Everforest, Night Owl,
  Palenight and two high-contrast ones) join the gallery. **App theme → High contrast** gives black and white with
  visible edges: text is 7:1 or better.
- **Snippet packs.** The **library** button on the Snippets list adds a **starter set** (disk, memory, processes,
  services, logs, network, Docker and Git: read-only commands) or the snippets in a pack file; **export** saves
  yours as a `.json` pack. Snippets already in your list are not offered again, and nothing from a pack runs.
- **Thousands of hosts.** Past a few hundred rows the host list draws only what is on screen, so a vault of 5,000 hosts
  starts in seconds and scrolls smoothly. Search opens every group.

**Accessibility.** The pages and dialogs are checked with axe-core in the dark, light and high-contrast themes (no
serious findings). Every animation stops under *reduce motion*. A screen reader has labelled landmarks, a page heading
and a labelled command palette. Not tested with a real screen reader yet; the terminal itself (a canvas) is the
terminal's own accessibility mode, under **Settings → Terminal appearance → Screen reader mode**.

## Quick connect and the command palette

Press **Ctrl+Shift+T**, or the **+** next to the tabs, and type
`user@host` or `user@host:port`. Leave the password empty to use ssh-agent.
Nothing is saved.

To go through jump hosts, type it the way you would for OpenSSH:

```
ssh -J bastion root@10.0.1.5
ssh -J bastion,me@gw.internal:2222 -p 2200 root@db
```

A jump host written without a user (`bastion`) must be a saved host, found by
label or address; it connects with its saved credentials, proxy and jump
chain. One written with a user (`me@gw.internal`) uses the saved host with
that address and login if there is one, and otherwise connects with
ssh-agent. The dialog shows the route before you connect. The password field
is for the last host only. `-p`, `-l` and `-o ProxyJump=/Port=/User=` are
understood; other options are refused rather than silently ignored.

Press **Ctrl+Shift+P** to open the command palette. It searches hosts, recent
connections, snippets and actions. Typing `user@host` there offers a quick
connection too. Outside a terminal, **Ctrl+K** also opens it.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+Shift+P | Command palette |
| Ctrl+Shift+T | Quick connect |
| Ctrl+Shift+W | Close tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next or previous tab |
| Ctrl+PageDown, Ctrl+PageUp | Next or previous tab |
| Ctrl+1 … Ctrl+9 | Go to tab 1 to 9 |
| Ctrl+Shift+D, Ctrl+Shift+E | Split right, split down |
| Ctrl+Shift+F | Find in terminal |
| Ctrl+Shift+C, Ctrl+Shift+V | Copy, paste |
| Shift+drag | Select text while a program (tmux, vim…) is using the mouse |
| Ctrl+=, Ctrl+-, Ctrl+0, Ctrl+scroll | Zoom in, out, reset |
| Ctrl+Shift+L | Lock vault |
| Ctrl+Shift+B | Type into all panes of the tab (toggle) |
| Ctrl+Shift+H | Hide or show the list panel |
| Ctrl+Alt+B | Hide or show the right panel (Files, Processes, Session, Snippets) |
| Ctrl+Alt+J | Hide or show the bottom panel (terminals, sessions, connection log) |
| Ctrl+Alt+\ | Shell focus: hide every panel, then restore exactly what was showing |
| Ctrl+Alt+T | New terminal in the bottom panel, on the focused host |
| Ctrl+Shift+Enter | Maximize or restore the active pane |
| Ctrl+Shift+Y | Fill the [sudo password](#sudo-password), while sudo asks for it |
| Ctrl+Shift+U | Focus mode: only the terminal |
| Ctrl+Shift+/ | Keyboard shortcuts (and rebinding them) |
| Ctrl+Shift+↑ / ↓ | Previous / next prompt (with shell integration) |
| Ctrl+Shift+` | New local terminal |
| Alt+Shift+arrows | Focus the pane to the left/right/up/down in a split |
| Shift+End | Jump a terminal to the bottom |
| →, End, Ctrl+→, Esc | Accept, accept one word, dismiss a suggestion (smart completion, when one is showing) |
| Ctrl+Space | Open the suggestion list (smart completion) |

Plain Ctrl shortcuts such as Ctrl+W, Ctrl+T and Ctrl+K go to the remote
shell, where editors and readline use them. Pane navigation uses Alt+Shift,
not plain Alt, so it doesn't take over Alt+Left/Right, which readline uses
for back/forward-a-word.

A split's divider can be dragged, or focused (Tab) and resized with the
arrow keys; double-click or Home/Enter centres it.

The host list is a full keyboard tree: arrow keys move between hosts and
groups, Left/Right collapses or expands a group, Home/End jump to the top
or bottom, typing jumps to the next matching name, F2 edits the focused
host and Delete removes it (after confirming).

## Snippets

Add snippets under **Snippets**. To use one, either:

- Hover over it in the Snippets panel and click **Run** or **Paste**.
- Click the **`</>`** button at the right of the terminal tab bar, search, then
  run or paste. In a split tab, tick **Send to every pane in this tab** to
  broadcast.

Paste sends the text without pressing Enter, so you can edit it before running.
Snippets also appear in the command palette.

#### Variables

Snippets can contain placeholders in double braces:

| Placeholder | Filled with |
|---|---|
| `{{host}}` | The host's label |
| `{{hostname}}` | Its address |
| `{{port}}` | Its port |
| `{{user}}` | The username it logs in with |
| `{{date}}`, `{{time}}` | Today's date and the current time |
| Any other name, like `{{lines}}` | A value you're asked for when the snippet runs |

When a snippet runs on several panes or hosts, each gets its own `{{host}}`,
`{{user}}` and so on. Write `{{{{` for a literal `{{`. Typed values are
remembered until you quit, and never written to disk.

#### Running on several hosts

Choose **Run on several hosts** on a snippet, or "Run a command on several
hosts" in the command palette. Pick hosts, adjust the command if needed, and
run it. Up to eight hosts run at a time, each with a timeout. Every host's
exit code, duration and output appear in the results, and you can copy any of
them. Hosts need saved credentials to run unattended.

## SFTP

Open the **SFTP** view. The left pane is this computer and the right pane is
the remote host.

1. Choose a host at the top of the right pane and click **Connect**.
2. Click a folder in the breadcrumb to jump to it, or the pencil icon next
   to it to type a path.
3. Select files with click, **Ctrl**+click or **Shift**+click.
4. Drag files to the other pane, or use **Upload →** and **← Download**.
5. Right-click a file for open, download/upload, copy path, rename,
   permissions and delete.

Click a column heading to sort by it; click again to reverse. The filter box
narrows the current folder by name. The eye icon in each pane's toolbar shows
or hides dotfiles, and folders are copied recursively. Drag the divider
between the two panes to resize them.

**When a name is already there**, a transfer asks what to do: **Replace**,
**Skip** that file, or **Keep both** (the new one becomes `name (1).ext`). A
folder you keep both of is copied beside the old one, not into it.

**Other kinds of server.** The same two panes browse whatever a host speaks:
- **SCP.** If a server has SFTP turned off, connecting says so and offers
  **Use SCP for this host**; the choice is saved on the host (or set
  **Files** to SCP in its form). SCP browses, uploads, downloads, renames,
  deletes and changes permissions, but can't continue a partly copied file or
  open a file for editing, and a file name can't contain a line break.
- **FTP and FTPS.** Choose **FTP / FTPS** as a host's protocol (port 21, or 990
  for implicit TLS), pick the encryption, and tick **Anonymous** if the server
  takes no login; otherwise attach a user name and password. Double-click the
  host, or choose it in the SFTP view. Explicit TLS (the default) and implicit
  TLS show the server's certificate the first time and trust it from then on,
  like an SSH host key; a different one later is refused before your password
  is sent. **None** works, but the tab says **UNENCRYPTED** and the password and
  files cross the network readable. FTP downloads and uploads continue where
  they stopped when you retry. If a server behind NAT announces a private
  address for its data connections, the address you connected to is used
  instead. Jump hosts and proxies aren't used for FTP.
- Each kind only offers what it can do: a server that can't rename or delete
  doesn't show those buttons or menu items.

To edit a remote file, double-click it, or select it and press the edit
button. It opens in this computer's default app for that file type. Each time
you save, it's uploaded back, and the list at the bottom of the SFTP view
shows the last upload. Press **Stop** when you're done. The local copy lives
in a private temporary folder and is deleted when you stop, disconnect, lock
the vault or quit. Symbolic links are listed, but not followed
during recursive copies. Transfers appear at the bottom with progress and a
cancel button.

## Network Diagnostics and Local Services

The side-rail entry **Tunnels** opens a page with three tabs: **Tunnels**, **Network Diagnostics** and **Local Services**. The command palette has "Go to Network Diagnostics" and "Go to Local Services".

### Network Diagnostics

Pick a tool, fill in the form and choose **Run test**. While it works the button becomes **Cancel**. **Copy** puts the result on the clipboard as text.

| Tool | What it tells you |
|---|---|
| TCP Check | Which address accepted a connection, and how long it took. A connection only shows that something is listening, not that the service works. |
| DNS | The records of one type (A, AAAA, CNAME, MX, TXT, NS) with their time to live, and which name servers were used. |
| HTTP | The status, headers, timing, size and the start of the body of one request (GET, POST, PUT, PATCH, DELETE or HEAD), with your headers, query parameters and body, and optional redirects. |
| TLS | The server's certificate chain: subject, issuer, dates, names, fingerprint, and whether this computer trusts it. "Not expired" is never shown as "trusted". |
| Local Port | Whether this computer can listen on an address and port right now. Another program can still take the port before you use it. |

The HTTP tool always checks the certificate, so a site with an invalid one fails instead of being skipped. Authorization, cookie and token values are hidden in what it shows, and only the first 256 KiB of a body is kept.

### Local Services

A service runs inside SSHVault. Saving one does not start it, and nothing starts when SSHVault opens. Every service stops when the vault locks or SSHVault closes, and can stop by itself after a time you choose. Services listen on this computer only (`127.0.0.1`, `::1` or `localhost`).

**Create Service** asks for the type, the settings, shows what the service will and won't do, and then lets you start it.

- **HTTP File Server**: read-only downloads from one folder (choose it with the folder picker). Only files inside the folder are served. Names starting with a dot, such as `.env`, are not shared unless you allow it. There is no upload, rename or delete. Large files are streamed.
- **Webhook Receiver**: answers a configured endpoint (and `/health`) with a fixed status and body, and keeps the last requests in memory (10 to 500). Select a request to see its method, path, query, headers and body preview. Headers such as Authorization and Cookie, and fields such as `password` and `token`, are hidden. The body is kept only if you tick the option, and only as a preview. Bodies over the limit get `413`, and more than 20 requests a second get `429`. A request never runs a command.

GitHub, GitLab and other outside services cannot reach an address on your computer. To receive their webhooks you need a separate, protected way in. **Share through an SSH tunnel** (on a running service) opens the tunnel form with a remote forward filled in. Who can reach the port on the server depends on that server's settings, and the service itself has no login.

## Infrastructure Intelligence and AI

The side-rail entry **Insights** (command palette: "Go to Infrastructure Intelligence") checks the SSH hosts you choose and, if you switch AI on, lets your own provider comment on the result. It is experimental. The AI part has been tried with a real model server on this computer, not yet with the commercial providers.

### Check your hosts

1. On **Overview**, tick hosts or choose **Select all**.
2. Choose **Check**. Each host is read once with fixed read-only commands: host figures, and counts of containers and services. No AI is involved.
3. Hosts needing attention come first. Each finding says which limit was crossed and what to look at next.

A first reading can lack a CPU figure; check again. Readings are Linux-only. Limits and scoring are listed in [INFRASTRUCTURE_INTELLIGENCE.md](intelligence/INFRASTRUCTURE_INTELLIGENCE.md).

### Over time and on the map

**Timeline** lists what changed between saved checks and compares a host with an earlier one. History is kept encrypted for 7 days unless you change it under **Privacy**. To check without pressing anything, choose an interval under **Check the selected hosts in the background** (off by default; only while SSHVault is open and unlocked). **Show on the topology map** colours hosts by health and shows what is reached through each.

### Use AI

1. **Settings → Integrations → AI assistant** (or **Privacy** in Insights): tick **Enable AI**, and for anything but a model server on this computer **Enable external AI**. Both are off by default.
2. **Providers → Add provider:** type, base URL, API key, model. **Test and list models** saves first and asks the provider for its models. If it has no list, type the model ID.
3. **AI Assistant** (shown once AI is on): choose a provider and a question, **Review what would be sent**, then **Approve and send**. **Cancel** stops a reply in progress.
4. **Activity** lists what was sent or refused and the tokens providers reported.

Keys are kept in the system keychain. Under the default **Strict** profile only host status and fired rules are sent; **Infrastructure Health** adds rounded figures. Host names, addresses, credentials, logs and files are never part of a request. Typing your own question needs **Allow free-text questions**, and what you type is sent as written after a check.

Untick **Enable AI** to stop all contact with providers.

If a test says the provider refused access (HTTP 403), your key may be fine: several providers block whole countries or networks. On Linux, saving a key needs a keychain service such as GNOME Keyring or KWallet.

See the [privacy guarantees](intelligence/PRIVACY_GUARANTEES.md), [provider setup](intelligence/AI_PROVIDER_CONFIGURATION.md) and [known limitations](intelligence/KNOWN_LIMITATIONS.md).

## Port forwarding

Open the **Tunnels** page. It lists every tunnel with its type, port mapping, host, state and uptime, and the cards at the top count how many are active, stopped and failed. Click a tunnel to see its details beside the list: an **Overview** (state, a picture of the mapping, the route through any bastion, connection health), a **Configuration** tab to edit it, and a **Logs** tab with what the tunnel did (secrets are removed). **Create Tunnel** walks through the type, the details and a review; creating and starting are separate. Tick tunnels to start, stop or delete several at once. **Open SSH Terminal** (in a tunnel's menu) opens a terminal to its host without touching the tunnel: tunnels and terminals are separate connections, so closing one never stops the other. A tunnel that loses its SSH connection is shown as **Failed** with the reason; it doesn't reconnect by itself, so start it again. **Import / Export** moves tunnel definitions (host names and forwarding, no credentials) between computers.

| Type | OpenSSH equivalent | What it does |
|---|---|---|
| Local | `ssh -L 127.0.0.1:8080:db:5432 host` | Listens on this computer. Connections are carried to the destination from the server. |
| Remote | `ssh -R 127.0.0.1:9000:localhost:3000 host` | The server listens. Connections come back and are dialled from this computer. |
| Dynamic | `ssh -D 127.0.0.1:1080 host` | A SOCKS5 proxy on this computer that exits through the server. |

Set the port to `0` to have a free port chosen for you. The chosen port is
shown under the rule. A green dot means the rule is running. Errors, such as a
port already in use, are shown under the rule.

Rules are synced like hosts, but running state is not: each computer starts
its own rules. Tick **Start automatically** to start a rule every time the
vault is unlocked, on every computer. The rule's host needs an identity,
because forwarding runs without prompting you.

## Databases

Open **Databases** in the activity bar (or **Ctrl+Shift+P** → "Go to
Databases"). It browses and queries MySQL, MariaDB, PostgreSQL, SQL Server,
Oracle, rqlite, Redis, MongoDB and Elasticsearch / OpenSearch servers, all in
the same view: one list of connections, one tree, one console, one grid. The
sections below say what each engine adds or changes.

**Add a connection** with the **+** button: name, server, port, user,
password, and optionally a database to start in. **Test connection** tries
the values without saving. The password is stored in the vault, encrypted
like every other secret, and synced with it; it is never sent to the
window except as you type it.

**Connect through an SSH host.** Pick one of your saved hosts and the
database is reached through it, so the database port never has to be open
to your computer. The server address is then as seen from that host, often
`127.0.0.1`. A loopback port is opened for the length of the session only
and closes when you disconnect or lock the vault. The host needs an
identity, because connecting runs without prompting you.

**Encryption.** The default is TLS with the certificate checked. "Don't
verify" still encrypts but accepts any certificate. "None" is marked
unencrypted in the form and in the list. For PostgreSQL the certificate is
checked against your operating system's trust store, so a company CA that is
already installed works. Through an SSH host, the certificate is checked
against the server name you entered (as the SSH host sees it), not against
the loopback address.

### The workspace

The page has three panels, each resizable (drag its edge, double-click to reset) and each hideable: the **explorer** on the
left, the **editor and results** in the middle, and the **inspector** on the right. When the window is too narrow to keep
the editor at a usable width, the inspector and then the explorer stop docking and open over the editor on request
(the panel buttons at the ends of the tab strip). Their widths and visibility are remembered.

**Explorer.** Connections are grouped as you grouped them. A connected one shows its tree: databases or schemas, and below
each the objects in folders with their counts: **Tables**, **Views**, **Functions**, **Procedures**, **Sequences**
(PostgreSQL) or **Functions**, **Procedures** and **Events** (MySQL); a table has **Columns**, **Indexes** and **Triggers**. Folders appear
only when a level holds more than one kind of thing, so an engine without them (Redis keys, MongoDB collections) is not given
PostgreSQL's shape. Nothing is read until you open it, the tree draws only the rows in view (a schema of thousands of tables
stays quick), and a row count shown beside a table is the server's estimate, marked **≈**, never a count. Long names show in
full as a tooltip. Use the arrow keys, **Right/Left** to open and close, **Enter** to open a table, **F5** to refresh, and the
context menu (right-click, or the Menu key) for Open data, Open structure, Show definition, New SELECT query, Copy name,
Export rows and Import CSV.

**Search** matches connection, database, schema, table, view, function, procedure and sequence names, ignoring case, and
highlights what matched. It searches what is loaded and also asks each connected PostgreSQL or MySQL server, so a table in a
schema you never opened is found (under *More on the server*; click it to reveal it). The chips filter by kind.

**Documents.** The tab strip holds query tabs and table tabs. A query tab shows an unsaved dot until it is saved; a table tab
with changes not yet saved to the database shows a red dot. Right-click a tab to duplicate it, save its query or close the
others. **Ctrl+W** closes the tab, **Alt+PageDown / Alt+PageUp** move between tabs (Ctrl+Tab and Ctrl+PageUp/Down stay the
app's own). A strip under the tabs shows the connection, its server version, environment and whether it is read-only, and
lets a query tab switch connection.

**Writing and running SQL.** Line numbers, SQL highlighting for the engine's own dialect, bracket matching and completion of
keywords, schemas, tables and columns. **Ctrl+Enter** runs the selection, or the statement the cursor is in (statements end at a
`;` that is not inside a string, a quoted name, a comment or a `$$` body). **Ctrl+Shift+Enter**, or the **Script** button, runs
the selection or the whole text statement by statement, stopping at the first that fails and giving one result per statement
that returns rows (a script that manages its own transaction is sent whole). **Ctrl+S** saves the query, **Ctrl+Shift+F**
formats it, **Ctrl+/** comments the lines, **Ctrl+F** finds. **Stop** cancels on the server (PostgreSQL cancels the query, MySQL
kills it). **Explain** shows the plan without running the statement (PostgreSQL, MySQL, rqlite). A statement the server may regret,
such as a DELETE with no WHERE, asks first; on a production connection you also type the connection's name.

**Read-only.** A connection can start every session read-only (a setting in the connection form); the server then refuses
changes, and the toolbar says so. On PostgreSQL a single tab can also start each statement in a read-only transaction. Both are
guards against accidents: a statement that deliberately switches the mode off can get around them. The hard limit is a
database account that can only read.

**Results.** The tabs under the editor are **Results**, **Messages** (what the server said and how long each run took),
**Query history** and **Saved queries**. The grid shows the type of each column (int, dec, bool, date/time, json, bin, text),
NULL in italics, row numbers, and lets you resize a column (drag its edge; double-click to fit), move it (drag its header),
select cells with the mouse or Shift+arrows, and copy them (**Ctrl+C**; the menu also copies with headers, as CSV or as JSON).
**Shift+Enter** opens a cell's full value, pretty-printed when it is JSON. The search box filters the loaded rows. "Rows returned"
and "rows affected" are different numbers and are labelled so. **History** keeps the last 100 runs by default (choose 0 to 1,000
or clear it); it and the saved queries stay on this computer, are never synced, and a password typed in a statement
(`IDENTIFIED BY '…'`, `PASSWORD '…'`) is hidden.

**Tables.** Double-click a table (or a view). A table tab has **Data**, **Structure**, **Indexes**, **Constraints**,
**Relationships** and **DDL**; the last four are shown for PostgreSQL and MySQL / MariaDB, which keep them in a catalog.
*Data* reads one page at a time from the server (50 to 1,000 rows), sorted on the server when you click a header, filtered by a
`WHERE` condition you type (one condition; a second statement is refused), with a **Count rows** button that runs only when
asked. *Relationships* draws the foreign keys in both directions and each table in it is a link. *DDL* is what MySQL itself
reports; on PostgreSQL it is rebuilt from the catalog and says so, because it is close to, not guaranteed identical to, the
statement that created the table.

**Changing rows (PostgreSQL, MySQL / MariaDB).** Double-click a cell to edit it, press **Row** to add a row, or mark a row for
deletion (the trash button, or **Delete**). Nothing is sent: changed cells are tinted, deleted rows struck through and new rows
shown at the end, with a bar that says what is pending. **Review and save…** lists the exact statements, then saves them
together in **one transaction**: if any one fails, or a row was changed or deleted by someone else since you loaded it, none is
saved and the pending changes stay. Values travel as bound parameters, a row is found by its primary key, and a table with no
key can't have rows edited or deleted. Deleting, or saving on a production connection, asks for confirmation. Other engines keep
the earlier one-cell-at-a-time edit with its confirmation.

**Export and import.** *Export rows…* on a table writes all of it, or the rows matching a condition, to **CSV**, **JSON** or
**INSERT statements**, a chunk at a time, with a progress count and a Stop button; nothing is loaded into memory whole. It is
the rows of one table: not a backup (no schema, indexes, other tables, users or grants). *Import CSV…* (PostgreSQL and
MySQL / MariaDB) reads a file the same way: choose it, its encoding (UTF-8, Windows-1252/Latin-1, Windows-1256, UTF-16, and
others) and separator (or let it be detected), match each file column to a column of the table (matched by name for you,
or skipped), see the first rows, and import. Rows are saved **200 at a time, each batch in its own transaction**: if a batch is
refused, the ones before it stay saved and the message says how many and at which line it stopped. It is off for a read-only
connection.

**Connection form.** Besides the server, credentials, encryption and SSH host, a connection has a **connection timeout**
(5 to 60 seconds; it covers the SSH tunnel and the server behind it) and, for SQL engines, **Read-only sessions**.
**Test connection** reports how long connecting took and the server version, or the server's own reason for refusing.

**What has been tried.** The workspace was built and exercised against PostgreSQL 16, including real transactions, paging,
the catalog queries, export and import. The MySQL / MariaDB versions of the table details, search, change sets, export and
import use the same design and the standard `information_schema`, but have not yet been run against a real MySQL server.
Table details, change sets, export and import are not offered for the other engines, which keep their tree, console and
one-cell edit.

**Inspector.** Follows what you last selected: a **connection** (engine, version, address, user, encryption, the SSH host it goes
through, how long it has been connected), a **table** (columns, indexes, key, the estimated rows and size, comment), or the
**open document** (for a query: its status, duration, rows and columns of the last run, and an Explain button). It shows only what
the database or this program knows; it does not invent server load, memory or connection counts.

**PostgreSQL.** A connection is to one database (the one named in the form,
`postgres` if left empty), so its tree starts at the **schemas** of that
database; add a connection for each database you want to browse. Tables,
views, materialized views, foreign and partitioned tables are listed, with
their columns and indexes below. A statement that can't be described ahead of
time (a single statement sent whole, such as a script that manages its own
transaction) shows its values as text and only its first result set.

### The other engines

Each engine's form shows only what it has. What it opens, and how it differs:

- **SQL Server.** A connection is to one database (the form's, or the
  login's default), so the tree starts at its **schemas**, then tables and
  views, with columns and indexes below. SQL logins work everywhere;
  `DOMAIN\user` Windows logins work in the Windows version only (the operating
  system signs in). A named instance is reached by its port. The TLS
  certificate is checked against the trust the driver carries; for a private
  CA, put its PEM file in *Certificate authority file*. Names are quoted as
  `[name]`; an edit is shown as the `UPDATE` with the values written in and
  runs with bound parameters. *Not yet tried against a real server.*
- **Oracle.** No Oracle client library is needed: SSHVault speaks Oracle's own
  protocol (12c or later). Give the **service name** (or a SID under the
  connection's settings). The tree starts at **schemas** (users): yours first,
  Oracle's own last. A data change you make (an `INSERT`, `UPDATE`, `DELETE`,
  `MERGE`, or an inline edit) is committed as soon as it succeeds; a PL/SQL
  block (`BEGIN … END;`) runs as it is. Dates in an inline edit are read in the
  session's date format. TLS (TCPS) takes a CA file or an Oracle wallet.
  *Not yet tried against a real server.*
- **rqlite.** SQL over the node's HTTP API (SQLite's dialect). The tree has one
  schema, `main`. *Read consistency* is how sure a read is to see the latest
  write: Weak (rqlite's default), None (may be stale), Linearizable or Strong.
  Reads go to the query endpoint and writes to the execute endpoint; the first
  word of a statement decides which. A user and password are sent as basic
  authentication. Most nodes run without TLS, so set Encryption to None (or use
  an SSH host).
- **Redis.** Keys have no rows, so the tree shows the server's databases, and
  inside one its keys, found with `SCAN` (never `KEYS *`) and grouped into
  folders by the part before a colon, with each key's type and time to live.
  Double-click a key to see it as a grid whatever its type: a string (key and
  value), a hash (fields and values), a list (index and value), a set
  (members), a sorted set (members and scores) or a stream (ids and fields).
  The console takes Redis commands, one per line, with `redis-cli`'s quoting
  (`SET "my key" "a value"`). Start a line with **`@3`** to run it in database 3,
  or use the form's database number for the rest. `VIEW key` is the console's own
  command that does what double-clicking a key does. Inline edits: a string's
  value (the time to live is kept), a hash field, a list item, a sorted set's
  score; a set or a stream is changed with commands. Each command runs on a
  connection of its own, so **Cancel** works on a blocking command such as
  `BLPOP`. `SUBSCRIBE`, `MONITOR`, `MULTI` and `SELECT` aren't available in the
  console (it says why). A user name is for Redis 6 ACL users.
- **MongoDB.** The tree is the server's databases, their collections and
  views, and a collection's indexes. Double-click a collection to run its
  `find`. The console takes a database command as **JSON**, the way
  `db.runCommand` does: `{"find": "users", "filter": {"age": {"$gt": 30}}}`, or
  `{"aggregate": "users", "pipeline": [...]}`, `{"count": "users"}`,
  `{"insert": ...}`. A key `"$db"` picks another database. Documents become rows,
  one column per top-level field (nested values are their JSON text), with
  ObjectIds, dates and big numbers shown as plain values. Inline edit changes one
  top-level field of the document with that `_id` (`updateOne` with `$set`); what
  you type is read as JSON when it is JSON (`36`, `true`, `["a"]`), else as text.
  *Authentication database* is where the user is defined; *Connection string*
  takes an Atlas (`mongodb+srv://…`) or replica-set string, with the form's user
  and password added to it (leave the password out of the string). Through an
  SSH host the driver talks to one server and doesn't check the TLS name (the SSH
  connection identifies the server). The sign-in (SCRAM) has not been tried
  against a real server; the commands were tried against a stand-in that speaks
  the wire protocol.
- **Elasticsearch / OpenSearch.** The tree is the cluster, its indices (with
  document count, size and health; system indices last) and an index's fields.
  Double-click an index to search it. The console takes a request the way
  Kibana's does: a first line with the method and path, then the JSON body:
  `GET /books/_search` and `{"query": {"match": {"title": "dune"}}}` on the lines
  after. Search hits become rows (`_id`, `_score` and the `_source` fields as
  columns), `_cat` calls are asked for JSON and shown as rows, anything else as one
  row of its top-level fields. A search is limited to the row limit (and says when
  more matched). *Sign in with* is basic (user and password), an API key or a
  bearer token (put it in the password field). Inline edit sends a partial
  `_update` for the document with that `_id`.

For the engines that aren't SQL, the **Safety** check works on the engine's
own commands: `FLUSHALL`, `DEL`, `CONFIG SET` and the like in Redis; `drop`,
`delete`, an update that touches every match, or an aggregation that writes
with `$out` in MongoDB; `DELETE`, `_delete_by_query`, `_close` and settings
changes in Elasticsearch. They ask first and say why, and production
connections ask for the connection's name.

**Browse.** Click a connection to connect. Expand a database (a schema, for
PostgreSQL) to see its tables and views, and a table to see its columns and
indexes. Double-click a
table to open its rows. The tree and queries use the connection's own
account, so you see what that user is allowed to see.

**Query.** Press **Ctrl+Enter** to run the editor, or the selected text if
there is a selection. The row limit (1,000 by default, up to 100,000) stops
reading once reached and says so; **Cancel** stops a running statement on
the server. Results are drawn as you scroll, so large ones stay fast. Click
a column header to sort the rows already loaded (the server's order comes
back on a third click). Very long values are cut at 64 KB and marked; they
can't be edited.

**Sessions.** Statements run one at a time on the same server session, so
`SET`, `USE` and temporary tables carry over from one run to the next. Runs
that overlap in time (two tabs at once) use separate sessions. Because of
that, a transaction can't be continued from one run to the next: a run that
starts one without ending it (`BEGIN` with no `COMMIT` or `ROLLBACK`) is
refused, so nothing is lost silently. Put `BEGIN … COMMIT` in the same run.

**Row limit and side effects.** The limit stops reading and tells the
server to stop; a `SELECT` that calls a function with side effects only runs
that function for the rows that were read.

**Edit a row.** In a table opened from the tree, double-click a cell (or
press Enter or F2 on it). You are shown the exact `UPDATE` before it runs.
Only tables with a primary key can be edited, and only one cell at a time;
the row is found by its key and the statement changes at most one row. The
new value is sent as a bound parameter and read by the column's own type, so
`12.30` into a numeric column, `false` into a boolean, or JSON text into a
`jsonb` column all work, and a value the column can't hold is the server's
own error.
**NULL** next to the editor sets the value to NULL. Binary and cut values
are read-only.

**Safety.** A statement that drops, truncates, deletes or updates without a
`WHERE`, or alters a table to drop something, asks first and says why.
Mark a connection's **environment** as production and these questions, and
every row edit, ask you to type the connection's name. The check reads past
comments and quoted text but is a safety net, not a guarantee.

**Export.** **Export** copies the result as CSV, TSV or JSON, or saves CSV
or JSON to a file. Text that a spreadsheet could read as a formula is
prefixed with `'`.

**History.** **History** lists recent statements. It is kept on this
computer only and is never synced, because queries often hold names and
identifiers.

## Containers

Open **Containers** in the activity bar (or **Ctrl+Shift+P** → "Go to
Containers"). It lists the containers and images of Docker, Podman or nerdctl
on this computer or on any saved host, and nothing is installed on the host:
it runs the runtime's own command line over your existing SSH access.

**Choose a host.** The **host selector** at the top right lists the sources
you have open and a search to open another: **This computer**, or any host
with saved credentials (the connection is made without asking). Opening
one leaves the others, and your terminals and tunnels, as they were; each
source keeps its own connection open so refreshing costs almost nothing.
Close one with its **×** in the selector, or lock the vault. While a host
opens you see "Connecting to …", never the previous host's containers.

**Runtime.** What is installed is detected when the source opens, and the
first one found is used; the **runtime** box next to the selector lists only
what was found. On a host, the usual install folders (`/usr/local/bin`,
`/opt/homebrew/bin`, `/snap/bin`) are searched as well as the default PATH.

**The counts.** Four cards show the containers' real states: **Total**,
**Running**, **Stopped** and **Unhealthy** (only a container whose own health
check says so; one without a health check is not counted healthy). Click a
card to show those containers. **Containers, Images, Volumes, Networks** and
**Compose** are tabs with their counts (volumes and networks load when you
open them, and are Docker only).

**The list.** One toolbar: **search** (name, ID, image, Compose project and
service, ports, labels, status), a **status** filter (running, stopped, paused,
restarting, failed/exited with a non-zero code, unhealthy), **Projects / Flat**
grouping, **Columns** and **refresh**. In **Columns** you choose Image, Ports,
Age, Created, and CPU, Memory and Size once they are being read; columns drop out
by themselves as the window narrows (name, state and actions always stay), and
your choice is remembered. A port published on both IPv4 and IPv6 shows once; one
that is only exposed is greyed. State and health are shown separately: the state
word, with the health check's verdict beside it, and a failed container shows its
exit code. Tick containers to **start, stop, restart or delete** several at once
(one question, then each in turn; a failure is named, not hidden).

**Refreshing.** Every 5 seconds (2, 10 or 30, or paused) from the button beside
the refresh icon, only while the window is visible. If a refresh fails, the old
list stays with the reason above it and clears itself when the host answers.
CPU and memory, and sizes, are only read while you switch them on in **Columns**:
each is one more command per refresh.

**Row actions.** A running container shows **Stop**, **Logs** and **⋯**; a
stopped one shows **Start**, **Logs** and **⋯**. The menu (also right-click, or
**Shift+F10** on a row) has Start, Stop, Restart, Pause, Resume, Open Logs, Open
Terminal, Inspect, Copy ID, Copy name and Delete. What does not apply is shown
greyed with the reason. Deleting always asks, says if the container is running
(it is then stopped first) and that **volumes are kept**. On a host marked
production, every stop, restart, deletion, take-down and prune asks you to type
the host's name first.

**The details drawer.** Click a container (or press **Enter** on it) to open a
drawer beside the list, or over it on a narrow window; **Esc** closes it, and
dragging its edge resizes it. Nothing runs by opening it.
- **Overview:** identity, networking (published and exposed ports, networks and
  addresses), runtime (restart policy, entrypoint, command, working directory,
  Compose project and service) and storage (mounts and volumes). A published port
  has **Open**. On a host the port is on that host, so **Open via tunnel**
  forwards it through SSHVault's own tunnels and then opens the browser; the
  tunnel stops when you close the host or click its disconnect button.
- **Logs:** follows the log, with timestamps, search (**Enter** / **Shift+Enter**),
  **Only matches**, copy, and hiding of secret-looking text. Lines that say
  error or warning are coloured; the runtime merges stdout and stderr, so they
  can't be told apart. Closing the tab or choosing another container ends the
  follow, on the host too.
- **Stats:** the latest CPU, memory (with its limit), network, disk and process
  count, and a chart once a few readings are in. Figures the runtime doesn't give
  are shown as unavailable, never as zero. It asks you to turn monitoring on first.
- **Inspect:** the runtime's JSON as a tree with search and copy. Environment
  values that look like passwords, tokens or keys are hidden until you choose
  **Reveal secrets**.
- **Terminal:** **Start a shell** opens a terminal in the drawer that runs
  `docker exec -it <id> sh -c '…bash, or sh if there is none'` over the host's own
  SSH access. Closing the terminal ends only that shell: the container keeps
  running. The container must be running.

**Compose projects.** Containers started by Docker Compose are grouped under
their project, with how many are running and how many are unhealthy. The buttons
on a project's header start, stop, restart or take down the whole project (Docker
only; greyed with a reason otherwise), and the folder button shows the directory
Compose was run in and the file it used, with copy. "Take down" removes the
project's containers and its networks and **keeps its volumes**; it always asks.
Collapsed projects stay collapsed through refreshes, per host. The **Compose** tab
lists the projects with their services, state and paths.

**Images.** The **Images** tab lists images with size, age and how many
containers use each; **Inspect** (also on volumes and networks) shows the
runtime's JSON. **Pull image…** pulls a reference such as `nginx:1.27`
or `ghcr.io/org/app@sha256:…` and shows the runtime's progress as it comes
(Stop ends it, on the host too). The bin on a row removes that tag; if another
tag still names the same image, only this tag goes. Removing an image a
container uses is refused by the runtime, with its reason.

**Volumes and networks** (Docker) have their own tabs, with who uses each: a
container that is stopped still uses its volume and network. The bin is off
for something in use, and for the built-in `bridge`, `host` and `none`
networks. Volume sizes appear with **Sizes**.

**Removing what is unused.** **Remove unused…** on Images, Volumes and
Networks first *shows* what would go, and removes nothing until you press the
button, and then only what is ticked. It never runs the runtime's own `prune`:
the list is worked out from what is on the host, and exactly those items are
removed one at a time. Each is checked again just before, and one that has
become used since you looked is left alone and reported. Images start with
only the untagged ones; tick "Also tagged images that no container uses" for
the rest. **Volumes start with nothing ticked**, because the data in a removed
volume is gone for good. Items that belong to a Compose project are marked,
with a note that bringing the project up again would have to create them anew.

**When it doesn't work.** The runtime's own error is shown in full, with a
hint for the usual causes: a user who isn't in the `docker` group, a daemon
that isn't running, a Podman socket that isn't available. Docker is used as
the signed-in user; there is no `sudo`.

### Kubernetes

The **Kubernetes** tab next to Containers shows the pods of a cluster through the `kubectl`
that is already on this computer or on one of your saved hosts, with that machine's own
kubeconfig. Nothing is installed anywhere and SSHVault never reads the kubeconfig itself.

- Open **This computer** or a host (it needs saved credentials), pick a **context** and a
  **namespace** (or all of them). Pods refresh every ten seconds and can be searched; the
  status is coloured and shows what kubectl shows (CrashLoopBackOff, Terminating,
  ImagePullBackOff ...), with ready containers, restarts, age, node and owner.
- **Logs** follows a pod's log (pick the container; the previous run after a crash; filter and
  pause as in Operations). **Describe** shows `kubectl describe`. **Shell** opens a terminal
  tab running `kubectl exec -it` with bash or sh. **Delete** asks first; on a production host
  you type the pod's name.
- **Port-forward** (this computer only) forwards a pod or service port to `127.0.0.1` until you
  stop it. On a host the port would open on that host, so the button isn't offered there.
- Names are checked against what Kubernetes allows and passed to kubectl as separate
  arguments, never as part of a command line. Every call has a 15-second limit so a cluster
  that isn't answering shows an error with a hint instead of hanging. The connection stays open
  when you go to another page and closes when the vault locks.

## Running in the tray

Closing the window doesn't quit SSHVault: the window hides and an icon in the
system tray (the notification area) keeps the app running. Terminals, tunnels,
transfers, the SSH agent, the command line, alerts and schedules all carry on.
The first time, a notification says so.

- **Bring the window back:** click (or double-click) the tray icon, or choose
  **Open** in its menu. Launching SSHVault again does the same: only one copy
  runs, so a second launch shows the first one's window instead of opening
  another window or adding a second icon.
- **Quit:** **Exit** in the tray menu. It saves the open tabs for next time and,
  if sessions are connected, shows the window and asks first (unless you
  turned that question off with "Don't ask again"). Then every session, tunnel,
  transfer and program the app started (local shells, Mosh, kubectl and the
  like) is closed, the vault is locked, and the app exits. If the window can't
  answer within a few seconds, Exit quits anyway.
- **To quit when closing the window,** as before, untick **Settings →
  Connections → Keep running in the tray when the window is closed**.
- The window comes back where it was, with the same size and tabs. Quitting
  while it is hidden doesn't make the next start hidden.

**Platform notes**

- **Windows:** the icon may start in the hidden icons (the ^ arrow); drag it
  onto the taskbar to keep it in view.
- **Linux:** the tray needs an AppIndicator library
  (`libayatana-appindicator3-1` on Debian and Ubuntu,
  `libayatana-appindicator-gtk3` on Fedora; the .deb and .rpm recommend it).
  Without one there is no icon, and closing the window quits as before
  (Settings says why). Linux trays don't report clicks, so clicking the icon
  opens its menu; choose **Open**. GNOME shows tray icons only with the
  AppIndicator extension (on by default in Ubuntu); where the icon can't be
  seen, launching SSHVault again brings the window back.
- **macOS:** clicking the Dock icon also brings the window back.
- **Timers while hidden:** schedules and alert checks run in the window, and
  some systems run a hidden window's timers less often, so one can come up to
  about a minute late. Views that refresh only while visible (the detail
  view, container lists) pause until the window is back.

## Locking

The lock icon at the bottom of the sidebar, or **Ctrl+Shift+L**, closes every
terminal, SFTP session and forwarding rule, removes temporary copies of
remote files, and wipes the key from memory. Under **Settings → Auto-lock**
you can lock automatically after 5, 15, 30 or 60 minutes without keyboard
or mouse activity.

Unlocking again (or restarting the app) reopens the tabs that were open last
time, each reconnecting on its own, unless you turn this off under
**Settings → Connections**. Production hosts are left closed by default, to
reconnect by hand.

## Security review

**Vault → Security review** lists certificates nearing or past expiry, weak
(RSA under 3072 bits) or deprecated (DSA) keys, keys older than five years,
hosts still using a saved password when a key is available, and passwords
that haven't changed in a while. Everything is computed locally from what's
already in the vault; nothing is sent anywhere, and nothing is fixed
automatically. The connection log on the **Vault** screen (local to this
computer, never synced) shows when and how long each session lasted.

## Auditing a server's hardening

Open a host's detail view (the **Monitor** button in Topology, the gauge icon on a host's card in Fleet, or **Open detail
view…** in a host's details; the host needs saved credentials) and choose the **Security** tab. Nothing runs until you
press **Run the audit**. It is a read-only check of that Linux server, made with the same saved credentials as the rest of
the window. It looks at six things:

- **SSH:** root login, password logins, empty passwords, public keys, attempts per connection, X11 forwarding, idle
  timeouts, who is allowed to log in, and old ciphers, MACs and key exchanges.
- **Network:** databases, caches and the Docker API open to the network, other services listening on every interface, and
  whether a firewall is on and denies incoming traffic by default. When it can read the firewall's rules it also knows
  whether a listening port is let through, and does not report one the firewall blocks.
- **Privileges and users:** accounts with root's user id or with no password, who can read the password hashes, passwordless
  or wildcard `sudo` rules, service accounts with a login shell, set-uid programs that should not be, and command
  directories other people can write to.
- **Kernel:** packet forwarding, source routing, redirects, SYN cookies, reverse-path filtering, link protections, and what
  ordinary users may read of the kernel log and addresses.
- **Containers:** the Docker socket's permissions, published ports that skip the host firewall, privileged containers and
  containers running as root (rootless Docker is recognised).
- **Updates and logging:** automatic security updates, security updates waiting, a log collector, `auditd`, and
  `fail2ban` or CrowdSec, including whether the SSH jail watches the port sshd really uses.

Each check **passes**, **fails** or is **not checked**. A failure has a severity (critical, high, medium, low), the file or
setting it is about, what was found, the risk, and the fix as text to read and apply yourself. The fixes are written to be
safe to try (for example a reload that keeps your session, a runtime change before a permanent one), but SSHVault never
applies them. The score is the share of the checks that could be judged; checks that could not be made are never counted
as passed, and the score shows the range it could fall in once they are known. **Copy as text** gives the whole report for
a ticket.

The audit runs as the account the window connected as and never uses `sudo` or asks for a password. A normal account cannot
read the SSH drop-in files, `sudoers`, the firewall's rules or `/etc/shadow`, so those checks come back as *not checked*
together with the exact command for someone with root to run. Connect as root, or have root run them, to complete the
picture. It sends nothing off the server except what it reads back to this window, installs nothing, and never prints a
password hash. **What it runs** shows the script.

## Known hosts

The first connection to a server shows its fingerprint and asks whether to
trust it. Trusted keys are stored in the vault, so your other computers
don't ask again. If a key changes, the connection stops and you see the old
and new fingerprints; replacing the key needs you to type `replace`. The
**Known hosts** screen lists every trusted key with its history, and can
import your existing `~/.ssh/known_hosts`.

## Troubleshooting

**The terminal is blank or garbled on Linux.**
Some GPU and driver combinations misbehave with WebGL in WebKitGTK. Try
starting with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. xterm.js falls back to its
slower DOM renderer when WebGL is unavailable.

**The terminal says the host key changed.**
The server presented a different key from the one trusted before. If you
expected this, for example because the server was reinstalled, reconnect
and replace the key after comparing fingerprints. If you didn't expect it,
don't connect.

**"master password is incorrect" on a second computer.**
Check that the sync client has finished downloading `vault.json`, and that
you chose the same folder as on the first computer.

**Changes from another computer don't appear.**
Check that the sync client is running and has finished syncing. Comparing
the **Revision** value on each computer's **Vault** screen tells you whether
they hold the same data.

**"Another device changed the same item" when saving.**
Someone (or you, on another computer) edited the same field before the
change synced. The current version is now shown; make your change again.

**A forwarding rule shows "cannot listen on …".**
Another program is using that port. Pick another port, or use `0` for a free
one.

**ssh-agent authentication fails with "no ssh-agent available".**
SSHVault found no agent. An app opened from the desktop menu often doesn't see
the `SSH_AUTH_SOCK` your terminal has. Open **Settings → Connections →
Hardware keys and the system SSH agent** and enter your agent's socket (in a
terminal, `echo $SSH_AUTH_SOCK` prints it). On Windows, start the **OpenSSH
Authentication Agent** service or Pageant.

**"the ssh-agent would not sign with …".**
The agent has the key but answered no. For a hardware key: plug it in, and
touch it when it blinks during the login. Check that `ssh` works with the same
key from a terminal.

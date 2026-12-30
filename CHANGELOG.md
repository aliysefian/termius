# Changelog

Every notable change, newest first. Dates are when the release was tagged.
This file is also shown in the app itself, under **Settings → Updates →
View changelog**.

## 0.70.1 - 2026-12-30

- **New:** the tunnel form can check whether the local port is free before you save the tunnel.
- **Fixed:** pressing **Enter** on the **Favorites** heading in the host list opened a host instead of folding the section.
- **Fixed:** screen readers and voice control. The host list, the database explorer and its document tabs, the log table and the host pickers are now announced correctly, buttons that show a choice (such as the log filters) say it in their name, and faint text in the database, log and tmux views is easier to read. In the database view, **Delete** on a document tab closes it.
- **Security:** updated the libraries used to talk to the Linux desktop (zbus and zvariant) and the package manager used to build the app, which had published security advisories.
- **Security:** a copy built with an update-signing key no longer installs an update that has no signature; it links to the release page instead. Published releases are not signed yet, so nothing changes for current installs.

## 0.70.0 - 2026-12-29

- **New:** **Sudo password**. A saved SSH host can offer to fill the password when `sudo` asks for it: one click or **Ctrl+Shift+Y** sends it once, and nothing is sent by itself. It is off by default: turn it on under **Settings → Connections → Sudo passwords**, then set it per host under **Connection → Sudo password**, using the login password, a separate password or a Keychain password. The first fill asks for the master password, and nothing is sent unless the server confirms that `sudo` is really waiting in that terminal and hides what is typed. Older versions of SSHVault ignore the setting; saving the host in one drops it, which leaves it off.
- **Fixed:** restarting a local service could fail with "port in use" if SSHVault started another program at that moment.

## 0.69.0 - 2026-12-29

The 0.68.0 installers were never published, so its changes, listed below, arrive with this release too.

- **New (experimental):** **Insights**, a side-rail page that checks the SSH hosts you choose and flags full disks, memory, CPU and load pressure, hot CPUs, unhealthy containers, failed services, fast-growing disks and hosts that could not be read, with what to look at next. It needs no AI. Checks run when you ask, or in the background if you switch that on.
- **New (experimental):** encrypted check history with a **Timeline**, and health and "what is reached through this host" on the **Topology** map.
- **New (experimental):** an optional **AI assistant**, off by default. Switch it on under **Settings → Integrations → AI assistant**, then add your own provider (Sub2API, OpenAI, Anthropic, Gemini, OpenRouter, a local model server and others) and test the connection. It comments on your Insights checks. You see the exact request before it is sent; host names, addresses, credentials, logs and files are never part of it, and the model cannot run anything. API keys are kept in the system keychain. It has been tried with a real local model server, not yet with commercial providers.
- **Fixed:** the host security audit failed on a server that runs a container with no port map.
- **Security:** updated the bundled libraries that had published security advisories (cookie, curve25519-dalek, libz-sys, p521, serde_json and url).

## 0.68.0 - 2026-12-13

- **Fixed:** large file transfers no longer fail on one slow reply or a dropped connection. The SFTP request timeout is 60 seconds instead of 10, and after a network error each file is continued from where it stopped, up to 5 times, reconnecting first. The transfer list shows "Connection lost, continuing".
- **Fixed:** **Retry** on a move now continues partial files instead of starting over, and hosts that use SCP can continue partial downloads and uploads too.
- **New:** **Network Diagnostics** next to Tunnels (the same side-rail entry now has tabs). Check a TCP connection, look up A, AAAA, CNAME, MX, TXT or NS records, send one HTTP request and read the answer, read a server's TLS certificate, or test whether this computer can listen on a port. Each check can be cancelled and copied. The certificate is always verified: an untrusted one is reported as not trusted, with the details the server presented, and the HTTP check refuses it. Authorization, cookie and token values are hidden in what is shown, and only the start of a large body is kept.
- **New:** **Local Services**: an HTTP file server (read-only downloads from one folder, with an optional listing) and a webhook receiver (answers with a fixed reply and keeps the requests it gets so you can inspect them). They listen on this computer only, never start by themselves, stop when SSHVault locks or closes, and can stop on a timer. The file server serves only files inside the chosen folder: `..`, encoded and backslash spellings, links that lead outside, special files and dot-files (unless allowed) are refused, and any other website cannot reach it through your browser. The receiver hides credential headers and password and token fields, keeps a body preview only if you turn it on, refuses bodies over its limit and more than 20 requests a second, and never runs anything because of a request. To reach a service from another computer, **Share through an SSH tunnel** opens the tunnel form filled in; nothing is created until you save it.
- **New:** the tunnel form warns when a local bind address such as `0.0.0.0` lets other computers on your network use the tunnel, and says that who can reach a remote forward depends on the SSH server's settings.
- **Changed:** vaults gain a `local_services` folder for saved service definitions. Older versions of SSHVault ignore it.

## 0.67.0 - 2026-12-06

- **New:** a built-in shell on Windows. When no WSL, Git Bash, MSYS2 or Cygwin is installed and a `busybox.exe` is next to the app (in a `busybox` folder) or on your PATH, **Built-in shell (BusyBox)** appears in the local shell list, with `ls`, `grep`, `awk` and `sed`. It is never the default. The standard installer does not include BusyBox yet.

## 0.66.2 - 2026-12-03

- **Fixed:** a terminal in a detached window (**Open in New Window**) filled only the top half of the window, leaving the bottom empty. It now fills the window below the header and resizes with it.

## 0.66.1 - 2026-12-01

- **Fixed:** a terminal opened with **Open in New Window** closed again at once, and could end its session. The window heard a notice meant for the main window, let go of its own terminal and closed itself. Notices now say which window they are for, and a window that is closed or lost hands its terminal back to the main window instead of ending the session.
- **New:** when two or more saved connections share an address, the host list offers to **Group as server…** (or **Ignore**). Nothing is grouped until you choose.

## 0.66.0 - 2026-11-29

- **New:** detachable terminals. Right-click an SSH terminal tab and choose **Open in New Window**, or **Move to** another SSHVault window. The session is not touched: the same connection and shell, whatever was running keeps running, and the new window is given the output so far. Closing a detached window sends its terminal back to the main window. A tab with split panes, a local shell, Telnet, serial, Mosh, or a tmux session shown natively can't be moved yet, and the menu says why.
- **New:** File Integrity alerts now also go to Telegram, Bale and email when those channels are switched on in Monitoring.

## 0.65.0 - 2026-11-29

- **New:** **File Integrity** in Monitoring. Pick a host, choose which configuration files matter (accounts, SSH, administrator access, services, scheduled tasks, web server, database, containers, or your own paths), and approve what they look like now as the baseline. Each later scan reports what differs from it: a changed, added or removed file, with the time it last matched. A change becomes an alert in the normal Alerts list, so it goes wherever your alerts already go. It cannot say who made a change, and it never reads or stores a file's content, only fingerprints and permissions, kept encrypted on this computer and never synced.

## 0.64.0 - 2026-11-29

- **New:** servers. Group several saved connections to one machine (different accounts, ports or logins) under one server in the host list. Select two or more hosts and choose **Group as server…**. Each account keeps its own login, port, jump host and proxy, and nothing is merged or deleted. **Connect** on the server uses the account you mark as the default, or asks which account when none is marked. **Manage connections** renames the server, sets the default, adds or removes accounts, or ungroups everything. The Infrastructure Explorer draws grouped connections under one server row too.
- **New:** the Infrastructure Explorer is a full-width three-panel workspace, the rail entry is **Infra**, the inspector groups related resources by type, and a discovery status shows what failed, with a retry.
- **Fixed:** drop-down lists could be unreadable on some Windows and Linux systems.

## 0.63.1 - 2026-11-26

- **New:** **Infrastructure Explorer**, one inventory of your hosts, containers, services and tmux sessions. A tree on the left, a relationship graph and an inspector on the right, and buttons that open the item in the view that owns it. It reads what Containers, Ops and Tmux already hold, shows only relationships it could verify, keeps how fresh the data is apart from the status, and reads a host only when you open or refresh it.
- **New:** **Why is this running?** In the host metrics tables, investigate a process or a port. It shows the parent chain, every process listening on a port, and the systemd unit the process belongs to. It is read-only and needs nothing installed on the host.
- **New:** import SSH tunnels from a MobaXterm export (the `[PortForwarding]` section).

## 0.62.2 - 2026-11-19

- **Fixed:** drop-down lists could be unreadable, light text on a white list, on some Windows and Linux systems. The Tmux Monitor's **Live refresh** list was the worst case. Every list now uses the theme's colours, and the light theme no longer draws its lists in the dark colour scheme.

## 0.62.1 - 2026-11-18

- **Fixed:** the close (✕) button of the "Host key trusted" notice was hidden under the toolbar on the right of the terminal, so clicking it opened Find instead. The notice now stops short of the toolbar, its ✕ is a full-size button, and long host names and fingerprints are cut off with an ellipsis instead of overflowing. The Find bar sits under the notice instead of on top of it.

## 0.62.0 - 2026-11-16

- **Fixed:** typing `exit` could reconnect the terminal again. SSHVault told "the shell ended" from "the connection dropped" only by whether the server sent an exit status, and some servers do not (network gear, nested `su` and `sudo -i`, a shell started inside tmux). It now tells them apart by how the session ended: a closed or finished channel is the end of the session, and only a connection that died is retried. An exit status that arrives just after the end of the session is still shown.
- **Fixed:** a server that accepted the login and then cut the connection every time was retried for ever. After three tries in a row it now gives up and offers **Reconnect**; a connection that stays up for half a minute starts the count again.
- **New:** **Settings → Connections → Close tab when session ends**, off by default. On, a tab or pane closes by itself when you exit the shell (SSH or a local shell); off, it stays open with the `[session closed]` notice as before. A connection that dropped always stays open.

## 0.61.0 - 2026-11-15

- **New:** hardware keys. A YubiKey or another FIDO2 security key, a smart card or a PKCS#11 token logs in through the ssh-agent already running on your computer: add the key to that agent, then choose **ssh-agent** as the host's or credential's login. While the key waits for a touch, the terminal says so. **Settings → Connections → Hardware keys and the system SSH agent** shows which agent was found and the keys it holds, and lets you point SSHVault at a different agent socket (gpg-agent, yubikey-agent, a password manager's).
- **Fixed:** logging in with ssh-agent failed with "no ssh-agent available: Agent failure" as soon as one key in the agent could not sign, for example a security key that was unplugged or not touched. Each key is now tried in turn, and if none works the message names the key that would not sign.
- **Fixed:** an app opened from the desktop menu often could not find the agent your terminal uses. With no `SSH_AUTH_SOCK`, SSHVault now reads `IdentityAgent` from `~/.ssh/config` and then looks in the usual places agents keep their sockets. Agent forwarding uses the same agent.
- **Fixed:** a security key's file pasted in as a private key now says it cannot log in by itself and what to do instead.
- Tested with a stand-in for the device against a real OpenSSH server, not yet with a physical key.

## 0.60.1 - 2026-11-11

- **Fixed:** the 0.60.0 installers were never published, because the Linux build stalled while downloading its system packages. This release is the same app with the build repaired, so it is the first one that has the Terminal tab described under 0.60.0.

## 0.60.0 - 2026-11-11

- **New:** a **Terminal** tab in the Tmux workspace: a real terminal, attached to the selected session, that you can type in. It opens from **Live Terminal** (the preview's toolbar, the details panel, or a menu) on the selected window and pane, moves to another session on the same host without reconnecting (**Switch to it**), keeps its connection while you look at other tabs, and detaches when closed; the session keeps running. Hosts that run a command before or after connecting, and hosts that are not plain SSH, are pointed to Attach instead. The page's own shortcuts (Ctrl+F, `/`) are off while the terminal has focus, so they reach the shell.

## 0.59.0 - 2026-11-10

- **New:** the Tmux page is redesigned as a workspace. A header counts hosts, sessions, windows and panes (and, once measured, CPU and memory), with a refresh button, a **Live · Ns / Paused** choice and **New Session**. Under it: an explorer with status dots and per-session CPU and memory; a breadcrumb and tabs (**Panes Grid**, **Panes List**, **Windows**, **Session Info**, **Resources**); and an inspector that offers only the actions that fit what is selected, with destructive ones set apart.
- **New:** the grid draws a window's panes where tmux put them, using the window's own layout, and labels itself **Live Preview · Read Only**. A pane's tile can open its session in a terminal tab or show a menu of actions.
- **New:** a resizable, collapsible panel under the preview with **Output** (the selected pane's text, filter, regex, case, pane chooser), **Search** (all panes), **Events** (sessions, windows and panes that appeared or ended, renames, attach and detach, seen between readings) and **Activity** (what you did here and whether it worked). They are kept in memory only.
- **New:** a wide sidebar with a name beside each icon (the button at the bottom of the rail, or Settings), and drawers for the session list and details when the window is narrow.
- **Fixed:** the Tmux entry in the left rail had no name (its tooltip and label were missing), so it was only an unlabeled icon.

## 0.58.0 - 2026-11-10

- **New:** **Tmux** in the left rail: every tmux session on your hosts in one place, with no terminal open. Hosts hold their sessions, windows and panes in a tree you can walk with the arrow keys, search by host, session, window, pane title, command or tag, and manage from a menu: new, rename and kill sessions, windows and panes (killing asks first and says what is running), split right or down, resize, zoom. Add hosts from the bar above the list; a host that has no tmux says so and shows how to install it, and a host with no sessions offers **Create Session**.
- **New:** previews of panes without attaching. Select a session, window or pane to see its text with colours, or switch to the gallery to see every pane at once. Previews are snapshots, not terminals (they take no typing) and are read only for what is on screen, never while the page is hidden. **Search the output** of all the panes at once, by text or pattern, in the screen and the scrollback tmux still holds; nothing is saved or sent anywhere.
- **New:** **Attach** opens the session in a new tab, or beside the current terminal (split right or down), or moves the current terminal onto it. Closing a tab never ends a session, and a session can be switched without typing into whatever the terminal is running. Each session shows an estimate of its CPU, memory and processes.
- **New:** a **tmux panel beside SSH terminals** (the list button in the terminal's toolbar, its menu, or the command palette): the host's sessions and windows next to the terminal, on the side and at the width you choose, off per host if you like. Closing it leaves every session running.
- **New:** **Auto tmux** on a host (Edit host, off by default): attach to a session by name when a terminal opens, create it if it is missing, or always start a new one. It never starts tmux inside tmux, leaves a host without tmux alone, and can turn on tmux's mouse option for that session only. tmux's key bindings and config file are never changed.
- **Fixed:** the older tmux bar could attach you to the wrong session: tmux matches a session name by its beginning, so after `db` was killed it attached to `db2`. It now asks for the exact name. It also no longer loses a refresh requested while another was running, keeps its list when one refresh fails, and cannot be fooled by a window named like part of tmux's own output.
- **Safer:** names given to tmux are escaped, because tmux runs `#(command)` found in a name, and tmux's session numbers are checked against the server they came from, since a restarted server reuses them.

## 0.57.1 - 2026-11-10

- **Fixed:** the 0.57.0 release did not publish because one automated check failed once on macOS and passed on the identical code. The checks that watch the vault folder for changes made by another copy of the app no longer trip over older file events that macOS replays. Nothing in the app itself changes.

## 0.57.0 - 2026-11-08

- **New:** **Host Metrics**, an agentless view of a Linux host read over the SSH connection the app already keeps (nothing is installed on the host). Open it from a host's details or from the Fleet page. It shows CPU (total and per core, load, frequency), memory (a composition bar that never counts cache twice), filesystems (how full) and physical disks (read and write rates, busy share, latency) as separate things, and network speed per interface with RX and TX charts, peaks, since-boot totals and a choice of MB/s or Mbps. Bridges, tunnels, containers and members of a bond are left out of the total so the same traffic is never counted twice.
- **Honest numbers:** a figure that cannot be measured is shown as *Unavailable*, never as 0: the first reading, a host that rebooted, a long gap, a counter that was reset, a new interface. Speeds come from the host's own clock, so a slow connection does not skew them.
- **More hardware and activity:** temperatures (a sensor is called the CPU's only when its driver is a CPU's), NVIDIA GPUs (through `nvidia-smi`, asked at most every 5 seconds and never without a time limit) and AMD GPUs, a process list with search, sort, a tree view and signals (the host checks that the number is still the same program before sending anything, and a signal that gets no answer is never sent again), listening ports (copy an address, open an SSH tunnel to a port), and logins with SSH sign-in events and what could not be read, with the reason.
- **In the terminal:** a small CPU / RAM / Disk / network bar in the status bar and an optional side panel (left or right, resizable) with the same figures, temperature, GPU and the top processes. It is off until you turn it on for a host, and opening, moving or closing it never touches the SSH session.
- **Customizable dashboards:** each host's Overview is a 12-column grid of widgets you can drag, resize (by the corner or with Shift and the arrow keys), hide, show, change the look of, and add more of, with undo and redo. Save a layout per host, or as a template to apply to chosen hosts; applying one changes nothing but the layout.
- **Shared by design:** one connection and one reading per host serve every view, so opening several views of a host costs it one reading, not several. Locking the vault clears everything read.
- **Limits for now:** Linux hosts only (others say so and show no made-up figures); charts reach back one hour and are kept in memory only.

## 0.56.0 - 2026-11-04

- **New:** **a redesigned Operations workspace.** *Logs* is now a live multi-host console: a searchable host selector with chips, one compact stream bar (source, unit, priority, history, Follow / Stop Following), a status bar (LIVE, PARTIAL, DISCONNECTED, hosts connected, events a minute, last event, auto-reconnect), a filter bar (text, regular expression, severity exactly or "and worse", host, unit, time range, pause, export) and a virtual viewer that stays light with tens of thousands of events. Each event is attributed to the SSHVault host it came from, and opens to show its journal fields and the entries around it, read from the host's journal.
- **Reliable streaming in the backend:** one managed task per host over the existing monitoring connections, structured `journalctl -o json`, reconnection with growing waits that carries on from the last journal position (no repeats; a possible gap is flagged where it can't), cancellation that ends the remote command, a per-host rate limit with a dropped count, and secrets hidden before an event reaches the window.
- **Services:** runtime state separate from boot state, last state change, unit details, and a confirmation before stopping, restarting or disabling anything. **Security:** read-only first, with an overview of SSH settings, listening ports and logins that never asks for a password; changes need an explicit switch. **Alerts:** rules over followed logs (critical entries, repeated SSH login failures, failed services) that share the existing list, quiet hours and notifications, with first and last seen and repeat counts.
- **Fixed:** the first preferences of a new install were written into the defaults object itself, so "reset" could restore changed values.

## 0.55.0 - 2026-11-03

- **New:** **a redesigned Runbooks workspace**: a library (search, categories, favorites, recents, import and export), a Builder, YAML editor (with diagnostics and completion), Variables and Settings tabs, a run panel with host picker, strategies (sequential, parallel, rolling) and failure policies, a resizable live console, a preview of the plan, retry of failed hosts or from a failed step, history, schedules and 15 templates.
- **Runbooks can be YAML** as well as JSON; edits from the Builder keep comments and unknown keys.
- **New step types:** delay, HTTP check, TCP port check, download and Docker.
- **Fixed:** a required file parameter could never be run.

## 0.54.0 - 2026-11-03

- **New:** **a redesigned Databases workspace**: an explorer, editor and results, and an inspector, each resizable and collapsible, with the inspector and then the explorer turning into drawers on a narrow window. The explorer groups objects by kind with counts (Tables, Views, Functions, Procedures, Sequences, Triggers), loads only what you open, draws only the rows in view, searches every connection and, on PostgreSQL and MySQL, the server's own catalog, filters by object type, and has a context menu and full keyboard navigation.
- **SQL editor:** line numbers, dialect-aware highlighting and completion, Ctrl+Enter runs the statement at the cursor or the selection, Ctrl+Shift+Enter runs a script statement by statement with a result for each, format (Ctrl+Shift+F), comment, find, Explain, save and open queries, duplicate tabs, an unsaved dot, a Messages tab, a searchable history (each run with its time and outcome, kept as long as you choose, passwords in statements hidden) and a read-only mode (the connection's, enforced by the server, or a per-tab guard on PostgreSQL).
- **Table view** (PostgreSQL and MySQL / MariaDB): Data (paged on the server, sorted and filtered on the server, a row count only on request), Structure, Indexes, Constraints, Relationships (a diagram of foreign keys in both directions) and DDL.
- **Safer editing:** edits, new rows and deleted rows are held as pending changes, shown in the grid, reviewed as the exact statements, and saved together in one transaction: all or nothing.
- **Export a table** to CSV, JSON or INSERT statements in chunks, and **import a CSV** with encoding, separator, column mapping and a preview, in batches of 200 rows.
- **The grid** shows column types, resizes and reorders columns, selects and copies ranges (with headers, as CSV or JSON), opens a long or JSON cell in full, and searches the loaded rows.

## 0.53.0 - 2026-11-02

A security release. It fixes the High and Medium findings of a security review and updates the libraries SSHVault is built on. Your hosts, keys and vault are not changed.

- **Fixed:** **double-clicking a file in SFTP no longer opens it with the system's default program unless it is a text file, a picture or a common document.** A downloaded `.exe`, `.bat`, `.msi` or `.jar` could be started that way. Other types now show a notice; **Edit** in the menu still works for them. **Edit in local editor** now also refuses program and script types (`.exe`, `.msi`, `.bat`, `.lnk`, `.jar`, `.command`, and on Windows `.py`, `.sh`, `.js`, `.ps1`) before it downloads anything: use the built-in editor for those.
- **Fixed:** **RDP now checks that the server owns the certificate it shows.** The certificate was pinned by its fingerprint, but a machine on the network could present the real server's public certificate without holding its key and still pass the pin. SSHVault now verifies the handshake signature as well. A server that signs its handshake only with the old SHA-1 algorithm will no longer connect.
- **Fixed:** **agent forwarding is accepted only on a connection that asked for it.** A server could open an agent channel on any connection of a host with forwarding switched on, including ones that never requested it.
- **Fixed:** **copying to a Windows disk refuses file names Windows can't hold safely**: drive prefixes, `:` streams, reserved device names such as `CON` or `NUL`, trailing dots and spaces, and backslashes. The rule applies only when the destination is a Windows disk; a name with a backslash still copies to Linux and macOS.
- **Fixed:** **a remote file or session name that contains a control character** (a newline, an escape) is no longer offered by completion, typed by **cd here**, or listed from tmux and screen, because it could end up as a command in your shell. The file list shows such a name with the characters written out.
- **Fixed:** **a host's name, address, group and username can no longer hold a newline or other control character.** It is checked when a host is saved and when a `.svhosts` file is imported (a bad host is skipped, with a warning), and the SSH-config export leaves such a host out and says so in a comment. A host saved earlier with such a character, or with a space inside its address, has to be corrected before it can be saved again.
- **Changed:** the vault now says plainly that **changing the password does not revoke older copies of the vault**: the password protects the vault key and the key itself stays the same, so a copy taken earlier still opens with the old password. If the old password leaked, create a new vault and import your hosts into it.
- **Updated:** the SSH library (`russh` 0.65, which fixes two flaws a malicious server could reach), the TLS libraries, the Tokio runtime and the auto-update library, and the front-end build tools (Vite, Svelte, Vitest). Known advisories in the Rust dependencies went from 31 to 11, none of which has a fix yet; the npm ones went from 11 to 4, all low and none in the shipped app.

## 0.52.0 - 2026-11-02

- **New:** **a macOS app.** One download, `SSHVault_…_universal.dmg`, runs on Apple Silicon and Intel Macs: open it and drag SSHVault to Applications. It is not signed with an Apple Developer ID yet (that needs a paid Apple account), so macOS blocks it the first time: choose **System Settings → Privacy & Security → Open Anyway**. If macOS says the app is "damaged", run `xattr -dr com.apple.quarantine /Applications/SSHVault.app` once. The build and its tests run on a Mac in CI on every change, but it has had little use on real Macs, so please report problems. On macOS, **Check for updates** opens the releases page and you install the new `.dmg`; it does not replace the app in place.
- **Fixed:** on macOS, a vault in a folder reached through a link, such as `~/Dropbox` (a link on current Dropbox for Mac), never noticed changes made by another device. macOS reports the real path of a changed file instead of the one the vault was opened with, so every change was ignored. It is matched by the vault's own path now. Linux and Windows were not affected.

## 0.51.0 - 2026-11-02

- **New:** **a redesigned Monitoring page with real-time network traffic.** A header with the time range, live interval, Refresh and Add Monitor; cards for total, healthy, warning, critical and offline hosts; Overview, Hosts, Checks, Alerts, Rules and History tabs; and a searchable, sortable host table with CPU, memory, download and upload at a glance. Click a host for a resizable details panel (a slide-over on narrow windows) with Overview, Network, Resources, Checks, Alerts and History tabs, and an Open SSH Terminal button.
- **Network tab.** Per-interface download (RX) and upload (TX) speed, totals since boot, packets, errors and drops, link use, a bytes or bits switch, and an RX/TX chart with hover values, gaps for missing readings and ranges that are offered only when that much history exists. Speeds come from the host's interface counters over SSH (Linux); a host without them says so instead of showing 0. New rules can watch download and upload speed. Existing hosts, rules, channels and history are unchanged.

## 0.50.0 - 2026-11-01

- **New:** **a redesigned Containers page.** A host selector and runtime box at the top, four cards counting total, running, stopped and unhealthy containers, and tabs for Containers, Images, Volumes, Networks and Compose with their counts. One toolbar has search (now also by Compose project and service), a status filter (running, stopped, paused, restarting, failed, unhealthy), Projects or Flat grouping, columns you can show and hide (remembered, and dropped automatically as the window narrows) and refresh. Rows keep to a few actions: **Stop** or **Start**, **Logs** and a menu with Restart, **Pause**, **Resume**, Open Terminal, Inspect, copy ID and name, and Delete. Compose projects are grouped with how many are running and unhealthy, can be collapsed (remembered), and have start, stop, restart, take-down and a details button.
- **A details drawer.** Click a container to see **Overview** (ports, networks, mounts, restart policy, entrypoint), **Logs** (live, searchable, errors and warnings coloured), **Stats** (CPU, memory, network, disk with a chart, only from real readings), **Inspect** (a searchable tree that hides secret-looking environment values until you reveal them) and **Terminal** (a shell in the drawer; closing it never stops the container). A published port on a host opens through a tunnel instead of a wrong local address. Tick several containers to start, stop, restart or delete them together. Volumes, networks and images can be inspected too. Containers can now be paused and resumed.

## 0.49.1 - 2026-11-01

- **Fixed:** the Windows build's checks failed on a port-knock timing test, because Windows takes the whole knock timeout to refuse a connection to a closed port. The test now measures the waits with UDP knocks. Nothing changes in the app.

## 0.49.0 - 2026-11-01

- **New:** **port knocking.** In a host's **Route** tab, switch on **Port knocking**, type the sequence (`7000, 8000:udp, 9000`: TCP unless you add `:udp`) and set the two delays. SSHVault sends the knocks right before every SSH, SFTP or file connection that reaches the host directly, so a server whose SSH port is hidden by `knockd`, `fwknop` or an iptables rule opens for this computer first. The terminal shows each knock as it goes (`Sending port knock sequence to host (1/3: 7000/tcp)...`), file connections show it while they connect, and **Test knock** sends the sequence on its own. Through a SOCKS5 or HTTP proxy the TCP knocks go through the proxy; UDP knocks can't, and a ProxyCommand isn't run for a knock. A host reached through a jump host is not knocked (the firewall would see this computer, not the jump host). Hosts saved before this keep working unchanged.
- **New:** **a Tunnels page.** Clicking **Tunnels** now opens a page for managing tunnels instead of a terminal with a narrow list. Four cards count the tunnels that are active, stopped and failed (from their real state); a table lists each one with its type, port mapping, host, state and uptime, with search and filters by type and state; clicking a row shows its **Overview**, **Configuration** and **Logs** beside the list (or over it on a narrow window). Start, stop, restart, edit, duplicate and delete are in each row's menu, and ticked tunnels can be started, stopped or deleted together, with a partial failure reported as one. **Create Tunnel** is three steps (type, details, review) and only starts the tunnel if you leave that box ticked. **Open SSH Terminal** opens a terminal to the tunnel's host and leaves the tunnel alone.
- Tunnels keep a log of what they did (connecting, the SSH connection, the listener, connections that failed, errors, stopping), bounded to 200 lines each with passwords, keys and tokens removed. **Restart** now waits until the old listener is gone before starting again, and a remote forward whose SSH connection drops is shown as **Failed** instead of **Stopped**. The backend checks a tunnel's addresses and ports and refuses two tunnels that want the same local port. A tunnel can have a **description**. **Import / Export** saves and loads tunnel definitions as a file (host names and forwarding, no credentials).

## 0.48.0 - 2026-10-31

- **New:** **icon-first workbench.** The left rail is icons only (the "names under icons" switch in Settings is now off by default), the hosts list is a rounded card with one search box, a **+** and one **filter** menu (environment, tag, sort, reachability check, import and export), Favorites come first, and each host is one line: status dot, name, and its DEV/STG/PROD badge. The address shows for the host you are on and in the tooltip for the rest, and the host you are connected to is outlined. With one pane, the terminal has no header row: **find, split, Config Time-Machine and more** sit in a small icon bar in its corner, with port-forward and agent-forwarding badges beside it. The right panel's tabs are icons, its **Files** tab has back, forward and up with a ⋮ menu on each row, and the bottom panel keeps **side-by-side terminals**, each with its own header. The status bar shows the environment, host, address, latency and protocol, with icons for the agent, command line and tunnels. **Shell focus** (Ctrl+Alt+\\) now also puts the rail away. New darker navy palette.

## 0.47.0 - 2026-10-30

- **New:** **terminal workbench layout.** A top bar with a search box (Ctrl+K), quick actions and layout switches, host tabs drawn as pills, and two panels that open around the terminal and put away again: a **right panel** (**Files** of the host you are on, **Session** details, **Snippets**) and a **bottom panel** with its own real terminals (a new shell on the focused host), the list of open sessions and the connection log. Panels are independent, resizable (drag the edge, double-click to reset) and remember their size, tab and whether they were open. **Ctrl+Alt+B** toggles the right panel, **Ctrl+Alt+J** the bottom panel, **Ctrl+Alt+T** opens a terminal in the bottom panel, and **Ctrl+Alt+\\** is **Shell focus**: every panel hides, and pressing it again restores exactly what was showing. Shells in the bottom panel stay connected while it is hidden. On a small window a panel that would squeeze the terminal is left out. The right panel also has a **Processes** tab: the busiest processes on the host you are on, read every five seconds over SSH while the tab is in front. The host list puts **Favorites** at the top, shows each host with a green dot while a terminal to it is open, and keeps its header to three buttons (check reachability, a menu with sort and import/export, and New host). The status bar now says "Connected to host (address)" with the protocol, latency, terminal size and the time beside it.

## 0.46.0 - 2026-10-30

- **New:** **security audit of a Linux server.** Open a host's detail view (the **Monitor** button in Topology, the gauge on a host's card in Fleet, or **Open detail view…** in a host's details) and choose the new **Security** tab. Press **Run the audit** and SSHVault reads the server and tells you what is weak: SSH settings (root and password logins, empty passwords, who may log in, old ciphers), databases and the Docker API open to the network, the firewall, accounts and `sudo` rules, set-uid programs, kernel settings, Docker containers, automatic security updates and security updates waiting, and whether logging and `fail2ban` are running.
- Each finding has a severity, the file or setting it is about, what was found, the risk, and the fix as text to read and apply yourself. **Nothing is changed on the server**, nothing is installed, and nothing runs until you press the button. **Copy as text** gives the whole report for a ticket.
- It runs as the account the window connected as and never uses `sudo` or asks for a password, so what that account cannot read (the SSH drop-in files, `sudoers`, the firewall rules, `/etc/shadow`) is shown as **not checked** with the command for someone with root to run. Those checks are never counted as passed, and the score shows the range it could fall in once they are known. **What it runs** shows the exact script.

## 0.45.0 - 2026-10-30

- **New:** **Telegram and Bale alerts can go through a proxy.** If your network blocks Telegram (or Bale), open **Settings → Notification channels**, and under Telegram or Bale pick a **Proxy**. The list is the SOCKS5 and HTTP proxies you already saved under **Groups and Proxies**; a proxy that runs a command can't carry alerts.
- Alerts then go out only through that proxy, and the proxy looks up the service's name, so nothing on this computer resolves it. If the proxy is down, refuses its login or was deleted, the alert is shown as failed instead of being sent directly, and the message says which proxy it was. The proxy's password is never shown in an error. Saving checks that the chosen proxy still exists, and **Send test message** uses it too.

## 0.44.1 - 2026-10-29

- **Fixed:** importing from MobaXterm sat on "Reading config…" forever when the same session name was used in more than one folder (for example `web-01` under both `Prod` and `Stage`), which a file with several folder levels often has. Every host is now imported, and a name used more than once gets its folder added, such as `web-01 (Prod/EU/Web)`; the import window says how many were renamed. Before this fix, the repeated names would also have been skipped as "already exists".
- **Fixed:** if a MobaXterm file gives no SSH hosts, the import window now says why: which sections the file has, or that it only holds other kinds of session (RDP, VNC, …).
- **Fixed:** a MobaXterm configuration export that was saved with a password (the file starts with `_@`) is now named as encrypted instead of looking empty. This app cannot open those yet: export the sessions again without a password, or use **Export sessions** to make a `.mxtsessions` file.

## 0.44.0 - 2026-10-29

- **New:** **two-factor codes.** Some servers ask for a "Verification code" after your password or key. SSHVault can now answer that question for you from a secret saved on a credential (the Base32 secret your authenticator app showed, or the `otpauth://` link from its QR code). **It is off until you turn it on**, under **Settings → Connections → Two-factor codes**, and that applies to this computer only. With it off, or with no secret saved, the server's question reaches you as before and you type the code yourself. The credential form shows the code it makes right now, so you can check it against your app before saving.
- It works for a password followed by a code, and for a key followed by a code. A code goes only to a question that asks for one, and the password only to a password question. Duo, push approvals and PINs are not answered. If a server asks for a password after a key login, nothing is sent.
- A second factor saved next to the first protects less: anyone who can open your vault can log in without your phone. Leave the secret out for any server where that matters. The secret is shown only after your master password, and it is left out of host exports unless you include secrets.
- A server refuses a code it has already accepted, so a second connection to the same host and user within the same 30 seconds waits for the next code.
- Not yet tried against a real server with `pam_google_authenticator`; it is tested against a test server that asks the same questions.

## 0.43.3 - 2026-10-29

- **Fixed:** pasting with **Ctrl+Shift+V** in a terminal put the text in twice. It now pastes once, in both normal terminals and tmux panes.

## 0.43.2 - 2026-10-28

- **Fixed:** importing from MobaXterm failed for the usual setup, a MobaXterm with no master password. Its saved passwords could not be read, and the import stopped with nothing imported, hosts included. Those passwords now come along without typing anything. If you did set a master password, enter it in the box: the import says when a file needs one and imports nothing until it has it, and one password that cannot be read no longer stops the rest. Passwords that MobaXterm 25 or later protects with a master password use a newer layout that this app reads from a third-party description, not yet tried on a real file.
- **New:** you can choose a MobaXterm configuration export (`MobaXterm configuration (…).mobaconf`) directly. When a file has no saved passwords, the import window lists the sections it does have.
- **Fixed:** a MobaXterm file that began with a byte-order mark lost its first section, and a file over 1 MB or saved in Windows' ANSI encoding was refused. Both are read now.

## 0.43.1 - 2026-10-28

- **Fixed:** the 0.43.0 installers were not published because the build failed. 0.43.1 has the same changes (MobaXterm saved-password import) and builds.

## 0.43.0 - 2026-10-28

- **New:** importing from MobaXterm can bring the **saved passwords** along. Choose `MobaXterm.ini` (not an exported `.mxtsessions` file, which holds none), and the preview shows which hosts have one. Enter the MobaXterm master password and the passwords are decrypted on this computer and stored in the vault as each host's own credential. If you never set a master password, MobaXterm uses your Windows user name and computer name, `user@computer`, which is filled in for you on Windows. A master password that does not fit imports nothing. The decrypted passwords never pass through the window.

## 0.42.0 - 2026-10-28

- **New:** **website checks** on the Monitoring page. Add web addresses to a host, one per line, and it checks that each answers with the right status (any 2xx or 3xx unless you name one), how long it takes to start answering, and, for https, how many days the certificate has left. You can also require some text on the page. New rules: **site down**, **site response time** and **certificate expiring**. Redirects are not followed, so a site that answers `301` shows `301`.
- **New:** **scan ports.** The radar button on a watched host tries a list of ports (`common`, or `22, 80, 8000-8100`, up to 1024 at a time), like `nc -z` for many ports, and lists the ones that answer. Tick the open ones and press **Watch** to turn them into port checks. A scan runs only when you ask, one at a time, and only on a host in the list.

## 0.41.0 - 2026-10-28

- **New:** a **Monitoring** page that watches hosts in the background and tells you when one changes state. A host doesn't have to be a saved SSH host. Checks: **ping** (is it up, packet loss, latency), **TCP ports** (is the port open), and **CPU, memory and disk** over SSH with a saved host's credentials. Rules say when a reading is a warning or critical; a state changes only after several checks in a row agree, and you are told once when it changes, not on every check.
- **New:** alerts can go to **Telegram**, **Bale** and **email**. Set them up under **Settings → Integrations → Notification channels**, each with a test button. Bot tokens and the SMTP password are kept in the encrypted vault and never shown again after saving. Messages carry only the host's name unless you choose to include its address. Nothing is sent unless a channel is switched on.
- **Changed:** monitoring runs only while the vault is unlocked and SSHVault is running; locking the vault (including auto-lock) stops it. The Alerts tab under Ops is unchanged.

## 0.40.1 - 2026-10-28

- **Fixed:** the installers for 0.39.0 and 0.40.0 were not published because a code-style check failed in the build. 0.40.1 has everything from both releases (Ásbrú and MobaXterm import and export, and the new Windows local terminal defaults) and the checks pass.

## 0.40.0 - 2026-10-28

- **Changed:** on Windows, a new local terminal now opens the first Unix-like shell found, in this order: WSL, Git Bash, MSYS2, Cygwin. Only if none is installed does it use PowerShell, then Command Prompt. Before, it always opened Command Prompt. Pick another under **Settings → Local terminal**.
- **New:** MSYS2 and Cygwin are found and listed with the other local shells.
- **New:** when no Unix-like shell is installed, the local tab, the shell menu and Settings say that `ls`, `grep` and `awk` may not work, and what to install.
- **Fixed:** a custom local shell whose path has spaces, such as `C:\Program Files\Git\bin\bash.exe`, did not start. Paths with spaces now work, and double quotes keep a path together. **Browse…** next to the custom command picks the program.
- **New:** a **Local Terminal** quick action on the Dashboard.

## 0.39.0 - 2026-10-27

- **New:** import hosts from **Ásbrú Connection Manager** (`asbru.yml` or a file from its Export dialog) in the import window, with its folders kept. Only SSH connections are imported; saved passwords are left behind, and the import says how many.
- **New:** export your hosts for **MobaXterm** (`.mxtsessions`) or **Ásbrú**, under **Settings → Use your hosts from the command line**, to move to or try those apps. The files hold names, addresses, ports, users, key file paths and folders. Never passwords or keys.
- **Changed:** MobaXterm and Ásbrú imports now show each host's folder in the preview, and hosts that share a name in different folders are renamed ("name (2)") instead of skipped.

## 0.38.0 - 2026-10-27

- **New:** every host in the Dashboard's Host Status table has a **Monitor** switch, so you can turn monitoring on or off for that host right there. Before, a **Monitor** button showed only while a host was off, and a host you turned off kept showing its last numbers. Now it says "Monitoring is off". A host with no saved credentials can't be switched on, and its row says why.
- **New:** filter the Host Status table by text (name, address, group or tag), by status, by whether it is monitored, and by group, with a "3 of 12 hosts" count and a Clear button. Sort it by clicking the Host, Address, CPU, RAM, Disk, Monitor or Status heading; click again to reverse. Usage columns start with the highest first, and hosts with no reading stay at the bottom either way. The tiles above still count every host.

## 0.37.1 - 2026-10-26

- **Changed:** the Dashboard's usage bars are green under 50%, yellow from 50% and orange from 80% (0.37.0 had the two colours the other way round).
- **Fixed:** in the tmux session bar, **Attach (Standard CLI)** did nothing when the terminal was already inside tmux, because tmux refuses to nest sessions. In that case it now switches to the chosen session. From a plain shell it still attaches, and it leaves any other terminal attached to the host alone. **Attach (Native GUI)** and **New Session** still need a shell that is not inside tmux.

## 0.37.0 - 2026-10-26

- **New:** a Dashboard page, first on the left rail. At the top: the version, how long SSHVault has been running, the health of your vault, and how many hosts answered a connection check. Below, your host, credential and active-tunnel totals; each host with its address, CPU, RAM and disk bars (green, then orange from 50%, yellow from 80%) and an Online or Offline badge; quick actions for adding a host or credential and opening Settings or the Vault screen; and your recent sessions, newest first. Usage bars show for hosts you turned monitoring on for. For the others, a **Monitor** button turns it on. Nothing is read over SSH until you do.
- **Changed:** file browser (SFTP), Remote Desktop and VNC sessions are now listed in the connection log on the Vault screen, next to terminal sessions. The log still stays on this computer.

## 0.36.2 - 2026-10-26

- **Fixed:** removing a volume that was never given a name showed its whole 64-character ID in the confirmation. It now reads "anonymous volume 6a080e735935", and the volumes list and "Remove unused…" show the same short ID.

## 0.36.1 - 2026-10-20

- **Fixed:** the 0.36.0 installers were not published because a code-style check failed in the build. 0.36.1 has the same app as 0.36.0 and the checks pass.

## 0.36.0 - 2026-10-20

- **New:** Config Time-Machine (off until enabled in Settings, Safety). Before you edit a watched remote file (`/etc/**` and others) with `vim`, `nano`, `sed -i`, `tee` or the SFTP editor, a copy is kept on this computer, encrypted with your vault key. Open the history from a terminal's header or a host row to scrub through versions, compare them with the file on the server, and restore one. The current file is saved first.

## 0.35.0 - 2026-10-20

- **New:** Security Cockpit in Ops. Firewall view for ufw, firewalld, nftables and iptables, with a safeguard against locking yourself out, an "Allow my IP" button with optional expiry, and rule delete. Intrusion radar with logged-in sessions, fail2ban jails and the top failed-login sources. SSH key manager for `authorized_keys`: add from the vault, revoke, and rotate with a login test before the old key is removed. Everything runs over its own connection, so nothing lands in your shell history.

## 0.34.1 - 2026-10-20

- **Fixed:** the 0.34.0 installers were not published because one automated test failed (the tmux/screen probe's read-only check matched a harmless field name). 0.34.1 has the same app as 0.34.0 and the tests pass.

## 0.34.0 - 2026-10-19

- **New:** tmux and screen sessions on a host are found as soon as you connect, over a separate channel so your shell prompt is untouched. A bar under the tab strip lists them with a hover preview (windows, running programs, last attached) and offers **Attach (Native GUI)**, **Attach (Standard CLI)** and **New Session**.
- **New:** native tmux mode (`tmux -CC`). tmux windows become tabs, panes become real terminals placed where tmux puts them, and the mouse wheel, text selection and copy work without tmux's copy mode. Scrolling past the top fetches older lines from tmux. Split, new window, close pane (asks first if a program is running), drag-to-resize dividers and **Detach** (Ctrl+Alt+D) are buttons. Everything keeps running on the host after you detach.
- **New:** on a host with tmux older than 1.8, or only screen, the bar offers one-click buttons for the usual prefix keys instead.

## 0.33.4 - 2026-10-18

- **Fixed:** the 0.33.3 installers were not published because one automated test failed on Windows. 0.33.4 has the same app as 0.33.3 and the tests pass.

## 0.33.3 - 2026-10-18

- **Fixed:** the 0.33.2 installers were not published because one automated test failed on Windows. 0.33.3 has the same app as 0.33.2 and the tests pass.

## 0.33.2 - 2026-10-18

- **Fixed:** closing a terminal and reconnecting it straight away could be refused as "already connected". The pane is now released before the app is told it disconnected.
- **Fixed:** the 0.33.0 and 0.33.1 installers were not published because the automated tests did not pass on Windows and Linux. 0.33.2 has everything in 0.33.0.

## 0.33.1 - 2026-10-18

- **Fixed:** the 0.33.0 installers could not be built because of a mistake in how connections to an unsaved `user@host` were set up. 0.33.1 has everything in 0.33.0 and builds.

## 0.33.0 - 2026-10-18

- **New:** edit a file where it is. Double-click a text or settings file in the Files view (or press Ctrl+E) to open it in an editor inside the app, with colours for nginx, YAML, JSON, TOML, systemd units, shell scripts, Dockerfiles and .env files. The header shows the host and its environment, the full path, the permissions and the owner. Ctrl+S saves it back in place, so it keeps its owner and mode, and nothing is written to your disk. If the file was changed on the host after you opened it, you are asked before it is overwritten.
- **New:** when a file is not yours to write, the editor offers to save it with `sudo`. sudo's password, if it needs one, is asked in a masked box, used once and not kept. The new file is copied over the old one rather than moved, so the owner and mode stay as they were.
- **New:** either pane in the Files view can show This computer or any host. Copying between two hosts goes straight from one connection into the other without touching your disk, and the queue shows it: the source, the speed, the relay and the destination. Folders with many small files go as a single tar stream between the two hosts when both have tar, and every byte of that stream is checked on the way: only the files and folders that were asked for can arrive.
- **New:** when a name is already in the destination, the overwrite dialog shows both files' size, time and SHA-256 side by side, says so when they are identical, and can show exactly which lines would change (in one column or two). Choose Overwrite, Backup & replace (the old file is kept as name.bak), Keep both or Skip, for one file or for all of them.
- **New:** Follow terminal folder (the link button in a pane's header): the file browser goes to the folder of the terminal in front when it changes, for the same host. For a shell that does not report its folder, one click types the line that makes it do so. A folder's menu now has Open in terminal (cd here).
- **Fixed:** a long session of file copies could stop with "handle limit reached": each file read over SFTP left a handle counted as open for good, so a big folder, or many cancelled copies, used up the server's limit. Files are now closed properly, including when a copy is cancelled.
- **Changed:** double-clicking a text file now edits it in the app. Edit in local editor is still in the right-click menu.

## 0.32.0 - 2026-10-18

- **New:** a route bar in each terminal's header shows the way to the host as a row of hops: this computer, every jump host, the host. Each hop has a dot (green, amber when it is slow or missed a check, red when it dropped) and the time each link adds. Click a hop for its address, uptime, host key and fingerprint, and to reconnect the session or open a shell on that hop. The Tunnels list shows the same route for rules whose host is behind a jump host.
- **New:** when a server in a terminal prints that it is listening on a port (Vite, Next.js, Uvicorn, Django, Express, Go, Docker and more), a small notice offers to forward it. One click makes the tunnel, which then sits in the terminal's header with Open in browser and Stop. Watching the output never slows the terminal, even for a huge log.
- **New:** for hosts that forward your SSH agent, a switch in the terminal header turns forwarding off, on, or on for five minutes, after which it ends by itself (and cuts the agent connections already open). A host can start every session with it switched off.
- **New:** every time a host with your agent forwarded asks for a signature, a notice names the host and the key. A new Safety setting makes each one wait for your yes.
- **New:** Diagnose connection, from a host's hover buttons or its details: a side panel that checks the name (A, AAAA and reverse records), the TCP connection against the SSH key exchange, the route with packet loss per hop, and a login, then says where the connection most likely fails (your network, a hop or firewall, the bastion, a closed port, or a rejected key). It opens no shell and runs nothing on the host.
- **Changed:** the host row's hover buttons now include Diagnose.

## 0.31.1 - 2026-10-18

- **Fixed:** the build for 0.31.0 stopped on Windows because two database tests (cancelling a running rqlite or Elasticsearch request) failed on slow machines. The tests are fixed. The app itself is unchanged from 0.31.0.

## 0.31.0 - 2026-10-18

- **New:** host rows show a reachability dot (green, red, or grey if not checked), the user, address and port in monospace with the jump host and ping on the second line, and Connect, SFTP and Copy address buttons on hover. Ctrl+E on a selected host opens its files.
- **Changed:** a production terminal no longer has a red banner across the top. It has a thin red border instead, and its tab shows a PROD pill (STG and DEV for the other environments) before the host name.
- **New:** the status bar shows the focused session's protocol, ping, encoding and terminal type.
- **New:** in the file panes, files have icons by type (folder, code, archive, config, key, image, text), sizes and dates line up, and hovering a row shows Download or Upload, View, Edit, Rename and Delete. Ctrl+L types a path.
- **New:** the transfer list shows each transfer's speed and time left and the total speed, and can be folded away to a thin progress bar.
- **New:** the terminal colour themes in Settings are previews of a terminal in each scheme's own colours.

## 0.30.7 - 2026-10-17

- **New:** export your hosts to one encrypted file and import it into another SSHVault. The file keeps your groups and folders, jump hosts, logins (user names and, if you choose, passwords and private keys), keys and proxies, and is protected by a passphrase you choose. Export everything or just one group. Open it from the host list's toolbar or the command palette.
- **New:** when you import, a host whose name is already used in the same group is listed, and for each one you choose to keep both under another name (a free name is suggested) or skip it. Nothing you already have is changed or removed, and a proxy command from a file always arrives switched off until you approve it.

## 0.30.6 - 2026-10-16

- **Fixed:** the file panes (SFTP, SCP and FTP) did not scroll: a long folder was cut off and the Upload / Download button fell off the bottom of the window. Each pane now fits the window and its list scrolls.
- **Fixed:** opening folders quickly could show the wrong folder's files, because a slow earlier listing replaced the newer one. A folder that fails to load no longer keeps showing the previous folder's files.
- **Fixed:** FTP servers without MLSD, and those listing in ISO dates, ACL marks or the IIS style, could show a folder as empty or with garbled names. These listings are now read correctly, and a listing that still cannot be read is reported instead of shown as empty.
- **Fixed:** on FTP, a link to a folder now opens like a folder, and deleting a folder no longer follows a link into its target on servers that list links as folders.
- **New:** Quick look shows Markdown files (.md) rendered, with a Source switch. Tables, numbered lists, quotes and rules are supported, and nothing in the file can run or load.

## 0.30.5 - 2026-10-11

- **New:** the database query editor now highlights SQL and offers context-aware PostgreSQL and MySQL completion for schemas, tables, aliases and columns. Metadata is loaded lazily from the active connection.
- **Safety:** destructive database statements still require explicit confirmation before they run.

## 0.30.4 - 2026-10-10

- **New:** a Fleet panel in the sidebar, next to Favorites. It lists your hosts under their groups, with a search box, an All / Up / Down filter, and each host's reachability and latency. The full Fleet page is one button away.
- **Fixed:** the Manage menu ran off the bottom of a short window and could not be scrolled. It now fits the window and scrolls.

## 0.30.3 - 2026-10-10

- **Fixed:** connecting to a Windows server over RDP could crash the app ("panic in thread tokio-rt-worker ... rustls crypto/mod.rs"). The TLS crypto provider is now chosen when the app starts.

## 0.30.2 - 2026-10-09

- **Fixed:** 0.30.1 was never published: its installers failed to build because two Tauri plugins (clipboard and notifications) had different versions in the app and in the frontend. They match again, and CI now checks this on every push. Everything listed under 0.30.1 is in this release.

## 0.30.1 - 2026-10-09

- **Fixed:** the Security review suggested switching Remote Desktop, FTP, Telnet and command hosts to an SSH key, which they can't use. It now only asks that of SSH hosts (and VNC through SSH).
- **Fixed:** a certificate that had expired said one day too many, and "expires in 0 days" now reads "expires today".
- **Fixed:** idle tabs in the background showed "A command is running" as if something were executing.
- **Fixed:** the Runbooks and Topology titles were invisible.
- **Fixed:** a database result with many columns pushed the whole page past the window, hiding the Export button; the grid now scrolls sideways. Containers, Kubernetes and Topology had the same problem.
- **Fixed:** the terminal preview in Settings drew its sample twice; the smart-completion list could highlight a snippet instead of the first command; missing spaces in the connection log ("25m 41s· dropped"); the "Language / Language" and "USER(OPTIONAL)" labels.
- Engineering: CI now runs on Node 24 (the current LTS, set once in `.nvmrc`). Two Dependabot updates that don't compile here (`hmac` 0.13, `x509-cert` 0.3) were reverted, which had broken the Rust lint on `main`, and Dependabot now skips those versions.

## 0.30.0 - 2026-10-09

- **Closing the window keeps SSHVault running in the system tray.** Sessions, tunnels, transfers, the SSH agent and schedules carry on. Click the tray icon (or choose **Open** in its menu) to bring the window back. **Exit** in the menu saves the open tabs, asks first if sessions are connected, closes everything the app started and quits. To quit on close as before, untick **Settings → Connections → Keep running in the tray when the window is closed**.
- **Only one SSHVault runs at a time.** Launching it again shows the window that is already open, instead of starting a second copy with a second tray icon.
- On Linux the tray needs an AppIndicator library (`libayatana-appindicator3`), which the .deb and .rpm now recommend. Without it there is no icon and closing the window quits, as before. Linux trays don't report clicks, so the icon opens its menu there.
- Quitting while the window is hidden no longer means the next start opens hidden.

## 0.29.4 - 2026-10-09

- **Fixed:** in the host form and other dialogs, search pickers such as **Jump host** opened off to the right and were partly hidden behind the dialog. They now open right under their field.
- **Fixed:** clearing a host's **Jump host** in a group that has a default jump host still went through the group's jump. An empty field now means connect directly; to use the group's jump, pick **Group default: …** in the list.

## 0.29.3 - 2026-10-09

- Engineering only: twelve more areas of the app's command code moved out of the very large `commands.rs` into their own files. No change in behavior.

## 0.29.2 - 2026-10-09

- Engineering only: the runbook commands moved out of the very large `commands.rs` into their own file. No change in behavior.

## 0.29.1 - 2026-10-09

- **Fixed:** cancelling a runbook or a "Run on hosts" job, or a step running out of time, left the command running on the server. The app now tells the server to hang up on it (servers running OpenSSH 7.9 or later).

## 0.29.0 - 2026-10-09

- **Runbooks can ask for a secret.** A parameter of kind `secret` is typed when the runbook runs, never saved in a schedule, and shown as `[hidden]` in the record of the run, including wherever the value turns up in a command's output.
- Engineering: vault key comparison now uses the audited `subtle` crate.

## 0.28.0 - 2026-10-09

- **Runbooks can undo a failed run.** A runbook may list rollback steps. If you tick the box, they run on a host where the run fails (and only there); the host still counts as failed.
- **Runbooks can go one host at a time**, stopping at the first failure or carrying on. Hosts that were not reached are shown as skipped and are never contacted.
- **A badge in the status bar** when the synced folder has conflicts or went backwards.
- Engineering: CI now builds working branches and every GitHub Action is pinned to a commit.

## 0.27.0 - 2026-10-09

**Things that behave differently now**

- **Lock really locks.** On a computer that remembers the vault, Lock now forgets the stored key, so the master password is needed to open it again. Before, the lock screen opened the vault by itself at once. The switch "Keep the stored key when locking" on the Vault screen brings the old behavior back.
- **ProxyCommands and hooks ask again, once per computer.** Approval is now kept on each computer, by the exact text of the command, and never in the synced vault, so a proxy synced from another device cannot arrive already approved. A hook asks in a native dialog that the page cannot click. Existing ones will ask once.
- **A content security policy** now limits what the app window may load. If the window ever opens blank, please report it.
- **Runbook `{{host}}` and `{{label}}` are quoted** when they contain anything but plain characters; `{{name|raw}}` puts a value in as it is.
- **Wrong master passwords are slowed down:** after four wrong ones, each further attempt waits twice as long, up to five minutes.

**Security and safety**

- The vault locks itself when idle even if the window cannot (the window reports activity, the backend watches it).
- The vault tells you when the synced folder went backwards (an older copy of a record came back, or one vanished) and lets you accept it.
- A hostile `vault.json` can no longer make unlock run for minutes by asking for huge Argon2 settings.
- A ProxyCommand no longer runs a host or user name as shell syntax; names with control characters or a leading `-` are refused.
- Hostile file names from an SFTP, SCP or FTP server (`../x`, `/etc/x`) are skipped instead of being written outside the download folder. Remote edit refuses files over 64 MiB.
- Keyboard-interactive sign-in sends the saved password only to password questions, not to one-time-code prompts.
- Passwords, tokens and private keys are hidden in the saved record of a runbook run and in the Logs, Docker and Kubernetes log windows (on by default; each window has a switch).
- Read-only sessions for MySQL, PostgreSQL and SQL Server connections, and a stricter warning for `WHERE 1=1`, data-changing `WITH`, `MERGE`, `GRANT`/`REVOKE`, `EXEC`/`CALL` and `EXPLAIN ANALYZE`.
- The one known dependency advisory (the `rsa` crate's timing side channel, which has no fix yet) is recorded with its reason, and the dependency audit now fails on anything new.

**Reliability**

- Fixed the app closing when following a host's logs in the monitor view (the same cause as 0.26.3). A new check fails the build if this kind of mistake is ever written again.
- If the app closes by itself, the reason is written to `crash.log` in the settings folder (the place in the code, never passwords), and the next start tells you; Settings → Advanced → Diagnostics shows it.
- Quitting releases the vault's "open here" marker.
- Pressing Close on a pane that is still connecting ends it at once, instead of after 20 seconds; keys typed while connecting are kept.
- Clearer network errors: a name that did not resolve, a refused connection, a timeout and no route are told apart. Signing in and opening the shell have time limits, and the connection time limit no longer runs while you decide whether to trust a new server key.
- Old network devices: a per-host "Allow older algorithms" switch also offers SHA-1 key exchange, AES-CBC ciphers and SHA-1 MACs, and a failed negotiation says what each side offered and what to try.
- Forwards back off when the system is out of file descriptors, carry at most 256 connections each, and drop a local program that never finishes the SOCKS handshake.

**New**

- **Topology**: a map of the links you have saved (jump hosts, proxies, tunnel rules, databases reached through a host). Under Manage.
- **System** tab in a host's monitor: collect the operating system, hardware, disks and installed tools, only when you press the button.
- **Kubernetes** lists deployments, StatefulSets, DaemonSets, services, ConfigMaps (key names only), jobs, CronJobs, ingresses, events and nodes, read-only. Secrets are never listed.
- **Containers**: a health badge and an optional CPU and memory view.
- **Run on hosts** can go one host at a time, optionally stopping at the first failure.
- **Alerts**: severity, acknowledge, an optional list kept between runs, a choice of what pops up, and an alert when a systemd service fails.
- **Runbooks**: optional retries per step.
- **Schedules**: one-time schedules, time zones, an option to run once for a time missed while the app was closed, and retrying failed hosts.

Also: dependency audit and update checks in the project's CI, design notes for plugins, teams and an optional always-on controller (nothing built), and an engineering audit under `docs/engineering/`.

## 0.26.5 - 2026-10-08

- Fixed the app closing suddenly when following a host's logs in the monitor view (the same cause as the 0.26.3 container-logs crash).
- **Security:** a ProxyCommand no longer runs a host or user name as shell syntax. The names are now quoted into one word, and names with control characters or a leading `-` are refused with a message.
- Added engineering audit notes and a task backlog under `docs/`.

## 0.26.3 - 2026-10-08

- Fixed the app closing suddenly, with no message, when opening a container's logs (and the same for Kubernetes pod logs and image pulls). The log reader was started from a thread with no async runtime, which crashed release builds.

## 0.26.2 - 2026-10-08

- Fixed a Redis test that failed on Windows: its stand-in server closed the connection with unread data, which Windows reports as a reset. No change to the app itself.

## 0.26.1 - 2026-10-08

- Documentation only: the roadmap in `feat3.md` is brought up to date with the new database engines.

## 0.26.0 - 2026-10-08

- **Six more database types.** The Databases view now also browses and queries **SQL Server**, **Oracle** (no
  Oracle client library needed), **rqlite** (with a choice of read consistency), **Redis** (keys found with SCAN and
  grouped by colon, any key shown as a grid whatever its type, a command console, TLS and ACL users),
  **MongoDB** (databases, collections and indexes, JSON database commands, documents as rows, a connection
  string for Atlas) and **Elasticsearch / OpenSearch** (indices, a Kibana-style request console, hits as
  rows, basic, API-key or token sign-in). Inline edits, destructive-command questions and the production typed
  confirmation work for each. Redis was tried against a real `redis-server` (6.2); rqlite, MongoDB and
  Elasticsearch against stand-in servers that speak their protocols; SQL Server and Oracle were not tried against a
  real server.

## 0.25.0 — 2026-10-07

- **Runbooks and automation.** A new Runbooks page: saved JSON runbooks with parameters, steps that run a command,
  wait for it to succeed, or upload a file you pick, and simple conditions on an earlier step's exit code. Checked
  as you type, with a dry run, a live per-host view of each step's output, a typed approval on production hosts and
  a history of the last 100 runs (kept on this computer only). Schedules run a runbook every so often, daily or on
  chosen days while the app is open. Hosts can wait for text and send an answer after connecting (never a
  password), and run approved commands on this computer before connecting and after the tab closes.

## 0.24.0 — 2026-10-07

- **Inventory.** Import hosts from AWS EC2, Google Cloud, Azure, DigitalOcean, Hetzner, Tailscale, Kubernetes
  nodes or Terraform by running that product's own CLI (shown first; nothing is stored of its sign-in). A refresh
  lists what is new, changed and no longer listed, updates only what you haven't edited, and never deletes
  unless you tick it. Scan a private network for SSH servers. **Command hosts** connect by running a command you
  approve (AWS Session Manager, gcloud, Teleport, kubectl exec…). Export hosts as an Ansible inventory.

## 0.23.0 — 2026-10-07

- **VNC and Wake-on-LAN.** A new **VNC** host type opens a desktop in a tab like RDP does: through SSH to the
  same machine by default (credentials, jump host and proxy as for SSH), asking for the VNC password when the
  server wants one. Keys, mouse, wheel, Ctrl+Alt+Del and clipboard text work; only the Raw and CopyRect picture
  encodings are supported. A host can have a MAC address, and **Wake it up** next to Reconnect sends a
  Wake-on-LAN packet (also testable from the host's form). Tested against a simulated server, not a real one.

## 0.22.1 — 2026-10-07

- Fixes the Windows build of 0.22.0, whose test run failed: the folder listing for local tabs only
  accepted paths starting with `/`, and a Windows path such as `C:\work` is absolute too. No change to the app
  on Linux. Everything in 0.22.0 is in this release.

## 0.22.0 — 2026-10-07

- **Smart completion, next steps.** `ssh`, `scp`, `sftp` and `mosh` offer your saved hosts (with the port when it
  isn't 22). Snippets can have an abbreviation (`gco`) that puts the snippet first when typed in full. Local
  tabs now complete file and folder names from this computer. New command knowledge: `journalctl` (with unit
  names from the host after `-u`), `apt-get`, `dnf`, `ip`, `ss`, `awk` and kubectl's `--context`; old-style
  `tar xzf` is understood. Optionally (off by default, never on production hosts) it can learn from the host's own
  shell history once per host. Settings shows which version of the command data is bundled.

## 0.21.0 — 2026-10-07

- **Terminal.** *Command blocks:* with shell integration, a thin bar in the margin beside each command, green
  when it worked and red when it failed; hover for the command, outcome and duration, click to copy its output
  or command, select the output or pin it, and jump between failed commands from the right-click menu.
  *Highlight words:* colour words such as ERROR in the output, in order, with a live preview and one-click
  starting sets; a rule can also raise a notice when new output matches. *Search all terminals:* one box over
  the screen and scrollback of every open terminal (command palette). *A look per host:* a theme, text size
  and scrollback for one host. *One-click shell integration:* a pane's right-click menu shows exactly the lines
  that would be added to the host's startup file and adds or removes them (a copy of the file is kept).
  Also: emoji and wide characters line up (Unicode 11), pictures drawn with Sixel or the iTerm2 protocol,
  clickable `file:line` paths, and links a program marks up are followed only for web and mail addresses
  and confirmed when the address differs from the text shown.
- **Everyday polish.** A guided tour (*Take the tour* in the command palette). The command
  palette also finds keys, credentials, groups, trusted servers and settings. The sidebar can be rearranged:
  names on or off, entries put away into Manage, entries reordered. The sidebar, menus, headings and tour
  are available in Spanish, German, Portuguese, Russian, Chinese, Japanese and Persian. Ten more terminal themes
  and a high-contrast app theme. A starter set of read-only snippets, and snippet packs to import and export.
- **Accessibility.** Every page and dialog now passes axe-core in the dark, light and high-contrast themes:
  text and icon contrast raised (the accent and the muted grey), real landmarks and headings, a properly
  labelled command palette and tab list, and no controls nested inside other controls.
- **Large vaults.** The host list draws only the rows in view once it has more than a few hundred: with 5,000
  hosts, start-up went from 22 s to 3 s, memory from 670 MB to 82 MB and the page from 5,800 elements to 23.
  Search now opens folded groups so matches are never hidden.
- **Release signing, built but not yet switched on.** Releases can now carry a GPG
  signature on every installer and a signed `SHA256SUMS`, and the Windows build
  verifies that its installers are validly signed before publishing. Neither
  happens until a certificate and a key are added to the repository; see
  `docs/SIGNING.md` (how to turn it on, and `scripts/verify-release.sh` for
  checking a download).

## 0.20.0 — 2026-10-07

- **Kubernetes.** A new tab next to Containers lists a cluster's pods through the
  `kubectl` on this computer or on a saved host: contexts, namespaces, coloured
  status, restarts and age, followed logs (per container, previous run), describe,
  a shell in a pod in a terminal tab, delete (typed name on production hosts), and
  port-forwards to this computer. Names are checked and passed as separate
  arguments; every call has a time limit.

## 0.19.0 — 2026-10-07

- **Operations.** A new **Ops** page with three tabs. **Logs** follows the system
  journal or a log file on several hosts at once, with filtering, regular
  expressions, level colours, highlighting and pause. **Services** lists systemd
  units and starts, stops, restarts, reloads, enables or disables them, with a
  typed-name confirmation on production hosts. **Alerts** (off until you turn them
  on) tells you when a monitored host stops answering or its CPU, memory or disk
  stays high, with quiet hours and per-host muting.
- **Monitoring charts can be kept** for a day or a week (Settings → Alerts and
  monitoring history); the host detail view gains 24 h and 7 day ranges. Stored on
  this computer only; off by default.

## 0.18.1 — 2026-10-07

- **Fixed: stray text like `35;2;16M35;6;15M` in the shell after a program that
  uses the mouse (Claude Code, vim, tmux) quit or the connection dropped.** Mouse
  reports are now sent only while a program has actually asked for them. A new
  or restarted session, a dropped connection and a shell prompt each switch the
  mouse (and bracketed paste, application keys and the alternate screen, where
  they apply) back off, and a soft terminal reset (`ESC [ ! p`) now turns the
  mouse off too.
- **Fixed a test that failed on machines with `kubectl` but no cluster**, which
  stopped the 0.17.0 and 0.18.0 release builds. The host lookups for kubectl
  now give up after two seconds.

## 0.18.0 — 2026-10-07

- **A new look for the sidebar and a new logo.** The left rail has seven labelled
  icons in groups (Hosts and Favorites; Snippets, Files and Tunnels; Databases and
  Containers). Groups and proxies, Keys, Credentials, Known hosts and the Vault are
  under **Manage**. The app icon, favicon and unlock screen carry the new
  shield-and-prompt logo.
- **Tidier forms and lists.** The host form's tabs and option cards are spaced
  properly, the host list filters by environment with buttons instead of a
  cut-off drop-down, and **Duplicate** on a host asks before copying it.
- **A little motion.** Dialogs, notices and the Manage menu ease in, and empty
  screens have small illustrations. Turning on reduced motion in your system
  turns it all off.

## 0.17.0 — 2026-10-06

- **Smart completion** (off by default; Settings → Terminal). A faint suggestion
  after the cursor from your own history (→ or End accepts, Ctrl+→ one word,
  Esc dismisses), and Ctrl+Space for a list: subcommands, options and values
  for about 60 commands, file and folder names from the host, git branches,
  containers and systemd units, matching history and your snippets. Each host
  can override it, and production hosts use history only. It never types for you,
  stays out of full-screen programs and password prompts, and never stores
  commands that look like they hold a password or token. Host lookups use an
  extra channel of the same SSH connection and stop quietly if the host refuses.
  Command data is converted from `withfig/autocomplete` (MIT); see
  `THIRD_PARTY.md`.
- **Fixed: snippets with `{{variables}}` did nothing after you filled them in.**
  The values dialog closed, then failed before sending the snippet. It now runs.
- **Shell integration for fish.** The snippet in Settings → Shell integration
  now adds the prompt marks to fish, which does not send them itself in version
  3 (the text used to say it did). With it, the current folder, prompt jumping,
  copy last output and long-command notifications work in fish.

## 0.16.0 — 2026-10-06

- **SCP and FTP/FTPS in the file browser.** When a server has SFTP turned off,
  connecting now says so and offers **Use SCP for this host** (remembered on
  the host). New **FTP / FTPS** hosts browse, upload, download, rename, delete
  and make folders over plain FTP, explicit TLS or implicit TLS, continue
  interrupted transfers, and work with servers behind NAT. A server's TLS
  certificate is shown and pinned like an SSH host key, and plain FTP is
  marked UNENCRYPTED. A name that is already at the destination now asks:
  Replace, Skip or Keep both. Underneath, every file pane is one interface, so
  panes only offer what their server can do. Tested against real servers:
  OpenSSH with SFTP removed, Pure-FTPd (plain, TLS, NAT) and ProFTPD (implicit
  TLS).

## 0.15.0 — 2026-10-06

- **Remote Desktop (RDP).** A host can now be a Windows (or xrdp) desktop:
  choose **Remote Desktop (RDP)** as its protocol, with a domain, screen size
  (or fit the tab), colour depth and sign-in security. It opens in a tab beside
  your terminals with keyboard, mouse, wheel and shared clipboard text, and a
  Ctrl+Alt+Del button. The server's certificate is shown the first time and
  trusted from then on, like an SSH host key; a different one later is refused
  before any password is sent. Tested here against a real xrdp server; sign-in
  with Network Level Authentication, and Windows servers, were not available to
  test. No sound or file redirection, and no jump hosts yet.

- **Mosh.** Tick "Use Mosh" on a host and it connects the way `mosh` does:
  SSH logs in (with your vault keys, jump hosts, proxies and trusted-server
  rules), starts `mosh-server`, and your system's `mosh-client` takes over
  over UDP, so the session survives network changes and sleep. If the host has
  no `mosh-server`, the tab says so and offers plain SSH. Needs Mosh installed
  on this computer; tested here against a real `mosh-server` and `mosh-client`
  but not on Windows or macOS.

- **Choose the shell for a local terminal.** The arrow beside the local
  terminal button lists the shells found on this computer (your login shell
  first; PowerShell, Command Prompt and Git Bash on Windows) and opens one in a
  new tab. The command palette has the same entries, and Settings → Local
  terminal has a default-shell menu. On Windows each WSL distribution is listed
  too and opens in its own home folder; on Linux and macOS there are no WSL
  entries. The Windows part is written and checked here but not yet run on
  Windows.

## 0.14.0 — 2026-10-05

- **A detail view for monitored hosts.** Open it from a host's details card
  or its Fleet tile to see, over one SSH connection kept open while the window
  is: charts of CPU, memory and network throughput for the last 15 minutes
  (kept in memory only), every process with its CPU and memory (sortable,
  searchable), what is listening on which port and which process owns it, and
  each network interface with its addresses and state. Terminate a process
  after a confirmation, or force-kill it as a separate, stronger action; the
  host is asked first whether that process number still belongs to the same
  program. On macOS and FreeBSD it shows what those systems can tell, says what
  it can't, and the summary now includes CPU and memory there (written from the
  manuals, not yet run on real macOS or BSD hardware).

- **Docker images, volumes, networks and Compose projects.** The Containers
  view gains tabs for volumes and networks (each showing which containers use
  it) and can pull, remove and clean up images, volumes and networks. "Remove
  unused…" shows exactly what would go before anything does, then removes only
  what you ticked, rechecking each item first; volumes start unticked because
  their data can't be recovered. Containers started by Compose are grouped by
  project, with start, stop, restart and take-down for the whole project (take
  down keeps the volumes). On production hosts all of it asks you to type the
  host's name.

## 0.13.1 — 2026-10-05

- **The release that was meant to be 0.13.0.** A code-style check failed in the
  build for 0.13.0, so that version was never published. 0.13.1 is the same
  Databases view (MySQL, MariaDB, PostgreSQL) and Containers view (Docker,
  Podman, nerdctl), with that one line fixed.

## 0.13.0 — 2026-10-05

- **Databases.** A new view for MySQL, MariaDB and PostgreSQL: saved connections (the
  password lives in the vault), a tree of databases, tables, columns and
  indexes, a query editor with history, and results that stay fast with
  100,000 rows. Connect directly or through one of your SSH hosts, so the
  database port is never exposed. Cancel a running statement, export as
  CSV, TSV or JSON, and edit a cell in place after seeing the exact
  `UPDATE`. Destructive statements ask first, and on production
  connections you type the connection's name. Query history stays on this
  computer. PostgreSQL connections show a database's schemas, check TLS
  certificates against your system's trust store, and apply edits to any
  column type. A run that opens a transaction without ending it is refused,
  since the next run can't continue it.

- **Containers.** A new view that lists the containers and images of Docker,
  Podman or nerdctl, on this computer or on any saved host, over your
  existing SSH access with nothing installed on the host. Search and filter,
  start, stop, restart and remove (removing always asks; on production hosts
  you type the host's name), follow a container's logs with search and copy,
  open a shell in it as a normal terminal tab, and inspect it as JSON. The
  list refreshes by itself and can be paused.

## 0.12.0 — 2026-10-04

- **Host monitoring and a Fleet view.** Turn on monitoring for a host (its
  details card, or a tile in the new Fleet view) to see CPU, memory, disk,
  load and uptime, refreshed every 30 seconds over the same SSH connection
  mechanism as everything else — nothing installed on the host, nothing
  sent anywhere. Fleet shows a tile per host with reachability
  colour-coding and its own auto-refresh; open it from the activity icon
  next to a group in the host list, or the command palette. Off by
  default, per host; CPU and memory aren't sampled on BSD/macOS yet.
- **A changelog, in the app itself.** Settings → Updates → "View
  changelog", or the command palette. After an update actually takes
  effect, the next unlock shows a one-time "Updated to vX.Y.Z" notice
  with a shortcut straight to it.

## 0.11.0 — 2026-10-04

- **The host form is now four tabs** — Connection, Route, Organise,
  Automation — instead of one long scroll, with a **Test connection**
  button, a "no colour" option alongside the colour swatches, and a list
  of the host's tunnels with an auto-start checkbox.
- **Settings has a category list and a search box** that finds a setting
  by name across every category, instead of one long page.
- **A live preview** next to the terminal theme gallery shows your font,
  colours and cursor settings on sample text as you change them. New
  settings: letter spacing, padding, minimum contrast, cursor colour and
  bold-as-bright.
- **SFTP**: the two panes can be resized by dragging the divider between
  them, columns are sortable, right-click a file for a full menu (open,
  upload/download, copy path, rename, permissions, delete), the path is
  a clickable breadcrumb, and there's a per-folder filter box.
- **A first-run card** after creating a new vault offers to import your
  hosts, add one by hand, or quick connect, with a short tour of the
  activity bar, palette and shortcuts.
- **The unlock screen** now lists recently opened vaults for one-click
  access, and the recovery-key reminder can no longer be dismissed by
  accident — you have to tick the box that you've saved it.
- **Reopen your tabs automatically** after unlocking, picking up where
  you left off (switchable in Settings; production hosts stay closed by
  default so you reconnect them on purpose).
- **Drag a file onto a terminal** to upload it over SFTP to that pane's
  current directory, or drag text to paste it.
- **Ctrl+click a file path** in terminal output to browse to it in SFTP,
  or a `host:port` to quick connect to it.
- **A new Security review page** (under Vault) flags certificates nearing
  expiry, weak or deprecated keys, keys over five years old, hosts using
  a password when a key is available, and passwords that haven't changed
  in a while.
- **A local connection log** (Vault → Activity, and on each host's
  details card) shows when you connected, for how long, and how it
  ended. Never synced.
- **Pasting something that looks like a private key or an API token**
  now asks you to confirm first.
- Smaller terminal additions: a word-separator setting, a screen-reader
  mode toggle, an option to drop one trailing newline from a paste, and
  "Copy entire buffer" in the terminal's right-click menu.

## 0.10.0 — 2026-10-04

- **Escape now closes only the dialog you're looking at**, not the form
  underneath it, and closing a dialog or form with unsaved changes asks
  first.
- **Closing a tab, a pane, or the app** while something is still
  connected now asks first, and says if a command is still running
  (switchable in Settings).
- **A status bar** along the bottom shows the vault lock, SSH agent and
  command-line status, how many tunnels are running, and the active
  pane's directory and terminal size — each one click away from its own
  view.
- **Tabs show an unread-output dot, a spinner for a running command, or a
  bell icon** when something happens in a background tab, and a
  searchable "list all tabs" button appears once there are too many to
  see at once.
- **A pane's header controls** are tidier: the less-common ones (select
  mode, sync typing, record, maximize) live under a single "⋯" menu,
  which also gained Reconnect, Duplicate pane, Open SFTP here, Copy ssh
  command and Swap panes.
- **Split dividers can now be resized from the keyboard**, like the
  sidebar's divider already could, and Alt+Shift+Arrow jumps focus
  between panes in a split.
- **The host list is fully keyboard-operable**: arrow keys move around,
  Left/Right collapses or expands a group, typing jumps to a matching
  name, F2 edits a host and Delete removes it.
- Toasts now stack (instead of replacing each other) and errors stay
  until you dismiss them; colours, button styles and a few other small
  inconsistencies across the app were cleaned up.

## 0.9.9 — 2026-10-03

- **Copying inside tmux, Claude Code and Neovim now reaches your system
  clipboard.** These programs copy by asking the terminal to set the
  clipboard directly (a sequence called OSC 52); it was being silently
  ignored.
- Fixed a related issue where select mode and Shift-drag selection
  stopped working in tmux because the program redrawing the screen kept
  resetting the selection.

## 0.9.8 — 2026-10-01

- **The host form now shows a group's jump host and proxy** when the
  host itself doesn't set one, instead of leaving the field looking
  empty while still using the group's default. You can opt out of either
  with "None, connect directly".
- **Proxies have a Test button** that reaches a real address through the
  proxy and reports success with latency, or the failure reason.
- The copied `ssh` command and the reachability check now account for
  proxies and group-inherited jump hosts correctly.

## 0.9.7 — 2026-09-30

- **Quick connect and the command palette accept an OpenSSH-style
  command line**, e.g. `ssh -J bastion,me@gw:2222 -p 2200 root@db` —
  jump hosts, ports, users and a couple of common options are all
  understood, with the full route shown before you connect.
- Fixed the tab right-click menu (Rename, Duplicate, Close, Close
  others): every action had stopped doing anything.

## 0.9.6 — 2026-09-30

- **Updates now work even without a signed release.** If a build can't
  verify a signed update, it falls back to checking GitHub Releases
  directly, downloading the right installer for how you installed the
  app and verifying its checksum before installing.
- Context menus now flip up or sideways to stay on screen near a window
  edge, instead of running off it.
- New searchable pickers for choosing a host, jump host or group, with
  the option to create a new group by typing its name.
- Dragging the sidebar closed now previews the collapse as you drag,
  only committing when you let go; Escape cancels the drag.

## 0.9.5 — 2026-09-29

- **Command history is off by default.** It used to be saved
  automatically; since typed commands can contain passwords and tokens,
  you now turn it on yourself under Settings if you want it, and turning
  it off deletes what was saved.
- Rewrote the README into a proper product page, and added SECURITY.md
  and CONTRIBUTING.md.

## 0.9.4 — 2026-09-27

- Tagged releases are now published directly (with every installer
  attached) instead of as a draft that needed a manual step.

## 0.9.3 — 2026-09-27

- **The list panel can be resized by dragging its edge**, like a code
  editor's sidebar: drag to the width you want, double-click to reset,
  or drag all the way to the edge to hide it. Works from the keyboard
  too, and the width is remembered.

## 0.9.2 — 2026-09-27

- No user-facing changes — build and CI maintenance only (trimming CI
  disk usage and aligning package versions).

## 0.9.1 — 2026-09-27

- **Confirmation dialogs actually show up now.** The app had been relying
  on the browser's own confirm/prompt, which the packaged app doesn't
  reliably display — so deletes, production warnings, backup restores
  and several other confirmations were silently approved instead of
  asking. All of them now use the app's own dialogs.

## 0.9.0 — 2026-09-27

- **Tunnels gained a search box and host/status filters**, and show up
  in the command palette by name, host or port.
- Running a snippet on a production host is now checked for destructive
  commands the same way typing one is.
- Fixed `{{user}}` in snippets not picking up a credential inherited from
  a host's group.
- Ctrl (Cmd on macOS) + scroll now zooms the terminal's font size.

## 0.8.0 — 2026-09-27

- **A scripting command line**: `sshvault status`, `list`, `connect
  <host>`, and `run … -- <command>`, talking to the running app so your
  saved credentials are used without ever passing through the CLI
  itself. Off until you turn it on, and every `run` is approved inside
  the app.
- **Automatic updates**: a start-up check, a progress banner, a signature
  check against the key built into the app, then install and restart.

## 0.7.0 — 2026-09-27

- **A built-in SSH agent backed by the vault**: `ssh`, `git` and your
  editor can use your vault keys with nothing written to disk, approved
  key by key, including over agent forwarding.
- **Telnet and serial consoles** for network gear, alongside SSH.
- **SFTP transfer queue**: two transfers run at a time, the rest wait,
  and each can be paused, resumed, cancelled or retried without starting
  over.
- MobaXterm bookmark import.

## 0.6.0 — 2026-09-26

- **Shell integration**: the pane header shows the remote directory
  (with "browse in SFTP" and "new tab here"), you can jump between
  prompts and copy a command's output, and you're notified when a long
  command finishes in a background tab.
- **Per-host command history** on this computer, offered in the command
  palette.
- **Bulk edit** several hosts at once; a host details card with
  Markdown notes.
- Import PuTTY sessions and CSV host lists (password columns are never
  imported).
- SFTP gained chmod, quick look, a permissions column, and dragging
  files in from your file manager to upload.

## 0.5.0 — 2026-09-26

- **A portable, encrypted vault you sync yourself**: a folder of
  per-record encrypted files that Dropbox, OneDrive, Nextcloud or
  Syncthing can carry without ever seeing your data. A random vault key
  is protected by your master password and an optional recovery key.
- Per-record revisions, automatic conflict merging (with a manual
  resolution screen for anything that can't merge itself), encrypted
  backups and restore, and a safe upgrade from the previous format.
- **Key Manager**, group default credentials and proxies, and server
  keys trusted explicitly and shared through the vault.
- The list panel can be hidden, host groups can be collapsed and
  remembered, and selecting text works again inside tmux and other
  mouse-hungry programs (hold Shift while dragging).

## 0.4.0 — 2026-09-27

- **Local terminal tabs** alongside SSH sessions, with the same splits,
  recording and snippets.
- **Open a whole host group** in its own tabs, or tiled into one tab
  with synchronized typing — like running the same command across a
  cluster.
- **Environment labels** (production/staging/development), with red
  markers and a confirmation before synchronized typing or a multi-host
  run reaches a production host.
- A reachability check (latency and SSH version, no login needed), and
  importing an Ansible inventory or exporting your hosts to an OpenSSH
  config file.

## 0.3.0 — 2026-09-27

- **X11 forwarding** per host, so a remote program's window can show up
  on your screen.
- macOS builds became a single universal app (Apple Silicon and Intel),
  and the release pipeline signs and notarizes builds automatically once
  the certificates are configured.

## 0.2.0 — 2026-09-26

- **Run a command on several hosts at once**, with per-host output,
  exit code and duration.
- **Snippet variables** like `{{host}}` and `{{user}}`, filled in
  automatically or prompted for.
- Split a tab into up to six panes, dragging to resize; splitting a pane
  no longer disconnects the others.
- Show and copy a saved password or key after re-entering your master
  password.
- Edit a remote file in your own editor, uploading it back on save.
- A light theme (or follow your system setting).

## 0.1.1 — 2026-09-26

- Credentials can now be entered directly in the host form.
- Fixed terminal prompts that couldn't be clicked on.

## 0.1.0 — 2026-09-26

- First tagged release: an encrypted, folder-synced vault for hosts,
  identities, snippets and port-forwarding rules; an SSH terminal with
  tabs and splits; a dual-pane SFTP browser; jump-host chains; and a
  command palette.

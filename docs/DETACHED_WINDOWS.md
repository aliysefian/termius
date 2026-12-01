# Detached terminal windows

A terminal can be moved from the main window to its own native window, or to another SSHVault window, without touching
its SSH session.

## How it works

* The SSH session (connection, shell, anything running in it) lives in the backend's `SshManager`, keyed by the pane id.
  It never depended on a window. What a window owned was the *view*: the channel the output goes down and the right to
  type. A move hands those over.
* `src-tauri/src/terminals.rs` holds the rules and is tested on its own: one owner window per pane, one move at a time,
  nothing changes owner until the new window has attached, a late abort cannot undo a newer move.
* `commands/terminal_windows.rs` has the commands (`terminal_move`, `terminal_incoming`, `terminal_attach`,
  `terminal_abort`, `terminal_windows`) and the window lifecycle. The owner is the window Tauri says made the call, not
  something the page claims, so `ssh_write`, `ssh_resize` and `ssh_disconnect` from any other window are refused.
* Each terminal's output goes through `PaneOut`: the last 2 MiB are kept in a ring with a running byte count. A window that
  takes over is sent the ring and then becomes the output target in one locked step, so nothing is lost and nothing is
  shown twice (tested with a writer racing the switch, and against a real sshd with a running loop).
* Sequence of a move: the owner asks (`terminal_move`) and keeps working; a new window is created, or the target is told;
  the target calls `terminal_attach`; only then does ownership change and the old window get `terminal:moved` and drop its
  tab without disconnecting. If the window cannot be made, closes, fails to attach or does not answer in 20 s, the move is
  abandoned and the terminal never left (`terminal:move-failed`).
* Closing a detached window sends its terminals back to the main window (the window closes when they have arrived). If the
  main window is gone, the sessions are ended cleanly instead of being left without a window. Locking the vault closes the
  detached windows.

## Events are addressed, and checked

Tauri delivers every `listen()` handler every event of that name, whichever window it was sent to (an `EventTarget::Any`
listener matches everything). The notices `terminal:incoming`, `terminal:moved` and `terminal:move-failed` therefore carry
the window they are for, and `forMe()` in `detach.ts` ignores the rest. Without that, a detached window that was handed a
terminal heard the "it has left" notice meant for the main window, released its own terminal, saw no terminals left and
closed itself.

A window that is destroyed while it still owns a terminal (for any reason) does not end the session: the terminal is
handed back to the main window. Only with no main window is the session ended.

To trace a move, start the app with `SSHVAULT_TRACE_WINDOWS=1`: it prints `[DETACH]` lines (begin, window-created,
attached, window-destroyed, move-failed) with window labels and pane ids, and nothing typed or printed in a terminal.

## Limits

* Terminals that can move: SSH terminals with one pane. Not yet: split tabs, local shells, Telnet/serial, Mosh, and a tmux
  session shown natively (control mode), whose parser state lives in the page. A normal `tmux attach` in a shell moves like
  any other terminal; moving a window is not a tmux detach, and nothing is sent to tmux.
* The new window shows the kept output re-played. Normal screens are exact when nothing older than 2 MiB is needed. A
  full-screen program (vim, htop, tmux) whose start has scrolled out of the ring cannot be reconstructed from the bytes, so
  the new window asks it to redraw with a size change; vim, htop and tmux redraw themselves.
* Detached windows are `term-1`…`term-16`; each slot keeps its own position and size (the window-state plugin).
* Dragging a tab out of the window to tear it off is not implemented; use the tab's menu.
* Tauri capabilities limit what plugins a detached window may use, but the app's own commands are open to every window of
  the app; what protects a terminal is the owner check above.

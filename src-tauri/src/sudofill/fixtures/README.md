# Recorded sudo prompts

What real sudo programs wrote to a terminal, byte for byte, recorded on 2026-12-24 in throw-away containers: an 80x24
PTY, `TERM=xterm-256color`, account `ali` with a made-up password. Nothing here was written or edited by hand.

| Prefix | Image | Version |
|---|---|---|
| `classic-ubuntu24.04` | ubuntu:24.04 | sudo 1.9.15p5 |
| `classic-debian` | debian:stable (13, trixie) | sudo 1.9.16p2 |
| `rs-ubuntu25.10` | ubuntu:25.10 | sudo-rs 0.2.8 |
| `rs-ubuntu26.04` | ubuntu:26.04 | sudo-rs 0.2.13-0ubuntu1.3 |

| Scenario | Command and what was typed |
|---|---|
| `first-prompt` | `sudo id`, nothing typed |
| `wrong-password` | `sudo id`, a wrong password and Enter |
| `correct-password` | `sudo id`, the right password and Enter |
| `validate` | `sudo -v` |
| `non-interactive` | `sudo -n true` |
| `other-user` | `sudo -u other id` |
| `typing` | `sudo id`, three characters, no Enter |
| `pwfeedback` | the same with `Defaults pwfeedback` |
| `nopasswd` | `sudo id` under a `NOPASSWD` rule |
| `from-bash` | `sudo id` typed into an interactive bash |
| `from-zsh`, `from-fish` | `sudo id` typed into an interactive zsh or fish, whose questions to the terminal were answered as xterm does |
| `german`, `japanese` | `sudo id` with `LANG=de_DE.UTF-8` or `ja_JP.UTF-8` |

Worth knowing:

- Bash switches bracketed paste off (`ESC [ ? 2004 l`) and returns the carriage on the prompt's own line.
- fish also selects the ASCII character set and resets the keypad and keyboard modes there.
- sudo-rs on Ubuntu 26.04 shows `*` for each character by default, then erases them with backspaces.
- The Japanese prompt has no space at the end. `classic-ubuntu24.04-japanese` is in English because that image had no
  Japanese language pack. The sudo-rs images had no translations.

- `classic-debian-correct-password.bin`: `b'[sudo] password for ali: \r\nuid=0(root) gid=0(root) groups=0(root)\r\n'`
- `classic-debian-first-prompt.bin`: `b'[sudo] password for ali: '`
- `classic-debian-from-bash.bin`: `b'\x1b[?2004hbash-5.2$ sudo id\r\n\x1b[?2004l\r[sudo] password for ali: '`
- `classic-debian-from-fish.bin`: `b'Welcome to fish, the friendly interactive shell\r\nType \x1b[32mhelp\x1b(B\x1b[m for instructions on how to use fish\r\n\x1b]7;file://dc6f5048223e/home/ali\x07\x1b]0;~\x07\x1b[30m\x1b(B\x1b[m\r\x1b]133;A;special_key=1\x07\x1b[92mali\x1b(B\x1b[m@\x1b(B\x1b[mdc6f5048223e\x1b(B\x1b[m \x1b[32m~\x1b(B\x1b[m\x1b(B\x1b[m> \x1b[K\r\x1b[20C\x1b[?2004h\x1b[>4;1m\x1b[=5u\x1b=sudo \r\x1b[25Cid\r\x1b[27C\x08\x08\x08\x08\x08\x08\x08sudo \x1b[36mid\x1b[30m\x1b(B\x1b[m\r\x1b[27C\r\n\x1b[30m\x1b(B\x1b[m\x1b]133;C;cmdline_url=sudo%20id\x07\x1b[?2004l\x1b[>4;0m\x1b[=0u\x1b>\x1b]0;sudo id ~\x07\x1b[30m\x1b(B\x1b[m\r[sudo] password for ali: '`
- `classic-debian-from-zsh.bin`: `b'\x1b[1m\x1b[7m%\x1b[27m\x1b[1m\x1b[0m                                                                               \r \r\r\x1b[0m\x1b[27m\x1b[24m\x1b[Jdc6f5048223e% \x1b[K\x1b[?2004hs\x08sudo id\x1b[?2004l\r\r\n[sudo] password for ali: '`
- `classic-debian-german.bin`: `b'[sudo] Passwort f\xc3\xbcr ali: '`
- `classic-debian-japanese.bin`: `b'[sudo] ali \xe3\x81\xae\xe3\x83\x91\xe3\x82\xb9\xe3\x83\xaf\xe3\x83\xbc\xe3\x83\x89:'`
- `classic-debian-non-interactive.bin`: `b'sudo: a password is required\r\n'`
- `classic-debian-nopasswd.bin`: `b'uid=0(root) gid=0(root) groups=0(root)\r\n'`
- `classic-debian-other-user.bin`: `b'[sudo] password for ali: '`
- `classic-debian-pwfeedback.bin`: `b'[sudo] password for ali: ***'`
- `classic-debian-typing.bin`: `b'[sudo] password for ali: '`
- `classic-debian-validate.bin`: `b'[sudo] password for ali: '`
- `classic-debian-wrong-password.bin`: `b'[sudo] password for ali: \r\nSorry, try again.\r\n[sudo] password for ali: '`
- `classic-ubuntu24.04-correct-password.bin`: `b'[sudo] password for ali: \r\nuid=0(root) gid=0(root) groups=0(root)\r\n'`
- `classic-ubuntu24.04-first-prompt.bin`: `b'[sudo] password for ali: '`
- `classic-ubuntu24.04-from-bash.bin`: `b'\x1b[?2004hbash-5.2$ sudo id\r\n\x1b[?2004l\r[sudo] password for ali: '`
- `classic-ubuntu24.04-german.bin`: `b'[sudo] Passwort f\xc3\xbcr ali: '`
- `classic-ubuntu24.04-japanese.bin`: `b'[sudo] password for ali: '`
- `classic-ubuntu24.04-non-interactive.bin`: `b'sudo: a password is required\r\n'`
- `classic-ubuntu24.04-nopasswd.bin`: `b'uid=0(root) gid=0(root) groups=0(root)\r\n'`
- `classic-ubuntu24.04-other-user.bin`: `b'[sudo] password for ali: '`
- `classic-ubuntu24.04-pwfeedback.bin`: `b'[sudo] password for ali: ***'`
- `classic-ubuntu24.04-typing.bin`: `b'[sudo] password for ali: '`
- `classic-ubuntu24.04-validate.bin`: `b'[sudo] password for ali: '`
- `classic-ubuntu24.04-wrong-password.bin`: `b'[sudo] password for ali: \r\nSorry, try again.\r\n[sudo] password for ali: '`
- `rs-ubuntu25.10-correct-password.bin`: `b'[sudo: authenticate] Password: \r\nuid=0(root) gid=0(root) groups=0(root)\r\n'`
- `rs-ubuntu25.10-first-prompt.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-from-bash.bin`: `b'\x1b[?2004hbash-5.2$ sudo id\r\n\x1b[?2004l\r[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-german.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-japanese.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-non-interactive.bin`: `b'sudo-rs: interactive authentication is required\r\n'`
- `rs-ubuntu25.10-nopasswd.bin`: `b'uid=0(root) gid=0(root) groups=0(root)\r\n'`
- `rs-ubuntu25.10-other-user.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-pwfeedback.bin`: `b'[sudo: authenticate] Password: ***'`
- `rs-ubuntu25.10-typing.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-validate.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu25.10-wrong-password.bin`: `b'[sudo: authenticate] Password: \r\nsudo: Authentication failed, try again.\r\n[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-correct-password.bin`: `b'[sudo: authenticate] Password: **************\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\r\nuid=0(root) gid=0(root) groups=0(root)\r\n'`
- `rs-ubuntu26.04-first-prompt.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-from-bash.bin`: `b'\x1b[?2004hbash-5.3$ sudo id\r\n\x1b[?2004l\r[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-from-fish.bin`: `b'\x1b[?u\x1b[>0q\x1b[?1049h\x1bP+q696e646e\x1b\\\x1b[?1049l\x1b[0cWelcome to fish, the friendly interactive shell\r\nType \x1b[32mhelp\x1b[m for instructions on how to use fish\r\n\x1b]7;file://d9e7572c2caf/home/ali\x07\x1b]0;~\x07\x1b[m\x1b[6n\x1b[0c\x1b[?2004h\x1b[>4;1m\x1b=\x1b]133;A;click_events=1\x07\x1b[92mali\x1b[m@\x1b[md9e7572c2caf\x1b[m \x1b[32m~\x1b[m\x1b[m> \r\x1b[20Csudo \r\x1b[25C\x1b[?2004l\x1b[>4;0m\x1b>id\r\x1b[27C\x1b[7Dsudo \x1b[36mid\x1b[m\r\x1b[27C\r\n\x1b[m\x1b]133;C;cmdline_url=sudo%20id\x07\x1b]0;sudo id ~\x07\x1b[m\r[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-from-zsh.bin`: `b'\x1b[1m\x1b[7m%\x1b[27m\x1b[1m\x1b[0m                                                                               \r \r\r\x1b[0m\x1b[27m\x1b[24m\x1b[Jd9e7572c2caf% \x1b[K\x1b[?2004hs\x08sudo id\x1b[?2004l\r\r\n[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-german.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-japanese.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-non-interactive.bin`: `b'sudo: interactive authentication is required\r\n'`
- `rs-ubuntu26.04-nopasswd.bin`: `b'uid=0(root) gid=0(root) groups=0(root)\r\n'`
- `rs-ubuntu26.04-other-user.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-pwfeedback.bin`: `b'[sudo: authenticate] Password: ***'`
- `rs-ubuntu26.04-typing.bin`: `b'[sudo: authenticate] Password: ***'`
- `rs-ubuntu26.04-validate.bin`: `b'[sudo: authenticate] Password: '`
- `rs-ubuntu26.04-wrong-password.bin`: `b'[sudo: authenticate] Password: *****\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08\r\nsudo: Authentication failed, try again.\r\n[sudo: authenticate] Password: '`

//! Recognize reports that xterm sends through the same path as keystrokes.

pub(super) struct Reports {
    state: State,
    body: [u8; 64],
    len: usize,
}

#[derive(Clone, Copy)]
enum State {
    Ground,
    Escape,
    Csi,
    X10(u8),
    Osc,
    Dcs,
    StringEnd { osc: bool },
}

impl Default for Reports {
    fn default() -> Self {
        Self { state: State::Ground, body: [0; 64], len: 0 }
    }
}

impl Reports {
    pub(super) fn pending(&self) -> bool {
        !matches!(self.state, State::Ground)
    }

    /// True if any byte was typing. Keep scanning so a report at the end can continue in the next chunk.
    pub(super) fn input(&mut self, bytes: &[u8]) -> bool {
        // xterm.js sends each report in one piece, so an Escape by itself is the key.
        if bytes == b"\x1b" && !self.pending() {
            return true;
        }
        let mut typing = false;
        for &byte in bytes {
            if let Some(next) = self.advance(byte) {
                self.state = next;
            } else {
                typing = true;
                self.state = if byte == 0x1b { State::Escape } else { State::Ground };
            }
        }
        typing
    }

    fn advance(&mut self, byte: u8) -> Option<State> {
        match (self.state, byte) {
            (State::Ground, 0x1b) => Some(State::Escape),
            (State::Escape, b'[' | b']' | b'P') => {
                self.len = 0;
                Some(match byte {
                    b'[' => State::Csi,
                    b']' => State::Osc,
                    _ => State::Dcs,
                })
            }
            (State::Csi, b'M') if self.len == 0 => Some(State::X10(3)),
            (State::Csi, b'@'..=b'~') => csi_report(&self.body[..self.len], byte).then_some(State::Ground),
            (State::Csi, b'0'..=b'9' | b';' | b'?' | b'<' | b'>' | b'$') => self.store(byte),
            (State::X10(left), b' '..=255) if left == 3 || byte > b' ' => {
                Some(if left == 1 { State::Ground } else { State::X10(left - 1) })
            }
            (State::Osc, 0x07) => color_reply(&self.body[..self.len]).then_some(State::Ground),
            (State::Osc | State::Dcs, 0x1b) => Some(State::StringEnd { osc: matches!(self.state, State::Osc) }),
            (State::StringEnd { osc }, b'\\') => {
                let body = &self.body[..self.len];
                let report = if osc { color_reply(body) } else { setting_reply(body) };
                report.then_some(State::Ground)
            }
            (State::Osc, b'0'..=b'9' | b';' | b'r' | b'g' | b'b' | b':' | b'/' | b'a'..=b'f' | b'A'..=b'F') => {
                self.store(byte)
            }
            (State::Dcs, b'0'..=b'9' | b'$' | b'r' | b';' | b' ' | b'm' | b'q') => self.store(byte),
            _ => None,
        }
    }

    fn store(&mut self, byte: u8) -> Option<State> {
        *self.body.get_mut(self.len)? = byte;
        self.len += 1;
        Some(self.state)
    }
}

fn csi_report(body: &[u8], end: u8) -> bool {
    match (end, body) {
        (b'I' | b'O', b"") => true,                                      // Focus.
        (b'M' | b'm', [b'<', fields @ ..]) => decimal_fields(fields, 3), // SGR mouse.
        (b'M', _) => {
            // urxvt mouse uses a button code offset by 32.
            decimal_fields(body, 3)
                && body
                    .split(|b| *b == b';')
                    .next()
                    .and_then(|code| std::str::from_utf8(code).ok()?.parse::<u8>().ok())
                    .is_some_and(|code| code >= 32)
        }
        (b'R', [b'?', fields @ ..]) => decimal_fields(fields, 2), // DEC cursor position.
        (b'R', _) => decimal_fields(body, 2),
        (b'c', [b'?' | b'>', fields @ ..]) => fields.split(|b| *b == b';').all(decimal), // Device attributes.
        (b'y', _) => {
            let body = body.strip_prefix(b"?").unwrap_or(body);
            body.strip_suffix(b"$").is_some_and(|fields| {
                let mut fields = fields.split(|b| *b == b';');
                fields.next().is_some_and(decimal)
                    && matches!(fields.next(), Some([b'0'..=b'4']))
                    && fields.next().is_none()
            })
        }
        (b'n', b"0") => true,                                              // Device status.
        (b't', [b'4' | b'6' | b'8', b';', ..]) => decimal_fields(body, 3), // Reported terminal dimensions.
        _ => false,
    }
}

fn decimal_fields(body: &[u8], count: usize) -> bool {
    let mut fields = body.split(|b| *b == b';');
    (0..count).all(|_| fields.next().is_some_and(decimal)) && fields.next().is_none()
}

fn decimal(field: &[u8]) -> bool {
    !field.is_empty() && field.iter().all(u8::is_ascii_digit)
}

fn color_reply(body: &[u8]) -> bool {
    let mut fields = body.split(|b| *b == b';');
    match fields.next() {
        Some(b"4") if fields.next().is_some_and(decimal) => {}
        Some(b"10" | b"11" | b"12") => {}
        _ => return false,
    }
    let Some(rgb) = fields.next().and_then(|field| field.strip_prefix(b"rgb:")) else {
        return false;
    };
    let mut components = rgb.split(|b| *b == b'/');
    (0..3).all(|_| {
        components.next().is_some_and(|value| (1..=4).contains(&value.len()) && value.iter().all(u8::is_ascii_hexdigit))
    }) && components.next().is_none()
        && fields.next().is_none()
}

fn setting_reply(body: &[u8]) -> bool {
    // The DECRQSS statuses that xterm emits for SGR and cursor style.
    matches!(body, b"0$r" | b"1$r0m" | [b'1', b'$', b'r', b'0'..=b'6', b' ', b'q'])
}

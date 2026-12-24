//! Read the last line of a terminal stream without interpreting screen redraws.

use super::prompt::Prompt;

const MAX_LINE: usize = 4096;

pub(super) struct Tail {
    line: String,
    dirty: bool,
    alternate_screen: bool,
    cursor: Cursor,
    escape: Escape,
    utf8: [u8; 4],
    utf8_len: usize,
}

/// Where the last thing written left the cursor, as far as it makes an erase leave a blank line behind.
#[derive(Clone, Copy, Default, PartialEq)]
enum Cursor {
    #[default]
    Elsewhere,
    LineStart,
    Home,
    /// At home on a screen just erased, as `clear` leaves it.
    Cleared,
}

#[derive(Default)]
enum Escape {
    #[default]
    Ground,
    Start,
    Intermediate,
    /// Saw `ESC (`: the next character picks the G0 character set.
    Charset,
    Csi(Csi),
    String {
        osc: bool,
    },
    StringEnd,
}

struct Csi {
    body: [u8; 64],
    len: usize,
    overflow: bool,
}

impl Default for Csi {
    fn default() -> Self {
        Self { body: [0; 64], len: 0, overflow: false }
    }
}

impl Default for Tail {
    fn default() -> Self {
        Self {
            line: String::with_capacity(MAX_LINE),
            dirty: false,
            alternate_screen: false,
            cursor: Cursor::Elsewhere,
            escape: Escape::Ground,
            utf8: [0; 4],
            utf8_len: 0,
        }
    }
}

impl Tail {
    pub(super) fn has_text(&self) -> bool {
        !self.line.is_empty() || self.utf8_len != 0
    }

    /// How many times output moved on to a fresh line, even if the new line is identical.
    pub(super) fn feed(&mut self, bytes: &[u8]) -> usize {
        let mut lines = 0;
        for &byte in bytes {
            if let Some(ch) = self.decode(byte) {
                lines += usize::from(self.push(ch));
            }
        }
        lines
    }

    fn fresh_line(&mut self) -> bool {
        self.line.clear();
        self.dirty = false;
        true
    }

    pub(super) fn prompt(&self, login: &str) -> Option<Prompt> {
        if self.dirty || self.alternate_screen || self.utf8_len != 0 || !matches!(self.escape, Escape::Ground) {
            return None;
        }
        Prompt::detect(&self.line, login)
    }

    fn decode(&mut self, byte: u8) -> Option<char> {
        if self.utf8_len != 0 && byte & 0xc0 != 0x80 {
            self.dirty = true;
            self.utf8_len = 0;
        }
        if byte.is_ascii() {
            return Some(char::from(byte));
        }
        self.utf8[self.utf8_len] = byte;
        self.utf8_len += 1;
        match std::str::from_utf8(&self.utf8[..self.utf8_len]) {
            Ok(text) => {
                self.utf8_len = 0;
                text.chars().next()
            }
            Err(error) => {
                if error.error_len().is_some() {
                    self.dirty = true;
                    self.utf8_len = 0;
                }
                None
            }
        }
    }

    fn push(&mut self, ch: char) -> bool {
        // xterm also recognizes UTF-8 encoded C1 introducers, including inside another escape.
        if matches!(ch, '\u{90}' | '\u{98}' | '\u{9b}' | '\u{9d}' | '\u{9e}' | '\u{9f}') {
            self.dirty |= !matches!(self.escape, Escape::Ground);
            return self.ground(ch);
        }
        match std::mem::take(&mut self.escape) {
            Escape::Ground => return self.ground(ch),
            Escape::Start => self.start(ch),
            Escape::Intermediate => match ch {
                '\x1b' => self.escape = Escape::Start,
                '\x18' | '\x1a' => {}
                ' '..='/' | '\x00'..='\x1f' | '\x7f' => self.escape = Escape::Intermediate,
                _ => {}
            },
            // Plain ASCII, which fish selects before every command. Another set would change what the text looks like.
            Escape::Charset if ch == 'B' => {}
            Escape::Charset => {
                self.dirty = true;
                if ch == '\x1b' {
                    self.escape = Escape::Start;
                }
            }
            Escape::Csi(csi) => return self.csi(csi, ch),
            Escape::String { osc } => match ch {
                '\u{9c}' => {}
                '\x07' if osc => {}
                '\x18' | '\x1a' => self.dirty = true,
                '\x1b' => self.escape = Escape::StringEnd,
                _ => self.escape = Escape::String { osc },
            },
            Escape::StringEnd => {
                if ch != '\\' {
                    // xterm exits OSC and DCS on ESC, which can also start the next escape.
                    self.dirty = true;
                    self.start(ch);
                }
            }
        }
        false
    }

    fn ground(&mut self, ch: char) -> bool {
        if !matches!(ch, '\x1b' | '\u{9b}' | '\x07') {
            self.cursor = if ch == '\r' { Cursor::LineStart } else { Cursor::Elsewhere };
        }
        match ch {
            '\n' => return self.fresh_line(),
            '\r' if self.line.is_empty() => {}
            // A bell, as from `sudo -B`.
            '\x07' => {}
            '\x1b' => self.escape = Escape::Start,
            '\u{9b}' => self.escape = Escape::Csi(Csi::default()),
            '\u{9d}' => self.escape = Escape::String { osc: true },
            '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => {
                self.dirty = true;
                self.escape = Escape::String { osc: false };
            }
            ch if ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') => {
                self.dirty = true;
            }
            ch if !self.dirty && self.line.len() + ch.len_utf8() <= MAX_LINE => self.line.push(ch),
            _ => self.dirty = true,
        }
        false
    }

    fn start(&mut self, ch: char) {
        if ch != '[' {
            self.cursor = Cursor::Elsewhere;
        }
        match ch {
            '[' => self.escape = Escape::Csi(Csi::default()),
            ']' => self.escape = Escape::String { osc: true },
            // Keypad modes change what keys send, not what is shown.
            '=' | '>' => {}
            '(' => self.escape = Escape::Charset,
            'P' | 'X' | '^' | '_' => {
                self.dirty = true;
                self.escape = Escape::String { osc: false };
            }
            'c' => {
                self.dirty = true;
                self.alternate_screen = false;
            }
            _ => {
                self.dirty = true;
                self.escape = match ch {
                    '\x1b' | '\x00'..='\x17' | '\x19' | '\x1c'..='\x1f' | '\x7f' => Escape::Start,
                    ' '..='/' => Escape::Intermediate,
                    _ => Escape::Ground,
                };
            }
        }
    }

    fn csi(&mut self, mut csi: Csi, ch: char) -> bool {
        match ch {
            '@'..='~' => return self.finish_csi(&csi, ch),
            '\x1b' => {
                self.dirty = true;
                self.escape = Escape::Start;
            }
            '\x18' | '\x1a' => self.dirty = true,
            _ => {
                if (' '..='?').contains(&ch) {
                    if let Some(slot) = csi.body.get_mut(csi.len) {
                        *slot = ch as u8;
                        csi.len += 1;
                    } else {
                        csi.overflow = true;
                    }
                } else {
                    self.dirty = true;
                }
                self.escape = Escape::Csi(csi);
            }
        }
        false
    }

    /// True if it left the cursor on a fresh line.
    fn finish_csi(&mut self, csi: &Csi, end: char) -> bool {
        let body = &csi.body[..csi.len];
        // What `clear` sends (home, erase the screen, erase the scrollback), and erasing a line from its start.
        match (std::mem::take(&mut self.cursor), body, end) {
            (_, b"" | b"1;1", 'H') => {
                self.cursor = Cursor::Home;
                self.dirty = true;
                return false;
            }
            (Cursor::Home, b"" | b"0" | b"2", 'J') => {
                self.cursor = Cursor::Cleared;
                return self.fresh_line();
            }
            (Cursor::Cleared, b"3", 'J') => return false,
            (Cursor::LineStart, b"" | b"0" | b"2", 'K') => return self.fresh_line(),
            _ => {}
        }
        if end == 'm' && !csi.overflow && body.iter().all(|b| b.is_ascii_digit() || matches!(b, b';' | b':')) {
            return false;
        }
        // How keys are reported (modifyOtherKeys, the kitty keyboard protocol): nothing on screen changes.
        if let [kind, rest @ ..] = body {
            let keys = matches!((kind, end), (b'>', 'm') | (b'>' | b'<' | b'=', 'u'));
            if keys && !csi.overflow && rest.iter().all(|b| b.is_ascii_digit() || *b == b';') {
                return false;
            }
        }
        if let Some(modes) = body.strip_prefix(b"?").filter(|_| matches!(end, 'h' | 'l')) {
            // An overlong parameter list could hide a screen switch beyond the storage limit.
            if csi.overflow {
                self.alternate_screen = true;
            } else if modes.iter().all(|b| b.is_ascii_digit() || matches!(b, b';' | b':')) {
                let mut harmless = true;
                // xterm ignores parameters after the 32nd, so a later reset cannot switch back.
                for mode in modes.split(|b| *b == b';').take(32) {
                    let base = mode.split(|b| *b == b':').next().unwrap_or_default();
                    let first = base.iter().position(|b| *b != b'0').unwrap_or(base.len());
                    harmless &= base.len() == mode.len();
                    match &base[first..] {
                        b"47" | b"1047" | b"1049" => {
                            self.alternate_screen = end == 'h';
                            harmless = false;
                        }
                        // Application keys, the cursor blinking or hidden, mouse tracking and encodings, focus, paste.
                        b"1" | b"9" | b"12" | b"25" | b"66" | b"1000" | b"1002" | b"1003" | b"1004" | b"1006" | b"1015" | b"1016"
                        | b"2004" => {}
                        _ => harmless = false,
                    }
                }
                if harmless {
                    return false;
                }
            }
        }
        self.dirty = true;
        false
    }
}
